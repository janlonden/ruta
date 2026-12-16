//! The shell host: the `ruta` process that owns the shells, and a window's connection to it
//! (`docs/adr/0008-a-shell-host-keeps-the-shells-running-after-ruta-quits.md`). A window talks
//! to it over a Unix socket on macOS and Linux, and over a named pipe on Windows. `hosted_shells`,
//! `parsed`, `protocol` with its `shell_start`, `screens`, `socket` and `terminal_file` are in
//! the pure core, and this file, `connection`, `files`, `other_version`, `output_state`, `pipe`,
//! `serve` and `session_end` are in the edge layer.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
#[cfg(unix)]
use std::os::unix::net::{UnixListener as StreamListener, UnixStream as Stream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;

mod connection;
mod files;
mod hosted_shells;
mod other_version;
mod output_state;
mod parsed;
#[cfg(windows)]
mod pipe;
mod protocol;
mod screens;
mod serve;
mod session_end;
mod socket;
mod terminal_file;

#[cfg(windows)]
use pipe::{Listener as StreamListener, Stream};

pub(crate) use connection::Connection;
pub(crate) use other_version::{OtherVersion, end_shell_host};
pub(crate) use output_state::{FeedEvent, Listener, OutputState};
pub(crate) use protocol::{HostId, ListedShell, RunningShells, ShellId, ShellStart};
use terminal_file::TerminalFile;
pub(crate) use terminal_file::{QUIET, above_new_shell, dim_line, file_name, local_day_and_minute};

/// The flag that makes `ruta` the shell host, followed by the socket's path, or the named
/// pipe's name on Windows.
const FLAG: &str = "--shell-host";

/// The flag that makes `ruta` print the version of the protocol between a window and the
/// shell host, and exit.
const VERSION_FLAG: &str = "--protocol-version";

/// How long a restart waits for the new program to print its version. A program from before
/// the flag starts the app instead, and the wait ends it.
const VERSION_PATIENCE: Duration = Duration::from_secs(5);

/// How often the restart looks whether the new program has exited.
const VERSION_INTERVAL: Duration = Duration::from_millis(10);

/// How long a window waits for the shell host to start, and for an answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// How often a window tries to connect while the shell host starts.
const CONNECT_INTERVAL: Duration = Duration::from_millis(10);

/// The folder of the terminal files, in the folder of the saved windows.
const TERMINALS: &str = "terminals";

/// The bytes of one read from the socket.
const READ_SIZE: usize = 64 * 1024;

/// The socket that `args`, the program's arguments without the program, ask a shell host to
/// listen on, or `None` when they don't start one.
pub fn socket_in_args(args: impl IntoIterator<Item = OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter();
    (args.next()? == FLAG).then(|| args.next().map(PathBuf::from))?
}

/// Whether `args`, the program's arguments without the program, ask for the protocol's
/// version.
pub fn asks_for_version(args: impl IntoIterator<Item = OsString>) -> bool {
    let mut args = args.into_iter();
    args.next().is_some_and(|flag| flag == VERSION_FLAG) && args.next().is_none()
}

/// Prints the protocol's version, the answer to `VERSION_FLAG`.
pub fn print_version() {
    println!("{}", protocol::VERSION);
}

/// Whether the program file `program` speaks the protocol version of this Ruta, so that a
/// restart into it keeps the shells (`docs/design.md`, Updates). It runs the program with
/// `VERSION_FLAG` and blocks until it exits, for up to `VERSION_PATIENCE`.
pub(crate) fn program_speaks_this_version(program: &Path) -> bool {
    VersionCheck::of(program).speaks_this_version()
}

/// A run of the program file `program` with `VERSION_FLAG`, which waits up to `patience` for
/// it to exit.
struct VersionCheck<'a> {
    program: &'a Path,
    patience: Duration,
}

