//! The terminal state that `alacritty_terminal` keeps for a shell, and the shell behind it. The
//! shell runs in the shell host, and its output arrives over the connection. This module is in
//! the edge layer.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
#[cfg(unix)]
use std::ffi::{CStr, OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) use alacritty_terminal::event::Event;
use alacritty_terminal::event::{EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::locking::lock;
use crate::process;
use crate::shell_host::{Connection, Feed, ListedShell, ShellId};
use crate::shell_program::Shell;
#[cfg(windows)]
use crate::shell_program::program_name;

pub(crate) mod hosted;

#[cfg(windows)]
use crate::shell_integration::Integration;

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
    pub(crate) fn set_replaying(&self, replaying: Replaying) {
        *lock(&self.replaying) = replaying;
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let replaying = *lock(&self.replaying);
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

/// The last folder that a shell reported through shell integration (ADR 0005), which the
/// connection's reader thread sets and the `Pty` reads.
#[derive(Clone, Default)]
pub(crate) struct ReportedFolder(Arc<Mutex<Option<PathBuf>>>);

impl ReportedFolder {
    /// The last folder reported, or `None` before the first report.
    #[cfg(any(windows, test))]
    pub(crate) fn get(&self) -> Option<PathBuf> {
        lock(&self.0).clone()
    }

    pub(crate) fn set(&self, folder: PathBuf) {
        *lock(&self.0) = Some(folder);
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
    shell: ShellId,
    connection: Arc<Connection>,
    /// Set once `detach` left the shell running in the shell host.
    detached: Cell<bool>,
    /// The folder the shell started in, or the saved folder of a shell that a launch shows
    /// again, until the shell reports one.
    #[cfg(windows)]
    folder: PathBuf,
    /// macOS and Linux ask the system for the folder, so only Windows reads it outside the
    /// tests.
    #[cfg(any(windows, test))]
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
    pub(crate) fn spawn(
        connection: &Arc<Connection>,
        shell: &Shell,
        folder: &Path,
        size: Size,
    ) -> anyhow::Result<(Pty, UnboundedReceiver<Event>)> {
        let (feed, events) = Feed::new(size);
        let shown = Shown::of(&feed);
        let (shell, pid) = connection.open(shell, folder, size, feed)?;
        let listed = ListedShell { shell, pid, size };
        Ok((shown.into_pty(connection, &listed, folder), events))
    }

    /// Shows a shell that runs in the shell host of `connection`: its kept output replays into
    /// a new terminal state of the shell's size, and its later output follows. On macOS and
    /// Linux a command in the foreground then gets SIGWINCH, so it draws its whole screen and
    /// sets its modes again, which a replay that starts midway lacks (`docs/facts.md`, Claude
    /// Code). `saved_folder` is the terminal's folder on Windows until the shell reports one.
    /// Returns `None` when the shell has ended.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn attach(
        connection: &Arc<Connection>,
        listed: &ListedShell,
        saved_folder: &Path,
    ) -> anyhow::Result<Option<(Pty, UnboundedReceiver<Event>)>> {
        let (feed, events) = Feed::new(listed.size);
        let shown = Shown::of(&feed);
        if !connection.attach(listed.shell, feed)? {
            return Ok(None);
        }
        let pty = shown.into_pty(connection, listed, saved_folder);
        // Windows has no SIGWINCH, and whether ConPTY repaints after a resize needs a real
        // machine (`.scratch/checks-by-hand`).
        #[cfg(unix)]
        if let Some(group) = pty.foreground_process_group()
            && group != pty.pid as i32
        {
            process::signal_window_change(group);
        }
        Ok(Some((pty, events)))
    }

    /// The shell's number in the shell host, which the saved windows record.
    pub(crate) fn shell_id(&self) -> ShellId {
        self.shell
    }

    /// Lets the shell run on in the shell host, which keeps its later output for the next
    /// window, as the close of the last window does (`docs/design.md`, Windows and quitting).
    /// Dropping the PTY then leaves the shell running.
    pub(crate) fn detach(&self) {
        self.detached.set(true);
        self.connection.detach(self.shell);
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
    #[cfg(any(windows, test))]
    pub(crate) fn reported_folder(&self) -> Option<PathBuf> {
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
        has_running_command(self.pid)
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
        self.connection.input(self.shell, &bytes.into());
    }

    /// Hangs up the shell. Output after this is lost.
    pub(crate) fn hang_up(&self) {
        self.connection.end(self.shell);
    }

    /// Reflows the terminal state to a new size and tells the program about it.
    pub(crate) fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        self.connection.resize(self.shell, size);
    }
}

/// Whether the shell `pid` has a command in the foreground. A shell that replaced itself with
/// `exec` counts as idle.
#[cfg(unix)]
fn has_running_command(pid: u32) -> bool {
    process::foreground_group(pid).is_some_and(|group| group != pid as i32)
}

/// How many of the shells `pids` have a command in the foreground (`GLOSSARY.md`, Running
/// terminal).
#[cfg(unix)]
pub(crate) fn running_commands(pids: &[u32]) -> usize {
    pids.iter().filter(|&&pid| has_running_command(pid)).count()
}

/// How many of the shells `pids` have a child process (`GLOSSARY.md`, Running terminal).
#[cfg(windows)]
pub(crate) fn running_commands(pids: &[u32]) -> usize {
    newest_commands(pids).iter().flatten().count()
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
        if self.detached.get() {
            return;
        }
        self.hang_up();
    }
}

/// What a `Pty` reads of the feed that its shell's output goes into.
struct Shown {
    term: Arc<FairMutex<Term<Listener>>>,
    #[cfg(any(windows, test))]
    reported_folder: ReportedFolder,
}

impl Shown {
    fn of(feed: &Feed) -> Shown {
        Shown {
            term: feed.term(),
            #[cfg(any(windows, test))]
            reported_folder: feed.reported_folder(),
        }
    }

    /// The PTY of the shell `listed` in the shell host of `connection`, which started in
    /// `folder` or, for a shell that a launch shows again, whose terminal was saved there.
    #[cfg_attr(
        unix,
        expect(unused_variables, reason = "only Windows reads the folder")
    )]
    fn into_pty(self, connection: &Arc<Connection>, listed: &ListedShell, folder: &Path) -> Pty {
        Pty {
            term: self.term,
            size: listed.size,
            pid: listed.pid,
            shell: listed.shell,
            connection: Arc::clone(connection),
            detached: Cell::new(false),
            #[cfg(windows)]
            folder: folder.to_path_buf(),
            #[cfg(any(windows, test))]
            reported_folder: self.reported_folder,
        }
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
