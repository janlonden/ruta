//! A shell on a PTY in the shell host: its start with the variables and the PATH that Ruta
//! gives every shell and its shell integration, the startup files of that integration, the
//! thread that reads its output, writes its input and resizes it, and the thread that hands the
//! output on. The shell host parses the output into a terminal of its own and sends it on to the
//! window, so the bytes go to the caller instead of to alacritty's `EventLoop`. This module is
//! in the edge layer.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use alacritty_terminal::event::OnResize;
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use anyhow::Context;
use polling::{Event, Events, PollMode, Poller};

use super::Size;
use crate::shell_host::ShellStart;
#[cfg(unix)]
use crate::shell_integration::STARTUP_FILES;
use crate::shell_integration::{IntegrationStart, ShellIntegration};
use crate::shell_program::Shell;

/// The keys that alacritty's `register` gives the PTY's file and the pipe of its child's
/// signals. `alacritty_terminal` 0.26 keeps its names for them private on macOS and Linux, and
/// makes them public on Windows, where they differ.
#[cfg(unix)]
const PTY_READ_WRITE_TOKEN: usize = 0;
#[cfg(unix)]
const PTY_CHILD_EVENT_TOKEN: usize = 1;
#[cfg(windows)]
use tty::windows::{PTY_CHILD_EVENT_TOKEN, PTY_READ_WRITE_TOKEN};

/// The bytes of one read from the PTY.
const READ_SIZE: usize = 64 * 1024;

/// The most bytes of a shell's output that wait between the thread that reads its PTY and the
/// thread that parses them, so that a shell that writes faster than the shell host parses can't
/// grow the shell host's memory without limit. The thread that parses takes all that waits at
/// once, so a shell can have twice this in memory. Number 3 of `docs/performance.md` took 0.63 s
/// with 1 MiB and with 256 KiB, and varied more with 64 KiB (0.61 to 0.67 s), so this is the
/// smallest that keeps the full gain. It is also what one output message to the window carries
/// at most, far under the protocol's 8 MiB.
const WAITING_OUTPUT_LIMIT: usize = 256 * 1024;

/// The reads of one wakeup, so that a program that writes without pause doesn't keep its
/// input and its resizes waiting.
const READS_PER_WAKEUP: usize = 16;

/// The error that macOS gives now and then when it opens a PTY while another thread or
/// process opens one too: the kernel's own EREDRIVEOPEN, which asks for the open again
/// (`docs/facts.md`, macOS).
const REDRIVE_OPEN: i32 = -6;

/// How many times `open_again_when_redriven` tries.
const OPEN_TRIES: usize = 10;

/// A shell that runs on a PTY, before the thread that serves it starts.
pub(crate) struct HostedPty {
    pty: tty::Pty,
    pid: u32,
    poller: Arc<Poller>,
    commands: Receiver<Command>,
}

/// What the thread of a shell hands the shell's output to.
pub(crate) trait ShellOutput: Send + 'static {
    /// Takes one read of the shell's output. Returns when the synchronized update in progress
    /// times out.
    fn output(&mut self, bytes: &[u8]) -> Option<Instant>;

    /// Ends the synchronized update that timed out, as alacritty's `EventLoop` does. Returns
    /// when the next one times out.
    fn end_sync(&mut self) -> Option<Instant>;

    /// The shell exited by itself, after its last output.
    fn exited(self);
}

/// What the shell host tells the thread of a shell. Dropping it ends the shell.
pub(crate) struct PtyControl {
    poller: Arc<Poller>,
    commands: Sender<Command>,
}

enum Command {
    Input(Vec<u8>),
    Resize(Size),
    End,
}

/// How the thread of a shell ends.
#[derive(Clone, Copy)]
enum Finish {
    /// The shell exited after its last output.
    Exited,
    /// The shell host ended the shell.
    Ended,
}