impl<'a> VersionCheck<'a> {
    /// The check of `program` that a restart runs, which waits `VERSION_PATIENCE`.
    fn of(program: &'a Path) -> VersionCheck<'a> {
        VersionCheck {
            program,
            patience: VERSION_PATIENCE,
        }
    }

    /// Whether the program prints this Ruta's protocol version and exits within the patience.
    fn speaks_this_version(&self) -> bool {
        protocol::speaks_this_version(printed_version(self.program, self.patience).as_deref())
    }
}

/// What `program` prints for `VERSION_FLAG`, or `None` when it can't start, fails or takes
/// longer than `patience`.
fn printed_version(program: &Path, patience: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .arg(VERSION_FLAG)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    // A process that another thread of Ruta starts while std makes the pipe can hold its
    // write end after the program exits (`docs/facts.md`, "macOS"), so the read could wait for
    // that process to end. A thread reads, and the check takes what it read by the patience.
    // Once the program has exited, all it printed is in the pipe. A thread that still waits
    // ends with the process that holds the pipe.
    let mut stdout = child.stdout.take()?;
    let (sender, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0; 64];
        while let Ok(length @ 1..) = stdout.read(&mut buffer) {
            if sender.send(buffer[..length].to_vec()).is_err() {
                break;
            }
        }
    });
    loop {
        match child.try_wait() {
            Ok(None) if start.elapsed() < patience => {
                std::thread::sleep(VERSION_INTERVAL);
            }
            Ok(Some(status)) if status.success() => break,
            _ => {
                // A program that is still running is ended, and one that has exited can't
                // be killed, which changes nothing.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut printed = Vec::new();
    // The reader ends the channel at the end of the output.
    while let Ok(bytes) = read.recv_timeout(patience.saturating_sub(start.elapsed())) {
        printed.extend(bytes);
    }
    Some(printed)
}

/// Runs the shell host on `socket` until its last shell has ended and no window is connected.
/// It returns at once when another shell host listens there.
///
/// # Errors
///
/// Returns the error of the file system when the socket can't be bound, or the system's error
/// when the named pipe can't be made.
pub fn run(socket: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    crate::process::start_session();
    serve_on(socket, &terminals_folder()?, session_end::watch)
}

/// The shell host of the app on `socket`, which `run` runs after it has started a session of
/// its own. It writes the file of each terminal to `terminals` once the terminal's output has
/// stopped for `QUIET`, and hands `watch` what writes every terminal at the end of the session.
///
/// # Errors
///
/// As `run`.
fn serve_on(
    socket: &Path,
    terminals: &Path,
    watch: impl FnOnce(serve::SessionEnd),
) -> anyhow::Result<()> {
    if let Some(listener) = serve::bind(socket)? {
        let resolve = serve::without_links;
        serve::serve(&listener, socket, terminals, QUIET, resolve, watch);
    }
    Ok(())
}

/// The folder `terminals` in the folder of the saved windows, where the shell host writes the
/// file of each terminal (`docs/design.md`, Windows and quitting).
///
/// # Errors
///
/// Returns why the folder of the saved windows is unknown.
pub(crate) fn terminals_folder() -> anyhow::Result<PathBuf> {
    let saved = crate::saved::default_path().context("finding the folder of the saved windows")?;
    terminals_folder_next_to(&saved).context("finding the folder of the saved windows")
}

/// The folder of the terminal files next to the saved windows at `saved`, or `None` when
/// `saved` has no folder.
pub(crate) fn terminals_folder_next_to(saved: &Path) -> Option<PathBuf> {
    Some(saved.parent()?.join(TERMINALS))
}

/// What the new shell of a terminal gets from the terminal file of the shell that a logout or a
/// reboot ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RestoredShell {
    /// The restored text above the new shell: the text that a shell host saved, and the dim
    /// line with the local time of the write.
    pub(crate) restored_text: Vec<u8>,
    /// The Claude Code session that ran in the terminal, which the new shell resumes.
    pub(crate) claude_session: Option<crate::claude_session::SessionId>,
}

/// What the new shells of a launch get from the files `names` in the folder `terminals`, by the
/// name of the file.
pub(crate) fn read_terminal_files(
    terminals: &Path,
    names: Vec<String>,
) -> HashMap<String, RestoredShell> {
    names
        .into_iter()
        .map(|name| {
            let shell = restored_shell(terminals, &name);
            (name, shell)
        })
        .collect()
}

/// What a terminal gets from the file `name` in the folder `terminals`, which is nothing when
/// the file is missing or damaged.
fn restored_shell(terminals: &Path, name: &str) -> RestoredShell {
    // Without the file the terminal starts empty, as a new terminal does.
    std::fs::read(terminals.join(name))
        .ok()
        .and_then(|bytes| TerminalFile::decode(&bytes))
        .map_or_default(|file| RestoredShell {
            restored_text: file.restored_text(crate::local_time::utc_offset(file.saved_seconds())),
            claude_session: file.claude_session,
        })
}

/// Removes the files in the folder `terminals` that are left over once a launch has restored
/// its windows on the shell host `host`: those that the saved windows don't name in `named`,
/// of every other shell host (`docs/design.md`, Windows and quitting).
pub(crate) fn remove_left_over_files(terminals: &Path, named: &[String], host: HostId) {
    // Without the folder no shell host has written a file.
    let Ok(entries) = std::fs::read_dir(terminals) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if terminal_file::is_left_over(&name.to_string_lossy(), named, host) {
            // A file that stays is removed at the next launch, which is all that this one
            // could do about it.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Where the shell host of the running program listens: a socket in the folder of the saved
/// windows.
///
/// # Errors
///
/// Returns why the program's path or the folder is unknown.
#[cfg(unix)]
pub(crate) fn address() -> anyhow::Result<PathBuf> {
    let program = std::env::current_exe().context("finding the program file")?;
    let saved = crate::saved::default_path().context("finding the folder of the saved windows")?;
    let folder = saved
        .parent()
        .context("finding the folder of the saved windows")?;
    Ok(socket::path(folder, &program))
}

/// Where the shell host of the running program listens on Windows: a named pipe of the
/// current user.
///
/// # Errors
///
/// Returns why the program's path or the user is unknown.
#[cfg(windows)]
pub(crate) fn address() -> anyhow::Result<PathBuf> {
    let program = std::env::current_exe().context("finding the program file")?;
    let sid = pipe::current_user_sid().context("finding the current user")?;
    Ok(socket::pipe(&program, &sid))
}

/// Connects to the shell host of the running program at `socket`, and starts it when none
/// listens.
///
/// # Errors
///
/// Returns why the program's path is unknown, or why the connection failed.
pub(crate) fn connect(socket: &Path) -> anyhow::Result<Arc<Connection>> {
    let program = std::env::current_exe().context("finding the program file")?;
    Connection::connect_or_start(socket, &program)
}

/// The bytes read from a socket that don't yet make a whole frame.
#[derive(Default)]
struct Frames {
    pending: Vec<u8>,
}

impl Frames {
    /// Reads from `stream` once and hands the body of each whole frame to `handle`. Says
    /// whether the stream is still open.
    ///
    /// # Errors
    ///
    /// Returns the error of the read, or `InvalidData` for a frame longer than any message.
    fn read(&mut self, stream: &mut Stream, mut handle: impl FnMut(&[u8])) -> io::Result<bool> {
        let start = self.pending.len();
        self.pending.resize(start + READ_SIZE, 0);
        let read = loop {
            match stream.read(&mut self.pending[start..]) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                read => break read,
            }
        };
        self.pending.truncate(start + *read.as_ref().unwrap_or(&0));
        let read = read?;
        let mut used = 0;
        while let Some((body, length)) =
            protocol::next_frame(&self.pending[used..]).map_err(|_| {
                io::Error::new(ErrorKind::InvalidData, "a frame longer than any message")
            })?
        {
            handle(body);
            used += length;
        }
        self.pending.drain(..used);
        Ok(read > 0)
    }
}

#[cfg(test)]
pub(crate) mod tests;
