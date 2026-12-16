//! The shell host's process: it listens on the socket, owns the PTYs of the shells and answers
//! the windows that connect. `hosted_shells` holds the shells and the windows and decides what
//! follows each event, and this module carries that out on its threads, under its locks. It
//! knows no grid and no arrangement (ADR 0008, ADR 0009). This module is in the edge layer.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;

use super::files;
use super::hosted_shells::{
    AfterMessage, ExitedShell, HostedShell, HostedShells, NextWrite, WindowFrame, WindowId,
};
use super::protocol::{HostId, RequestId, ShellId, ShellStart, ToHost, ToWindow};
use super::terminal_file::Occasion;
use super::{Frames, Stream, StreamListener};
use crate::pty::hosted::{self, PtyControl, ShellOutput};

/// Binds the socket at `socket` in a folder that only the current user can open, or returns
/// `None` when another shell host already listens there.
///
/// # Errors
///
/// Returns the error of the file system when the folder can't be made private or the socket
/// can't be bound.
#[cfg(unix)]
pub(crate) fn bind(socket: &Path) -> anyhow::Result<Option<StreamListener>> {
    let folder = socket
        .parent()
        .context("finding the folder of the shell host's socket")?;
    // A connection to the socket can type into every shell (ADR 0008).
    files::make_private_folder(folder)?;
    if Stream::connect(socket).is_ok() {
        return Ok(None);
    }
    // A shell host that ended without removing its socket left the file behind.
    match std::fs::remove_file(socket) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("removing the old socket of the shell host"),
    }
    StreamListener::bind(socket)
        .map(Some)
        .with_context(|| format!("listening on {}", socket.display()))
}

/// Makes the named pipe `pipe`, which only the current user can open, or returns `None` when
/// another shell host already has it.
///
/// # Errors
///
/// Returns the system's error when the pipe can't be made.
#[cfg(windows)]
pub(crate) fn bind(pipe: &Path) -> anyhow::Result<Option<StreamListener>> {
    StreamListener::bind(pipe).with_context(|| format!("making the pipe {}", pipe.display()))
}

/// Answers the windows that connect to `listener` until the last shell has ended and no window
/// is connected, and then removes the socket at `socket`. A named pipe goes away with its
/// listener. It writes the file of each terminal to the folder `terminals` once the terminal's
/// output has stopped for `quiet`, and hands `watch` what writes every terminal at the end of
/// the session. `resolve` gives a folder that a shell reported without its links, which the app
/// does with `without_links`.
pub(crate) fn serve(
    listener: &StreamListener,
    socket: &Path,
    terminals: &Path,
    quiet: Duration,
    resolve: impl Fn(PathBuf) -> PathBuf + Send + Sync + 'static,
    watch: impl FnOnce(SessionEnd),
) {
    let host = Arc::new(Host {
        registry: Mutex::new(Registry {
            shells: HostedShells::new(new_host_id()),
            controls: HashMap::new(),
            windows: HashMap::new(),
        }),
        next: Mutex::new(()),
        socket: socket.to_path_buf(),
        startup_files: write_startup_files(socket),
        terminals: terminals.to_path_buf(),
        quiet,
        resolve: Box::new(resolve),
        disk: Mutex::new(()),
        output_waits: Condvar::new(),
    });
    let writer = Arc::clone(&host);
    // Without the thread the terminals are written only at the end of the session.
    let _ = std::thread::Builder::new()
        .name("terminal writer".into())
        .spawn(move || writer.write_when_due());
    watch(SessionEnd(Arc::clone(&host)));
    for stream in listener.incoming() {
        if host.lock().shells.is_done() {
            break;
        }
        // A failed accept leaves the listener as it was.
        if let Ok(stream) = stream {
            Arc::clone(&host).connect(stream);
        }
    }
    // The file goes before the listener closes, so a shell host that a launch starts in
    // between binds its own socket and loses nothing.
    #[cfg(unix)]
    let _ = std::fs::remove_file(socket);
}

/// Writes the startup files of shell integration next to `socket`, and returns their folder,
/// or `None` when they can't be written. zsh, bash and fish then start without shell
/// integration, as with `shell-integration = false`, which leaves their exit status unknown
/// and changes nothing else. Windows shells need no files.
fn write_startup_files(socket: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        let folder = super::socket::startup_files(socket);
        hosted::write_startup_files(&folder).ok().map(|()| folder)
    }
    #[cfg(windows)]
    {
        let _ = socket;
        None
    }
}