/// Starts a new shell on a new PTY as `start` says, with Ruta's own variables under those of
/// its `env`. zsh, bash and fish read the startup files of shell integration in the folder
/// `startup_files`, and get none without it: on Windows, and when the shell host couldn't
/// write them.
///
/// # Errors
///
/// Returns the error of the system call that failed when the PTY, the shell or the poller
/// can't be made.
pub(crate) fn spawn(
    start: &ShellStart,
    startup_files: Option<&Path>,
) -> anyhow::Result<(HostedPty, PtyControl)> {
    // The shell host may have started in a new process group, whose processes ignore Ctrl+C.
    #[cfg(windows)]
    crate::process::pass_ctrl_c_to_children();
    let options = tty_options(
        &start.shell,
        &start.env,
        &start.folder,
        start.shell_integration,
        startup_files,
    );
    let pty = open_again_when_redriven(|| tty::new(&options, start.size.into(), 0))
        // alacritty's error names the program on macOS and Linux, and not on Windows, where
        // ConPTY gives only the system's error.
        .with_context(|| format!("opening a PTY for the shell {}", start.shell.program))?;
    #[cfg(unix)]
    let pid = pty.child().id();
    #[cfg(windows)]
    let pid = pty
        .child_watcher()
        .pid()
        .context("reading the process id of the shell")?
        .get();
    let poller = Arc::new(Poller::new().context("making the poller of the PTY")?);
    let (sender, commands) = mpsc::channel();
    let hosted = HostedPty {
        pty,
        pid,
        poller: Arc::clone(&poller),
        commands,
    };
    let control = PtyControl {
        poller,
        commands: sender,
    };
    Ok((hosted, control))
}

impl HostedPty {
    /// The process id of the shell.
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// Starts the thread that drains the shell's PTY and the thread that hands what it read to
    /// `output`, and tells `output` when the shell exited by itself, after its last output.
    /// The two threads let the shell write on while its output is parsed, which took number 3
    /// of `docs/performance.md` from 1.07 to 1.35 s down to 0.62 to 0.64 s.
    ///
    /// # Errors
    ///
    /// Returns the system's error when a thread can't start. The shell then ends.
    pub(crate) fn run(self, mut output: impl ShellOutput) -> anyhow::Result<()> {
        let waiting = Arc::new(WaitingOutput::default());
        let taken = Arc::clone(&waiting);
        std::thread::Builder::new()
            .name("shell output".into())
            .spawn(move || {
                if let Finish::Exited = taken.hand_on(&mut output) {
                    output.exited();
                }
            })
            .context("starting the thread of the shell's output")?;
        let drained = Arc::clone(&waiting);
        let started = std::thread::Builder::new()
            .name("shell".into())
            .spawn(move || {
                let finish = self.serve(&drained);
                drained.finish(finish);
            })
            .context("starting the thread of the shell");
        if started.is_err() {
            waiting.finish(Finish::Ended);
        }
        started.map(drop)
    }

    /// Reads, writes and resizes until the shell exits or the shell host ends it. Dropping
    /// the PTY at the end hangs up the shell.
    fn serve(mut self, waiting: &WaitingOutput) -> Finish {
        let mut interest = Event::readable(0);
        // SAFETY: the PTY's sources live in `self.pty`, which stays alive until after the
        // `deregister` at the end of this function.
        if unsafe { self.pty.register(&self.poller, interest, PollMode::Level) }.is_err() {
            return Finish::Exited;
        }
        let mut events = Events::new();
        let mut buffer = vec![0; READ_SIZE];
        let mut unwritten = VecDeque::new();
        let finish = loop {
            events.clear();
            match self.poller.wait(&mut events, None) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break Finish::Exited,
            }
            if let Some(finish) = self.take_commands(&mut unwritten) {
                break finish;
            }
            let mut exited = false;
            for event in events.iter() {
                match event.key {
                    PTY_CHILD_EVENT_TOKEN => {
                        exited = matches!(self.pty.next_child_event(), Some(ChildEvent::Exited(_)));
                    }
                    PTY_READ_WRITE_TOKEN
                        if event.readable && self.read(&mut buffer, waiting).is_err() =>
                    {
                        exited = true;
                    }
                    _ => {}
                }
            }
            if exited {
                // The last output may still wait in the PTY after the shell exited, and a
                // read error leaves nothing to read.
                let _ = self.read(&mut buffer, waiting);
                break Finish::Exited;
            }
            self.write(&mut unwritten);
            if interest.writable == unwritten.is_empty() {
                interest.writable = !unwritten.is_empty();
                if self
                    .pty
                    .reregister(&self.poller, interest, PollMode::Level)
                    .is_err()
                {
                    break Finish::Exited;
                }
            }
        };
        // The poller goes away with this thread, so a failure to deregister changes nothing.
        let _ = self.pty.deregister(&self.poller);
        #[cfg(unix)]
        if let Finish::Ended = finish {
            close_master(&self.pty);
        }
        finish
    }

    /// Handles the commands that arrived, or says how the thread ends.
    fn take_commands(&mut self, unwritten: &mut VecDeque<u8>) -> Option<Finish> {
        loop {
            match self.commands.try_recv() {
                Ok(Command::Input(bytes)) => unwritten.extend(bytes),
                Ok(Command::Resize(size)) => self.pty.on_resize(size.into()),
                Ok(Command::End) | Err(TryRecvError::Disconnected) => return Some(Finish::Ended),
                Err(TryRecvError::Empty) => return None,
            }
        }
    }

    /// Reads what the PTY has, up to `READS_PER_WAKEUP` reads, into `waiting`.
    fn read(&mut self, buffer: &mut [u8], waiting: &WaitingOutput) -> io::Result<()> {
        for _ in 0..READS_PER_WAKEUP {
            match self.pty.reader().read(buffer) {
                // macOS reads nothing once the shell's side is closed, and Windows reads
                // nothing while the pseudo console has no output.
                Ok(0) => return Ok(()),
                Ok(read) => waiting.push(&buffer[..read]),
                Err(error) => match error.kind() {
                    ErrorKind::WouldBlock => return Ok(()),
                    ErrorKind::Interrupted => {}
                    // On Linux a read fails with EIO once the shell's side is closed, and the
                    // child event follows.
                    #[cfg(unix)]
                    _ if error.raw_os_error() == Some(libc::EIO) => return Ok(()),
                    _ => return Err(error),
                },
            }
        }
        Ok(())
    }

    /// Writes as much of `unwritten` as the PTY takes without waiting.
    fn write(&mut self, unwritten: &mut VecDeque<u8>) {
        while !unwritten.is_empty() {
            let (front, _) = unwritten.as_slices();
            match self.pty.writer().write(front) {
                Ok(0) => return,
                Ok(written) => {
                    unwritten.drain(..written);
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                // The shell's side is closed, so nothing would read the input.
                Err(_) => {
                    unwritten.clear();
                    return;
                }
            }
        }
    }
}

