//! The terminal state that `alacritty_terminal` keeps for a shell, and the shell behind it. On
//! macOS and Linux the shell runs in the shell host, and its output arrives over the
//! connection. On Windows it runs on a PTY of Ruta's own. This module is in the edge layer.

use std::borrow::Cow;
#[cfg(unix)]
use std::cell::Cell;
use std::collections::HashMap;
#[cfg(unix)]
use std::ffi::{CStr, OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) use alacritty_terminal::event::Event;
use alacritty_terminal::event::{EventListener, WindowSize};
#[cfg(windows)]
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;
#[cfg(windows)]
use anyhow::Context;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::process;
#[cfg(unix)]
use crate::shell_host::{Connection, ListedShell, ShellId};
use crate::shell_program::Shell;
#[cfg(windows)]
use crate::shell_program::program_name;

#[cfg(unix)]
pub(crate) mod hosted;
#[cfg(windows)]
mod scanning;

#[cfg(windows)]
use crate::shell_integration::Integration;

#[cfg(windows)]
use scanning::{ReportedFolder, ScanningPty};

/// Forwards events from the PTY reader thread to whoever holds the receiver, and holds back
/// the events of a replay that the view must not act on.
#[derive(Clone)]
pub(crate) struct Listener {
    sender: UnboundedSender<Event>,
    replaying: Arc<Mutex<Replaying>>,
}

impl Listener {
    /// A listener and the receiver of the events it forwards.
    pub(crate) fn new() -> (Listener, UnboundedReceiver<Event>) {
        let (sender, receiver) = unbounded();
        let listener = Listener {
            sender,
            replaying: Arc::default(),
        };
        (listener, receiver)
    }

    /// Says which part of a replay the `Term` parses from now on, or `Replaying::No`.
    #[cfg(unix)]
    pub(crate) fn set_replaying(&self, replaying: Replaying) {
        *self
            .replaying
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = replaying;
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let replaying = *self
            .replaying
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !replaying.passes(&event) {
            return;
        }
        // The send fails only once the view that holds the receiver is gone, and then no one
        // is left to tell.
        let _ = self.sender.unbounded_send(event);
    }
}

/// Which bytes the `Term` of a terminal parses: live output, or the kept output that a window
/// replays when it connects (`docs/design.md`, Windows and quitting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    windows,
    expect(
        dead_code,
        reason = "only the shell host replays, and Windows has none until ticket 05"
    )
)]
pub(crate) enum Replaying {
    #[default]
    No,
    /// The kept bytes that a window received before.
    Received,
    /// The kept bytes that no window received.
    Unreceived,
}

impl Replaying {
    /// Whether `event` reaches the view. A replay's replies to terminal queries would reach a
    /// program that asked long ago, and a bell that a window already received was seen then.
    fn passes(self, event: &Event) -> bool {
        let reply = matches!(
            event,
            Event::PtyWrite(_)
                | Event::ColorRequest(..)
                | Event::TextAreaSizeRequest(_)
                | Event::ClipboardLoad(..)
        );
        match self {
            Replaying::No => true,
            Replaying::Received => !reply && !matches!(event, Event::Bell),
            Replaying::Unreceived => !reply,
        }
    }
}

/// The size of a terminal in characters, and of one character cell in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Size {
    /// The columns of text.
    pub(crate) columns: u16,
    /// The lines of text.
    pub(crate) lines: u16,
    /// The width of a character cell in pixels.
    pub(crate) cell_width: u16,
    /// The height of a character cell in pixels.
    pub(crate) cell_height: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines as usize
    }

    fn screen_lines(&self) -> usize {
        self.lines as usize
    }

    fn columns(&self) -> usize {
        self.columns as usize
    }
}

impl From<Size> for WindowSize {
    fn from(size: Size) -> Self {
        WindowSize {
            num_lines: size.lines,
            num_cols: size.columns,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        }
    }
}

impl Shell {
    /// The user's login shell.
    #[cfg(unix)]
    pub(crate) fn login() -> Shell {
        let program = std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.is_empty())
            .or_else(shell_from_passwd)
            .unwrap_or_else(|| "/bin/sh".into());
        Shell {
            program,
            args: vec!["-l".into()],
        }
    }

    /// PowerShell, which reads its profile without a login flag (`docs/design.md`, Terminal
    /// features).
    #[cfg(windows)]
    pub(crate) fn login() -> Shell {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Shell::powershell(|program| {
            crate::config::is_program(program, &path, crate::command::Platform::Windows)
        })
    }
}