/// A number that no other shell host of this program path is likely to have had: a hash of
/// the time and the process id with the random keys of `RandomState`.
fn new_host_id() -> HostId {
    use std::hash::BuildHasher;
    let now = std::time::SystemTime::now();
    HostId(std::hash::RandomState::new().hash_one((now, std::process::id())))
}

/// What writes every terminal of a shell host at the signal of a logout or a shutdown.
#[derive(Clone)]
pub(crate) struct SessionEnd(Arc<Host>);

impl SessionEnd {
    /// Writes the file of every terminal, and keeps every file from then on, so that the shells that the system ends next come back at the next launch
    /// (`docs/design.md`, Windows and quitting).
    pub(crate) fn write_every_terminal(&self) {
        self.0.lock().shells.session_ends();
        self.0.write(Occasion::SessionEnds);
    }

    /// Removes the file of each shell that ends from now on again, after a logout that
    /// another program stopped.
    #[cfg(windows)]
    pub(crate) fn go_on(&self) {
        self.0.lock().shells.session_goes_on();
    }
}

/// The shell host's shells and windows, shared by the threads of the windows and the shells.
struct Host {
    registry: Mutex<Registry>,
    /// Taken before `registry`, so that a thread that waits for the registry gets it before
    /// the thread that held it takes it again. The thread that parses a shell's output takes
    /// the registry again as soon as it has parsed, and without this a shell that prints
    /// without pause would hold up every other shell and window.
    next: Mutex<()>,
    socket: PathBuf,
    /// The folder of the startup files that zsh, bash and fish read for shell integration.
    startup_files: Option<PathBuf>,
    /// The folder of the terminal files.
    terminals: PathBuf,
    /// How long a terminal's output must stop before the shell host writes its file.
    quiet: Duration,
    /// Gives a folder that a shell reported without its links, which can take as long as a
    /// network mount takes to answer.
    resolve: Box<dyn Fn(PathBuf) -> PathBuf + Send + Sync>,
    /// Held while the terminal files are written or removed, so that a write that took a
    /// terminal's text before its shell ended is on disk before the removal of its file.
    disk: Mutex<()>,
    /// Wakes the thread that writes the terminal files when a terminal gets output that its
    /// file lacks, and when the shell host is done.
    output_waits: Condvar,
}

/// What the threads of the windows and the shells share.
struct Registry {
    /// The shells and the connected windows, which decide what the shell host does.
    shells: HostedShells,
    /// What tells the thread of each shell. Dropping one hangs up its shell.
    controls: HashMap<ShellId, PtyControl>,
    /// The frames for each connected window, which its writer thread sends.
    windows: HashMap<WindowId, Sender<Vec<u8>>>,
}

/// `folder`, which a shell reported, with its links resolved, as the process probe tells a
/// working directory on macOS and Linux, so that the window can compare the two
/// (`status_poll`). A folder that is gone, such as one that a shell over ssh reported, stays as
/// the shell wrote it.
#[cfg(unix)]
pub(super) fn without_links(folder: PathBuf) -> PathBuf {
    std::fs::canonicalize(&folder).unwrap_or(folder)
}

/// `folder`, which a shell reported, as the shell wrote it. The process probe answers with it
/// on Windows (ADR 0005), and resolving it would add the `\\?\` prefix.
#[cfg(windows)]
pub(super) fn without_links(folder: PathBuf) -> PathBuf {
    folder
}

impl Registry {
    fn send(&self, frame: WindowFrame) {
        if let Some(frames) = self.windows.get(&frame.window) {
            // The send fails only once the window's writer has stopped, and then the window
            // has gone and its reader removes it.
            let _ = frames.send(frame.frame);
        }
    }

    /// Sends `frames` in their order.
    fn send_all(&self, frames: impl IntoIterator<Item = WindowFrame>) {
        for frame in frames {
            self.send(frame);
        }
    }
}