/// The shell's output that the thread of its PTY has read and the thread of its output hasn't
/// taken yet, and how the thread of the PTY ended.
#[derive(Default)]
struct WaitingOutput {
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

#[derive(Default)]
struct Waiting {
    bytes: Vec<u8>,
    /// How the thread of the PTY ended, after its last read.
    finish: Option<Finish>,
}

impl WaitingOutput {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        crate::locking::lock(&self.waiting)
    }

    /// Adds `bytes` after the bytes that wait, once they fit under `WAITING_OUTPUT_LIMIT`. A
    /// shell that writes faster than its output is parsed then waits on its full PTY, and the
    /// shell host's memory stays bounded.
    fn push(&self, bytes: &[u8]) {
        let mut waiting = self.lock();
        while !waiting.bytes.is_empty() && waiting.bytes.len() + bytes.len() > WAITING_OUTPUT_LIMIT
        {
            waiting = self
                .changed
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
        }
        waiting.bytes.extend_from_slice(bytes);
        drop(waiting);
        self.changed.notify_all();
    }

    /// Records how the thread of the PTY ended.
    fn finish(&self, finish: Finish) {
        self.lock().finish = Some(finish);
        self.changed.notify_all();
    }

    /// Hands the bytes that wait to `output`, all that waited at once, until the thread of the
    /// PTY has ended and its last read is handed on. Ends each synchronized update that times
    /// out, as alacritty's `EventLoop` does.
    fn hand_on(&self, output: &mut impl ShellOutput) -> Finish {
        // Swapped with the waiting bytes, so neither side allocates once both have grown.
        let mut taken = Vec::new();
        let mut sync_deadline = None;
        loop {
            let finish = self.take(&mut taken, sync_deadline);
            if sync_deadline.is_some_and(|deadline| deadline <= Instant::now()) {
                sync_deadline = output.end_sync();
            }
            if !taken.is_empty() {
                sync_deadline = output.output(&taken);
                taken.clear();
            }
            if let Some(finish) = finish {
                return finish;
            }
        }
    }