/// A running shell and its terminal state. Dropping it hangs up the shell, unless `detach`
/// left it running in the shell host.
pub(crate) struct Pty {
    term: Arc<FairMutex<Term<Listener>>>,
    size: Size,
    pid: u32,
    #[cfg(unix)]
    shell: ShellId,
    #[cfg(unix)]
    connection: Arc<Connection>,
    /// Set once `detach` left the shell running in the shell host.
    #[cfg(unix)]
    kept: Cell<bool>,
    #[cfg(windows)]
    sender: EventLoopSender,
    /// The folder the shell started in.
    #[cfg(windows)]
    folder: PathBuf,
    #[cfg(windows)]
    reported_folder: ReportedFolder,
}

impl Pty {
    /// Opens `shell` in `folder` on a new PTY of `size` in the shell host of `connection`,
    /// and returns the PTY with the receiver of its events.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    #[cfg(unix)]
    pub(crate) fn spawn(
        connection: &Arc<Connection>,
        shell: &Shell,
        folder: &Path,
        size: Size,
    ) -> anyhow::Result<(Pty, UnboundedReceiver<Event>)> {
        let (listener, events_rx) = Listener::new();
        let term = Arc::new(FairMutex::new(new_term(size, listener.clone())));
        let (shell, pid) = connection.open(shell, folder, size, Arc::clone(&term), listener)?;
        let pty = Pty {
            term,
            size,
            pid,
            shell,
            connection: Arc::clone(connection),
            kept: Cell::new(false),
        };
        Ok((pty, events_rx))
    }

    /// Shows a shell that runs in the shell host of `connection`: its kept output replays into
    /// a new terminal state of the shell's size, and its later output follows. A command in
    /// the foreground then gets SIGWINCH, so it draws its whole screen and sets its modes
    /// again, which a replay that starts midway lacks (`docs/facts.md`, Claude Code). Returns
    /// `None` when the shell has ended.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    #[cfg(unix)]
    pub(crate) fn attach(
        connection: &Arc<Connection>,
        listed: &ListedShell,
    ) -> anyhow::Result<Option<(Pty, UnboundedReceiver<Event>)>> {
        let (listener, events_rx) = Listener::new();
        let term = Arc::new(FairMutex::new(new_term(listed.size, listener.clone())));
        if !connection.attach(listed.shell, Arc::clone(&term), listener)? {
            return Ok(None);
        }
        let pty = Pty {
            term,
            size: listed.size,
            pid: listed.pid,
            shell: listed.shell,
            connection: Arc::clone(connection),
            kept: Cell::new(false),
        };
        if let Some(group) = pty.foreground_process_group()
            && group != pty.pid as i32
        {
            process::signal_window_change(group);
        }
        Ok(Some((pty, events_rx)))
    }

    /// The shell's number in the shell host, which the saved windows record.
    #[cfg(unix)]
    #[expect(clippy::unnecessary_wraps, reason = "the Windows version has none")]
    pub(crate) fn shell_id(&self) -> Option<u64> {
        Some(self.shell.0)
    }

