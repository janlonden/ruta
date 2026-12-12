//! The shell host's process: it listens on the socket, owns the shells, keeps a parsed terminal
//! of each and answers the windows that connect. It knows no grid and no arrangement (ADR 0008,
//! ADR 0009). This module is in the edge layer.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;

use super::files;
use super::parsed::{Delivery, ParsedTerminal};
use super::protocol::{
    self, HostId, ListedShell, RequestId, RunningShells, ShellId, ShellStart, ToHost, ToWindow,
    VERSION,
};
use super::terminal_file::{self, Occasion, TerminalFile};
use super::{Frames, Stream, StreamListener};
use crate::claude_session::SessionId;
use crate::pty::hosted::{self, PtyControl, ShellOutput};
use crate::shell_program::Shell;
use crate::terminal_size::Size;

/// The number the shell host gives a window's connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
struct WindowId(u64);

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
/// the session.
pub(crate) fn serve(
    listener: &StreamListener,
    socket: &Path,
    terminals: &Path,
    quiet: Duration,
    watch: impl FnOnce(SessionEnd),
) {
    let host = Arc::new(Host {
        id: new_host_id(),
        registry: Mutex::new(Registry::default()),
        next: Mutex::new(()),
        socket: socket.to_path_buf(),
        startup_files: write_startup_files(socket),
        terminals: terminals.to_path_buf(),
        quiet,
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
        if host.lock().done {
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
        self.0.lock().session_ended = true;
        self.0.write(Occasion::SessionEnds);
    }

    /// Removes the file of each shell that ends from now on again, after a logout that
    /// another program stopped.
    #[cfg(windows)]
    pub(crate) fn go_on(&self) {
        self.0.lock().session_ended = false;
    }
}

/// The shell host's shells and windows, shared by the threads of the windows and the shells.
struct Host {
    id: HostId,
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
    /// Held while the terminal files are written or removed, so that a write that took a
    /// terminal's text before its shell ended is on disk before the removal of its file.
    disk: Mutex<()>,
    /// Wakes the thread that writes the terminal files when a terminal gets output that its
    /// file lacks, and when the shell host is done.
    output_waits: Condvar,
}

/// The shells and the connected windows, which the threads of the windows and the shells share.
#[derive(Default)]
struct Registry {
    shells: HashMap<ShellId, HostedShell>,
    /// The frames for each connected window, which its writer thread sends.
    windows: HashMap<WindowId, Sender<Vec<u8>>>,
    next_shell: u64,
    next_window: WindowId,
    /// Set once the last shell has ended with no window connected. The accept loop then ends.
    done: bool,
    /// Set at the signal of a logout or a shutdown, after which no terminal file is removed.
    session_ended: bool,
}

/// A shell that the shell host owns.
struct HostedShell {
    /// Dropping it hangs up the shell.
    control: PtyControl,
    pid: u32,
    size: Size,
    /// The lines of scrollback that `parsed` keeps, which a window that attaches the shell
    /// keeps too.
    scrollback: usize,
    /// The program that the shell's start named.
    program: Shell,
    parsed: ParsedTerminal,
    /// The window that receives the shell's output.
    window: Option<WindowId>,
    /// The last folder the shell reported through shell integration (ADR 0005), with its
    /// links resolved, which the terminal doesn't keep.
    folder: Option<PathBuf>,
    /// The last folder the shell reported, as the shell wrote it.
    written_folder: Option<PathBuf>,
    /// When the latest output that the shell's file lacks arrived, or `None` when the file
    /// has all of it.
    last_unwritten_output: Option<Instant>,
    /// The Claude Code session that the window last named for the shell's foreground.
    claude_session: Option<SessionId>,
}

impl HostedShell {
    /// The folder that the shell reported as `written` in a read, with its links resolved,
    /// when it differs from the one it reported before, which it then keeps. A shell with
    /// integration reports its folder at each prompt, and the resolve reads the disk on the
    /// output thread under the registry's lock, so only a report that the shell wrote
    /// differently from the last one is resolved.
    fn new_folder(&mut self, written: Option<PathBuf>) -> Option<PathBuf> {
        let written = written.filter(|written| self.written_folder.as_ref() != Some(written))?;
        let folder = without_links(written.clone());
        self.written_folder = Some(written);
        if self.folder.as_ref() == Some(&folder) {
            return None;
        }
        self.folder = Some(folder.clone());
        Some(folder)
    }
}

/// `folder`, which a shell reported, with its links resolved, as the process probe tells a
/// working directory on macOS and Linux, so that the window can compare the two
/// (`status_poll`). A folder that is gone, such as one that a shell over ssh reported, stays as
/// the shell wrote it.
#[cfg(unix)]
fn without_links(folder: PathBuf) -> PathBuf {
    std::fs::canonicalize(&folder).unwrap_or(folder)
}

/// `folder`, which a shell reported, as the shell wrote it. The process probe answers with it
/// on Windows (ADR 0005), and resolving it would add the `\\?\` prefix.
#[cfg(windows)]
fn without_links(folder: PathBuf) -> PathBuf {
    folder
}

/// Whether output that goes to `window` reaches one.
fn delivery_to(window: Option<WindowId>) -> Delivery {
    match window {
        Some(_) => Delivery::Sent,
        None => Delivery::Kept,
    }
}

impl Registry {
    fn send(&self, window: WindowId, message: &ToWindow) {
        self.send_frame(window, message.encode());
    }

    fn send_frame(&self, window: WindowId, frame: Vec<u8>) {
        if let Some(frames) = self.windows.get(&window) {
            // The send fails only once the window's writer has stopped, and then the window
            // has gone and its reader removes it.
            let _ = frames.send(frame);
        }
    }

    /// The connected window that receives the output of the shell `id`.
    fn window_of(&self, id: ShellId) -> Option<WindowId> {
        self.shells
            .get(&id)
            .and_then(|shell| shell.window)
            .filter(|window| self.windows.contains_key(window))
    }

    /// Whether the shell host has nothing left to do (`docs/design.md`, Windows and quitting).
    fn is_idle(&self) -> bool {
        self.shells.is_empty() && self.windows.is_empty()
    }
}

impl Host {
    fn lock(&self) -> MutexGuard<'_, Registry> {
        let _next = crate::locking::lock(&self.next);
        crate::locking::lock(&self.registry)
    }

    /// Ends the accept loop once the shell host is idle.
    fn end_when_idle(&self) {
        let ended = {
            let mut registry = self.lock();
            registry.done = registry.done || registry.is_idle();
            registry.done
        };
        if ended {
            self.output_waits.notify_all();
            // The accept loop reads `done` after its next accept, which this connection
            // makes. Should it fail, the socket is already gone.
            let _ = Stream::connect(&self.socket);
        }
    }

    /// Writes the file of each terminal when it is due, until the shell host is done.
    fn write_when_due(&self) {
        let mut registry = self.lock();
        while !registry.done {
            let now = Instant::now();
            let due = terminal_file::next_due(
                registry
                    .shells
                    .values()
                    .map(|shell| shell.last_unwritten_output),
                self.quiet,
            );
            registry = match due {
                Some(due) if due <= now => {
                    drop(registry);
                    self.write(Occasion::At(now));
                    self.lock()
                }
                Some(due) => {
                    self.output_waits
                        .wait_timeout(registry, due - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .output_waits
                    .wait(registry)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    /// Writes the file of each terminal that is due at `occasion`.
    fn write(&self, occasion: Occasion) {
        let _disk = crate::locking::lock(&self.disk);
        let saved = SystemTime::now();
        let files: Vec<(ShellId, TerminalFile)> = {
            let mut registry = self.lock();
            let files: Vec<(ShellId, TerminalFile)> = registry
                .shells
                .iter_mut()
                .filter(|(_, shell)| {
                    terminal_file::is_due(shell.last_unwritten_output, occasion, self.quiet)
                })
                .map(|(&id, shell)| {
                    let file = TerminalFile {
                        saved,
                        text: shell.parsed.text(),
                        claude_session: shell.claude_session.clone(),
                    };
                    (id, file)
                })
                .collect();
            for (id, _) in &files {
                if let Some(shell) = registry.shells.get_mut(id) {
                    shell.last_unwritten_output = None;
                }
            }
            files
        };
        for (id, file) in files {
            let name = terminal_file::file_name(self.id, id);
            // A write that fails leaves the file of the write before, and the shell host has
            // no window to tell. The next output of the shell tries again.
            let _ = files::write_terminal(&self.terminals, &name, &file);
        }
    }

    /// Removes the files of the shells `ended`, unless the session has ended, after which the
    /// system ends the shells and their files are for the next launch.
    fn remove_files(&self, ended: &[ShellId]) {
        if self.lock().session_ended {
            return;
        }
        let _disk = crate::locking::lock(&self.disk);
        for &id in ended {
            let name = terminal_file::file_name(self.id, id);
            // A file that stays shows its text once more at a launch after a restart, which
            // is all that a failed removal can do.
            let _ = files::remove_terminal(&self.terminals, &name);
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
            let window = registry.next_window;
            registry.next_window = WindowId(window.0 + 1);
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
            for shell in registry.shells.values_mut() {
                if shell.window == Some(window) {
                    shell.window = None;
                }
            }
        }
        self.end_when_idle();
    }

    fn handle(self: &Arc<Host>, window: WindowId, message: ToHost) {
        match message {
            ToHost::Hello { .. } => {
                let registry = self.lock();
                let shells = registry.shells.len() as u32;
                registry.send(
                    window,
                    &ToWindow::Hello {
                        version: VERSION,
                        shells,
                    },
                );
            }
            ToHost::Open { request, start } => self.open(window, request, &start),
            ToHost::Input { shell, bytes } => {
                if let Some(shell) = self.lock().shells.get(&shell) {
                    shell.control.write(bytes);
                }
            }
            ToHost::Resize { shell, size } => {
                if let Some(shell) = self.lock().shells.get_mut(&shell) {
                    shell.size = size;
                    shell.parsed.resize(size);
                    shell.control.resize(size);
                }
            }
            ToHost::End { shell } => {
                self.lock().shells.remove(&shell);
                self.remove_files(&[shell]);
            }
            ToHost::EndAll => {
                let ended: Vec<ShellId> = self.lock().shells.drain().map(|(id, _)| id).collect();
                self.remove_files(&ended);
            }
            ToHost::List { request } => {
                let registry = self.lock();
                let mut shells: Vec<ListedShell> = registry
                    .shells
                    .iter()
                    .map(|(&id, shell)| ListedShell {
                        shell: id,
                        pid: shell.pid,
                        size: shell.size,
                        scrollback: shell.scrollback,
                        program: shell.program.clone(),
                    })
                    .collect();
                shells.sort_by_key(|listed| listed.shell);
                let running = RunningShells {
                    host: self.id,
                    shells,
                };
                registry.send(window, &ToWindow::Shells { request, running });
            }
            ToHost::Attach { request, shell } => self.attach(window, request, shell),
            ToHost::Detach { shell } => {
                if let Some(shell) = self.lock().shells.get_mut(&shell)
                    && shell.window == Some(window)
                {
                    shell.window = None;
                }
            }
            ToHost::ClaudeSession { shell, session } => self.record_claude_session(shell, session),
            ToHost::ClearScrollback { shell } => self.clear_scrollback(shell),
            ToHost::HandOver { request } => {
                let registry = self.lock();
                let other = registry
                    .windows
                    .keys()
                    .copied()
                    .find(|&other| other != window);
                if let Some(other) = other {
                    registry.send(other, &ToWindow::OpenWindow);
                }
                let handed = other.is_some();
                registry.send(window, &ToWindow::HandedOver { request, handed });
            }
        }
    }

    /// Keeps the Claude Code session of the shell `id` for its file.
    fn record_claude_session(&self, id: ShellId, session: Option<SessionId>) {
        let mut registry = self.lock();
        let Some(shell) = registry.shells.get_mut(&id) else {
            return;
        };
        if shell.claude_session == session {
            return;
        }
        shell.claude_session = session;
        self.make_due(shell);
    }

    /// Drops the scrollback and the lines above the cursor from the terminal of the shell `id`,
    /// and from its file, so that neither a window that attaches it nor a launch after a
    /// restart shows them (`docs/design.md`, Terminal features).
    fn clear_scrollback(&self, id: ShellId) {
        let mut registry = self.lock();
        let Some(shell) = registry.shells.get_mut(&id) else {
            return;
        };
        shell.parsed.clear_scrollback();
        self.make_due(shell);
    }

    /// Makes the file of `shell` due for a write, as new output does. A write that the
    /// shell's output had made due keeps its time.
    fn make_due(&self, shell: &mut HostedShell) {
        if shell.last_unwritten_output.is_none() {
            shell.last_unwritten_output = Some(Instant::now());
            self.output_waits.notify_all();
        }
    }

    /// Starts a shell as `start` says, whose output goes to `window`, and tells the window.
    fn open(self: &Arc<Host>, window: WindowId, request: RequestId, start: &ShellStart) {
        let (hosted, control) = match hosted::spawn(start, self.startup_files.as_deref()) {
            Ok(spawned) => spawned,
            Err(error) => {
                let problem = format!("{error:#}");
                self.lock()
                    .send(window, &ToWindow::NotOpened { request, problem });
                return;
            }
        };
        let pid = hosted.pid();
        let (size, scrollback) = (start.size, start.scrollback);
        let mut parsed = ParsedTerminal::new(size, scrollback);
        // The window shows the text too, and the shell's first output starts the write of the
        // terminal's file with it.
        parsed.advance(&start.restored_text, Delivery::Sent);
        let id = {
            let mut registry = self.lock();
            let id = ShellId(registry.next_shell);
            registry.next_shell += 1;
            registry.shells.insert(
                id,
                HostedShell {
                    control,
                    pid,
                    size,
                    scrollback,
                    program: start.shell.clone(),
                    parsed,
                    window: Some(window),
                    folder: None,
                    written_folder: None,
                    last_unwritten_output: None,
                    claude_session: None,
                },
            );
            // The answer goes before the thread starts, so the window knows the shell before
            // its first output.
            registry.send(
                window,
                &ToWindow::Opened {
                    request,
                    shell: id,
                    pid,
                },
            );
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
        {
            let mut registry = self.lock();
            let window = registry.shells.remove(&id).and_then(|shell| shell.window);
            if let Some(window) = window {
                registry.send(window, &ToWindow::Ended { shell: id });
            }
        }
        self.remove_files(&[id]);
        self.end_when_idle();
    }

    /// Sends the state of the shell's terminal to `window`, which receives its output from now
    /// on.
    fn attach(&self, window: WindowId, request: RequestId, id: ShellId) {
        let mut registry = self.lock();
        let Some(shell) = registry.shells.get_mut(&id) else {
            registry.send(window, &ToWindow::NotAttached { request });
            return;
        };
        shell.window = Some(window);
        let replay = shell.parsed.take_replay();
        let frames = protocol::replay_frames(
            request,
            id,
            &replay.state,
            replay.bell,
            shell.folder.as_deref(),
        );
        for frame in frames {
            registry.send_frame(window, frame);
        }
    }
}

/// Hands the output of the shell `id` to the shell host, which holds every shell.
struct HostedOutput {
    host: Arc<Host>,
    id: ShellId,
}

impl ShellOutput for HostedOutput {
    /// Parses the shell's output into its terminal, keeps the folder it reports, and sends
    /// both to its window when one is connected.
    fn output(&mut self, bytes: &[u8]) -> Option<Instant> {
        let mut registry = self.host.lock();
        let window = registry.window_of(self.id);
        let delivery = delivery_to(window);
        let shell = registry.shells.get_mut(&self.id)?;
        let parsed = shell.parsed.advance(bytes, delivery);
        let deadline = parsed.deadline;
        let written = parsed.folder;
        // The frame goes to the window's writer thread, which owns it until it is written, so
        // each read gets a frame of its own, with the one copy of its bytes.
        let frame = window.map(|_| protocol::output_frame(self.id, &parsed.forward, Vec::new()));
        if let (Some(window), Some(frame)) = (window, frame) {
            registry.send_frame(window, frame);
        }
        let shell = registry.shells.get_mut(&self.id)?;
        if shell
            .last_unwritten_output
            .replace(Instant::now())
            .is_none()
        {
            // The thread that writes the files waits for no later output than this.
            self.host.output_waits.notify_all();
        }
        if let Some(folder) = shell.new_folder(written)
            && let Some(window) = window
        {
            registry.send(
                window,
                &ToWindow::Folder {
                    shell: self.id,
                    folder,
                },
            );
        }
        deadline
    }

    fn end_sync(&mut self) -> Option<Instant> {
        let mut registry = self.host.lock();
        let delivery = delivery_to(registry.window_of(self.id));
        registry.shells.get_mut(&self.id)?.parsed.end_sync(delivery)
    }

    fn exited(self) {
        self.host.exited(self.id);
    }
}

#[cfg(test)]
mod tests;