    /// Waits until bytes wait, the thread of the PTY has ended or `sync_deadline` has passed,
    /// and then swaps the bytes that wait with the empty `taken`. Returns how the thread of
    /// the PTY ended, once it has.
    fn take(&self, taken: &mut Vec<u8>, sync_deadline: Option<Instant>) -> Option<Finish> {
        let mut waiting = self.lock();
        while waiting.bytes.is_empty() && waiting.finish.is_none() {
            let now = Instant::now();
            waiting = match sync_deadline {
                Some(deadline) if deadline <= now => break,
                Some(deadline) => {
                    self.changed
                        .wait_timeout(waiting, deadline - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .changed
                    .wait(waiting)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
        std::mem::swap(&mut waiting.bytes, taken);
        let finish = waiting.finish;
        drop(waiting);
        // The thread of the PTY may wait for room.
        self.changed.notify_all();
        finish
    }
}

impl PtyControl {
    /// Sends `bytes` to the shell as if they were typed.
    pub(crate) fn write(&self, bytes: Vec<u8>) {
        self.send(Command::Input(bytes));
    }

    /// Gives the PTY a new size, which tells the program with SIGWINCH.
    pub(crate) fn resize(&self, size: Size) {
        self.send(Command::Resize(size));
    }

    fn send(&self, command: Command) {
        // Both fail only once the thread of the shell has ended, and then nothing would read
        // the command.
        let _ = self.commands.send(command);
        let _ = self.poller.notify();
    }
}

impl Drop for PtyControl {
    fn drop(&mut self) {
        self.send(Command::End);
    }
}

/// Closes the PTY's master side, which hangs up the shell, before alacritty's `Drop` waits
/// for the shell. On macOS a shell that exits while its PTY holds output that no one read
/// stays in its exit as long as the master is open (`docs/facts.md`, macOS), and `Drop`
/// closes the master only after the wait.
#[cfg(unix)]
fn close_master(pty: &tty::Pty) {
    use std::os::fd::AsRawFd;
    // Without /dev/null the master stays open until `Drop`, as before.
    let Ok(null) = std::fs::File::open("/dev/null") else {
        return;
    };
    // SAFETY: both descriptors are open. dup2 puts /dev/null in place of the master in one
    // step, so the master's number stays open and owned by the PTY's file, which `Drop`
    // closes.
    let _ = unsafe { libc::dup2(null.as_raw_fd(), pty.file().as_raw_fd()) };
}

/// What `open` gives, which runs again while it fails with `REDRIVE_OPEN`, up to `OPEN_TRIES`
/// times in all.
pub(super) fn open_again_when_redriven<T>(
    mut open: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let mut tries = 1;
    loop {
        match open() {
            Err(error) if error.raw_os_error() == Some(REDRIVE_OPEN) && tries < OPEN_TRIES => {
                tries += 1;
            }
            result => return result,
        }
    }
}

/// How alacritty starts `shell` in `folder`, with the variables that Ruta gives every shell, the
/// `[env]` table's `user_env` on top and, with `integration`, the shell integration of its
/// program, which reads the startup files in `startup_files`.
pub(super) fn tty_options(
    shell: &Shell,
    user_env: &BTreeMap<String, String>,
    folder: &Path,
    integration: ShellIntegration,
    startup_files: Option<&Path>,
) -> tty::Options {
    let mut env = HashMap::from([
        ("TERM".into(), "xterm-256color".into()),
        ("COLORTERM".into(), "truecolor".into()),
        // A program that notifies tells Ruta from other terminals by these
        // (`docs/design.md`, Terminal features).
        ("TERM_PROGRAM".into(), "ruta".into()),
        ("TERM_PROGRAM_VERSION".into(), crate::VERSION.into()),
        ("RUTA".into(), "1".into()),
    ]);
    #[cfg(unix)]
    if let Some(path) = path_for_shells() {
        env.insert("PATH".into(), path);
    }
    // The tests' shells keep their history out of the user's history file.
    #[cfg(test)]
    env.insert("HISTFILE".into(), crate::testing::history_file());
    // The `[env]` table wins over every variable above, so it comes after them
    // (`docs/design.md`, Terminal features).
    for (name, value) in user_env {
        set_variable(&mut env, name.clone(), value.clone());
    }
    let shell = &match integration {
        ShellIntegration::On => with_integration(shell, startup_files, &mut env),
        ShellIntegration::Off => shell.clone(),
    };
    tty::Options {
        // On macOS, alacritty_terminal starts a shell of `None` through `/usr/bin/login`,
        // and the child pid would then be login's, not the shell's.
        shell: Some(tty::Shell::new(
            on_command_line(&shell.program),
            shell.args.clone(),
        )),
        working_directory: Some(folder.to_path_buf()),
        drain_on_exit: true,
        env,
        // Windows hands a program one command line, and the C runtime's quoting splits it
        // back into the arguments.
        #[cfg(windows)]
        escape_args: true,
    }
}

/// `program` as alacritty gets it. On Windows a program gets one command line, and alacritty
/// puts the program at its start as it is. The C runtime ends that first word at a space or a
/// tab outside quotes and reads no escapes in it, so a program in a folder such as
/// `C:\Program Files` needs quotes. A Windows path holds no `"`. On macOS and Linux alacritty
/// hands the program to the system apart from its arguments.
fn on_command_line(program: &str) -> String {
    if cfg!(windows) && program.contains([' ', '\t']) {
        format!("\"{program}\"")
    } else {
        program.to_owned()
    }
}

/// `shell` with the shell integration of its program: its arguments, and its variables in
/// `env`.
fn with_integration(
    shell: &Shell,
    startup_files: Option<&Path>,
    env: &mut HashMap<String, String>,
) -> Shell {
    // A variable of the `[env]` table, such as cmd's `PROMPT` or zsh's `ZDOTDIR`, wins over the
    // one in Ruta's own environment, and both are the user's.
    let integration = IntegrationStart::for_shell(
        &shell.program,
        &shell.args,
        startup_files,
        crate::command::Platform::current(),
        |name| {
            env.iter()
                .find(|(variable, _)| is_same_variable(variable, name))
                .map(|(_, value)| value.clone())
                .or_else(|| std::env::var(name).ok())
        },
    );
    for (name, value) in integration.variables {
        set_variable(env, name, value);
    }
    Shell {
        program: shell.program.clone(),
        args: integration
            .leading
            .into_iter()
            .chain(shell.args.iter().cloned())
            .chain(integration.trailing)
            .collect(),
    }
}

/// Whether `name` and `other` name the same environment variable. Names on Windows have no
/// case, and alacritty would keep one of two names that differ only in case at random
/// (`docs/facts.md`, `alacritty_terminal`).
fn is_same_variable(name: &str, other: &str) -> bool {
    if cfg!(windows) {
        name.eq_ignore_ascii_case(other)
    } else {
        name == other
    }
}

/// Sets the variable `name` in `env` to `value`, in place of the variable of the same name.
fn set_variable(env: &mut HashMap<String, String>, name: String, value: String) {
    env.retain(|variable, _| !is_same_variable(variable, &name));
    env.insert(name, value);
}

/// Writes `STARTUP_FILES` into the folder `startup_files`, which it makes when it is missing.
///
/// # Errors
///
/// Returns the error of the file system when the folder or a file can't be made.
#[cfg(unix)]
pub(crate) fn write_startup_files(startup_files: &Path) -> anyhow::Result<()> {
    STARTUP_FILES.iter().try_for_each(|(path, text)| {
        let file = startup_files.join(path);
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("making the folder {}", folder.display()))?;
        }
        std::fs::write(&file, text).with_context(|| format!("writing {}", file.display()))
    })
}

/// The PATH for the shells, or `None` to leave the app's PATH as it is. An app started from
/// the Dock gets only the system's folders on PATH. Claude Code, pipx and uv install their
/// commands in `~/.local/bin`, and the user's startup files may not add it. Herdr puts it on
/// PATH for its shells, so a user of Herdr doesn't notice. `docs/design.md`, section
/// "Terminal features", has the rule.
#[cfg(unix)]
fn path_for_shells() -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let home = std::env::var_os("HOME")?;
    with_local_bin(&path, Path::new(&home))?.into_string().ok()
}

/// The PATH that Ruta's shells get, from the app's `path` and `home` and the `[env]` table
/// `user_env`: the table's PATH, else on macOS and Linux `path` with `~/.local/bin` in front
/// where `with_local_bin` puts it, else `path`. The check of the config file's `shell` key
/// looks for the program on it (`docs/design.md`, Terminal features).
pub(crate) fn shells_path(
    path: &OsStr,
    home: Option<&OsStr>,
    user_env: &BTreeMap<String, String>,
) -> OsString {
    user_env
        .iter()
        .find(|(name, _)| is_same_variable(name, "PATH"))
        .map(|(_, table_path)| OsString::from(table_path))
        .or_else(|| {
            home.filter(|_| cfg!(unix))
                .and_then(|home| with_local_bin(path, Path::new(home)))
        })
        .unwrap_or_else(|| path.to_os_string())
}

/// `path` with `home`'s `.local/bin` as its first entry, or `None` when that folder is
/// missing or already on `path`. An empty `home` counts as unknown, because it would give
/// the relative folder `.local/bin`.
pub(super) fn with_local_bin(path: &OsStr, home: &Path) -> Option<OsString> {
    let local_bin = home.join(".local/bin");
    if home.as_os_str().is_empty()
        || !local_bin.is_dir()
        || std::env::split_paths(path).any(|entry| entry == local_bin)
    {
        return None;
    }
    // `split_paths` reads an empty PATH as one empty entry, which a shell reads as the
    // current folder.
    let rest = (!path.is_empty()).then(|| std::env::split_paths(path));
    std::env::join_paths(std::iter::once(local_bin).chain(rest.into_iter().flatten())).ok()
}

#[cfg(all(test, unix))]
mod tests;