    /// Has no number, because on Windows the window owns the shell.
    #[cfg(windows)]
    #[expect(
        clippy::unused_self,
        reason = "the Unix version reads the shell's number"
    )]
    pub(crate) fn shell_id(&self) -> Option<u64> {
        None
    }

    /// Lets the shell run on in the shell host, which keeps its later output for the next
    /// window, as the close of the last window does (`docs/design.md`, Windows and quitting).
    /// Dropping the PTY then leaves the shell running. On Windows the shell ends with the app.
    #[cfg_attr(
        windows,
        expect(clippy::unused_self, reason = "the Unix version detaches")
    )]
    pub(crate) fn detach(&self) {
        #[cfg(unix)]
        {
            self.kept.set(true);
            self.connection.detach(self.shell);
        }
    }

    /// Starts `shell` in `folder` on a new PTY of `size`, and returns the PTY with the
    /// receiver of its events.
    ///
    /// # Errors
    ///
    /// Returns the error of the system call that failed when the PTY, the shell or the
    /// reader thread can't be started.
    #[cfg(windows)]
    pub(crate) fn spawn(
        shell: &Shell,
        folder: &Path,
        size: Size,
    ) -> anyhow::Result<(Pty, UnboundedReceiver<Event>)> {
        let (listener, events_rx) = Listener::new();
        let term = Arc::new(FairMutex::new(new_term(size, listener.clone())));
        process::pass_ctrl_c_to_children();
        let pty = tty::new(&tty_options(shell, folder), size.into(), 0)
            .context("opening a PTY for the shell")?;
        let pid = pty
            .child_watcher()
            .pid()
            .context("reading the process id of the shell")?
            .get();
        let reported_folder = ReportedFolder::default();
        let pty = ScanningPty::new(pty, reported_folder.clone());
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)
            .context("starting the reader of the PTY")?;
        let sender = event_loop.channel();
        event_loop.spawn();

        let pty = Pty {
            term,
            sender,
            size,
            pid,
            folder: folder.to_path_buf(),
            reported_folder,
        };
        Ok((pty, events_rx))
    }

    /// The terminal state, which the reader thread updates.
    pub(crate) fn term(&self) -> &Arc<FairMutex<Term<Listener>>> {
        &self.term
    }

    /// The size the PTY has, which the view's last paint set.
    pub(crate) fn size(&self) -> Size {
        self.size
    }

    /// The last folder that the shell reported through shell integration.
    #[cfg(windows)]
    fn reported_folder(&self) -> Option<PathBuf> {
        self.reported_folder.get()
    }

    /// The process id of the shell.
    #[cfg(any(windows, all(test, unix)))]
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// The process group in the foreground of the terminal, or `None` once the shell is gone.
    /// The shell host has the PTY, so the group comes from the shell's process.
    #[cfg(unix)]
    pub(crate) fn foreground_process_group(&self) -> Option<i32> {
        process::foreground_group(self.pid)
    }

    /// Whether the shell has a command in the foreground. A shell that replaced itself with
    /// `exec` counts as idle.
    #[cfg(unix)]
    pub(crate) fn has_running_command(&self) -> bool {
        self.foreground_process_group()
            .is_some_and(|group| group != self.pid as i32)
    }

    /// Whether the shell has a child process. Windows has no foreground process group, so a
    /// child in the background, such as one that `Start-Process` started, counts too
    /// (`docs/design.md`, Titles and marks).
    #[cfg(windows)]
    pub(crate) fn has_running_command(&self) -> bool {
        self.foreground_command().is_some()
    }

    /// The name of the command in the foreground, or `None` while the shell is idle.
    #[cfg(unix)]
    pub(crate) fn foreground_command(&self) -> Option<String> {
        let group = self.foreground_process_group()?;
        if group == self.pid as i32 {
            return None;
        }
        process::group_command_name(group)
    }

    /// The name of the shell's newest child process without `.exe`, or `None` while the
    /// shell has no child.
    #[cfg(windows)]
    pub(crate) fn foreground_command(&self) -> Option<String> {
        newest_commands(&[self.pid]).pop().flatten()
    }

    /// The working directory of the command in the foreground, or of the shell when it is
    /// idle.
    #[cfg(unix)]
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        let group = self.foreground_process_group().map(|group| group as u32);
        group
            .and_then(process::working_directory)
            .or_else(|| process::working_directory(self.pid))
    }

    /// The folder that the shell last reported through shell integration, else the folder it
    /// started in. PowerShell's `Set-Location` doesn't change the working directory of its
    /// process, so the process can't tell where a `cd` went (ADR 0005).
    #[cfg(windows)]
    #[expect(clippy::unnecessary_wraps, reason = "the Unix version can fail")]
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        Some(
            self.reported_folder()
                .unwrap_or_else(|| self.folder.clone()),
        )
    }

    /// Sends `bytes` to the shell as if they were typed.
    pub(crate) fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        #[cfg(unix)]
        self.connection.input(self.shell, &bytes.into());
        // A send fails only once the reader thread has ended, and then the shell is gone and
        // nothing would read the bytes. The same holds in `hang_up` and `resize`.
        #[cfg(windows)]
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    /// Hangs up the shell. Output after this is lost.
    pub(crate) fn hang_up(&self) {
        #[cfg(unix)]
        self.connection.end(self.shell);
        #[cfg(windows)]
        let _ = self.sender.send(Msg::Shutdown);
    }

    /// Reflows the terminal state to a new size and tells the program about it.
    pub(crate) fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        #[cfg(unix)]
        self.connection.resize(self.shell, size);
        #[cfg(windows)]
        let _ = self.sender.send(Msg::Resize(size.into()));
    }
}