impl Host {
    fn lock(&self) -> MutexGuard<'_, Registry> {
        let _next = crate::locking::lock(&self.next);
        crate::locking::lock(&self.registry)
    }

    /// Ends the accept loop once the shell host is idle.
    fn end_when_idle(&self) {
        let ended = self.lock().shells.end_when_idle();
        if ended {
            self.output_waits.notify_all();
            // The accept loop reads whether the shell host is done after its next accept,
            // which this connection makes. Should it fail, the socket is already gone.
            let _ = Stream::connect(&self.socket);
        }
    }

    /// Writes the file of each terminal when it is due, until the shell host is done.
    fn write_when_due(&self) {
        let mut registry = self.lock();
        loop {
            let now = Instant::now();
            registry = match registry.shells.next_write(now, self.quiet) {
                NextWrite::Now => {
                    drop(registry);
                    self.write(Occasion::At(now));
                    self.lock()
                }
                NextWrite::After(wait) => {
                    self.output_waits
                        .wait_timeout(registry, wait)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                NextWrite::WhenWoken => self
                    .output_waits
                    .wait(registry)
                    .unwrap_or_else(PoisonError::into_inner),
                NextWrite::Never => return,
            };
        }
    }

    /// Writes the file of each terminal that is due at `occasion`.
    fn write(&self, occasion: Occasion) {
        let _disk = crate::locking::lock(&self.disk);
        let saved = SystemTime::now();
        let files = self
            .lock()
            .shells
            .take_due_files(occasion, self.quiet, saved);
        for (name, file) in files {
            // A write that fails leaves the file of the write before, and the shell host has
            // no window to tell. The next output of the shell tries again.
            let _ = files::write_terminal(&self.terminals, &name, &file);
        }
    }

    /// Removes the terminal files `names`, of shells that a window ended.
    fn remove_files(&self, names: &[String]) {
        // After the end of the session no file goes, and the thread of the window then waits
        // for no write of the terminals.
        if names.is_empty() {
            return;
        }
        let disk = crate::locking::lock(&self.disk);
        self.remove_each(names, &disk);
    }

    /// Removes the terminal file of the shell `exited`, unless the session has ended. It asks
    /// whether the file goes only once it holds the lock of the disk. `write_every_terminal`
    /// sets the end of the session before it takes that lock, and its write skips a shell that
    /// is gone, so a removal that was decided at the exit could take the last text of a shell
    /// that exited just before the signal.
    fn remove_file_of(&self, exited: &ExitedShell) {
        let disk = crate::locking::lock(&self.disk);
        let name = self.lock().shells.file_to_remove(exited);
        self.remove_each(name.as_slice(), &disk);
    }

    /// Removes the terminal files `names` under the lock of the disk.
    fn remove_each(&self, names: &[String], _disk: &MutexGuard<'_, ()>) {
        for name in names {
            // A file that stays shows its text once more at a launch after a restart, which
            // is all that a failed removal can do.
            let _ = files::remove_terminal(&self.terminals, name);
        }
    }

    /// Starts the threads that read the window's messages from `stream` and write the shell
    /// host's to it.
    fn connect(self: Arc<Host>, stream: Stream) {
        let Ok(mut writer) = stream.try_clone() else {
            return;
        };
        let (frames, outgoing) = mpsc::channel::<Vec<u8>>();
        let window = {
            let mut registry = self.lock();
            let window = registry.shells.connect();
            registry.windows.insert(window, frames);
            window
        };
        let writing = std::thread::Builder::new()
            .name("shell host writer".into())
            .spawn(move || {
                for frame in outgoing {
                    if writer.write_all(&frame).is_err() {
                        return;
                    }
                }
            });
        let host = Arc::clone(&self);
        let reading = std::thread::Builder::new()
            .name("shell host reader".into())
            .spawn(move || host.read(window, stream));
        if writing.is_err() || reading.is_err() {
            self.disconnect(window);
        }
    }

    /// Handles the window's messages until it disconnects or sends what isn't a message.
    fn read(self: Arc<Host>, window: WindowId, mut stream: Stream) {
        let mut frames = Frames::default();
        loop {
            let mut valid = true;
            let read = frames.read(&mut stream, |body| match ToHost::decode(body) {
                Some(message) => self.handle(window, message),
                None => valid = false,
            });
            if !valid || !matches!(read, Ok(true)) {
                break;
            }
        }
        self.disconnect(window);
    }

    /// Forgets the window. Its shells keep running, and their output goes into their parsed
    /// terminals only.
    fn disconnect(&self, window: WindowId) {
        {
            let mut registry = self.lock();
            registry.windows.remove(&window);
            registry.shells.disconnect(window);
        }
        self.end_when_idle();
    }

    /// Does what follows `message` from `window`. A frame goes to its window and a command to
    /// its PTY under the lock that the shells changed under, so that both keep the order of
    /// the changes.
    fn handle(self: &Arc<Host>, window: WindowId, message: ToHost) {
        let mut registry = self.lock();
        let after = registry.shells.message(window, message, Instant::now());
        match after {
            AfterMessage::Nothing => {}
            AfterMessage::Send(frames) => registry.send_all(frames),
            AfterMessage::Start { request, start } => {
                drop(registry);
                self.open(window, request, &start);
            }
            AfterMessage::Input { shell, bytes } => {
                if let Some(control) = registry.controls.get(&shell) {
                    control.write(bytes);
                }
            }
            AfterMessage::Resize { shell, size } => {
                if let Some(control) = registry.controls.get(&shell) {
                    control.resize(size);
                }
            }
            AfterMessage::End { shells, files } => {
                for shell in shells {
                    registry.controls.remove(&shell);
                }
                drop(registry);
                self.remove_files(&files);
            }
            AfterMessage::WakeWriter => self.output_waits.notify_all(),
        }
    }

    /// Starts a shell as `start` says, whose output goes to `window`, and tells the window.
    fn open(self: &Arc<Host>, window: WindowId, request: RequestId, start: &ShellStart) {
        let (hosted, control) = match hosted::spawn(start, self.startup_files.as_deref()) {
            Ok(spawned) => spawned,
            Err(error) => {
                let problem = format!("{error:#}");
                let frame = ToWindow::NotOpened { request, problem }.encode();
                self.lock().send(WindowFrame { window, frame });
                return;
            }
        };
        let shell = HostedShell::started(start, hosted.pid());
        let id = {
            let mut registry = self.lock();
            let (id, opened) = registry.shells.started(window, request, shell);
            registry.controls.insert(id, control);
            // The answer goes before the thread starts, so the window knows the shell before
            // its first output.
            registry.send(opened);
            id
        };
        let run = hosted.run(HostedOutput {
            host: Arc::clone(self),
            id,
        });
        if run.is_err() {
            self.exited(id);
        }
    }

    /// Forgets a shell that exited, removes its file and tells its window.
    fn exited(&self, id: ShellId) {
        let exited = {
            let mut registry = self.lock();
            let after = registry.shells.exited(id);
            registry.controls.remove(&id);
            registry.send_all(after.ended);
            after.exited
        };
        self.remove_file_of(&exited);
        self.end_when_idle();
    }
}