/// The name of the newest child process without `.exe` of each of the shells `pids`, in their
/// order, or `None` for a shell without a child. One snapshot of the system's processes
/// answers for all the shells, so the status poll asks this once for every terminal.
#[cfg(windows)]
pub(crate) fn newest_commands(pids: &[u32]) -> Vec<Option<String>> {
    process::newest_child_names(pids)
        .into_iter()
        .map(|name| name.map(|name| program_name(&name).to_owned()))
        .collect()
}

impl Drop for Pty {
    fn drop(&mut self) {
        #[cfg(unix)]
        if self.kept.get() {
            return;
        }
        self.hang_up();
    }
}

/// The terminal state of a new shell of `size`.
pub(crate) fn new_term(size: Size, listener: Listener) -> Term<Listener> {
    // Programs such as Claude Code ask for the Kitty keyboard protocol to tell Shift+Enter
    // from Enter, and alacritty_terminal ignores the request unless this is on.
    let config = Config {
        kitty_keyboard: true,
        ..Config::default()
    };
    Term::new(config, &size, listener)
}

/// How alacritty starts `shell` in `folder`, with the variables that Ruta gives every shell.
fn tty_options(shell: &Shell, folder: &Path) -> tty::Options {
    let mut env = HashMap::from([
        ("TERM".into(), "xterm-256color".into()),
        ("COLORTERM".into(), "truecolor".into()),
    ]);
    #[cfg(unix)]
    if let Some(path) = path_for_shells() {
        env.insert("PATH".into(), path);
    }
    #[cfg(windows)]
    let shell = &with_integration(shell, &mut env);
    tty::Options {
        // On macOS, alacritty_terminal starts a shell of `None` through `/usr/bin/login`,
        // and the child pid would then be login's, not the shell's.
        shell: Some(tty::Shell::new(shell.program.clone(), shell.args.clone())),
        working_directory: Some(folder.to_path_buf()),
        drain_on_exit: true,
        env,
        // Windows hands a program one command line, and the C runtime's quoting splits it
        // back into the arguments.
        #[cfg(windows)]
        escape_args: true,
    }
}

/// `shell` with the shell integration of its program: arguments for PowerShell, or cmd's
/// `PROMPT` in `env`.
#[cfg(windows)]
fn with_integration(shell: &Shell, env: &mut HashMap<String, String>) -> Shell {
    let user_prompt = std::env::var("PROMPT").ok();
    match Integration::for_shell(&shell.program, &shell.args, user_prompt.as_deref()) {
        Integration::Arguments(arguments) => Shell {
            program: shell.program.clone(),
            args: shell.args.iter().cloned().chain(arguments).collect(),
        },
        Integration::Prompt(prompt) => {
            env.insert("PROMPT".into(), prompt);
            shell.clone()
        }
        Integration::None => shell.clone(),
    }
}

#[cfg(unix)]
fn shell_from_passwd() -> Option<String> {
    // SAFETY: getuid can't fail. getpwuid returns null or a pointer to a record in static
    // storage that a later call may overwrite. The app calls it only here, and copies the
    // string out before this function returns.
    let entry = unsafe { libc::getpwuid(libc::getuid()) };
    if entry.is_null() {
        return None;
    }
    // SAFETY: `entry` is not null, checked above, and points to the record getpwuid filled.
    let shell = unsafe { (*entry).pw_shell };
    if shell.is_null() {
        return None;
    }
    // SAFETY: `pw_shell` is not null, checked above, and is a string that ends in NUL and
    // lives as long as the record.
    let shell = unsafe { CStr::from_ptr(shell) }
        .to_string_lossy()
        .into_owned();
    (!shell.is_empty()).then_some(shell)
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

/// `path` with `home`'s `.local/bin` as its first entry, or `None` when that folder is
/// missing or already on `path`. An empty `home` counts as unknown, because it would give
/// the relative folder `.local/bin`.
#[cfg(unix)]
fn with_local_bin(path: &OsStr, home: &Path) -> Option<OsString> {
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

#[cfg(test)]
mod tests;