/// Hands the output of the shell `id` to the shell host, which holds every shell.
struct HostedOutput {
    host: Arc<Host>,
    id: ShellId,
}

impl HostedOutput {
    /// Resolves the links of `reported`, the folder that the shell's last read reports, and
    /// sends the folder to the shell's window. Resolving reads the disk, which a network mount
    /// that stalls holds up, so the caller has let go of the registry and has handed on the
    /// output of the read. The other shells and the windows then go on, and only this shell's
    /// later output waits.
    fn send_resolved(&self, reported: PathBuf) {
        let folder = (self.host.resolve)(reported);
        let mut registry = self.host.lock();
        let frame = registry.shells.folder_resolved(self.id, folder);
        registry.send_all(frame);
    }
}

impl ShellOutput for HostedOutput {
    /// Parses the shell's output into its terminal, keeps the folder it reports, and sends
    /// both to its window when one is connected.
    fn output(&mut self, bytes: &[u8]) -> Option<Instant> {
        let mut registry = self.host.lock();
        let after = registry.shells.output(self.id, bytes, Instant::now())?;
        registry.send_all(after.output);
        if after.wakes_writer {
            // The thread that writes the files waits for no later output than this.
            self.host.output_waits.notify_all();
        }
        drop(registry);
        if let Some(reported) = after.reported {
            self.send_resolved(reported);
        }
        after.deadline
    }

    fn end_sync(&mut self) -> Option<Instant> {
        self.host.lock().shells.end_sync(self.id)
    }

    fn exited(self) {
        self.host.exited(self.id);
    }
}

#[cfg(test)]
mod tests;
