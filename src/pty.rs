//! The terminal state that `alacritty_terminal` keeps for a shell, and the shell behind it. The
//! shell runs in the shell host, and its output arrives over the connection. This module is in
//! the edge layer.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
#[cfg(unix)]
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(crate) use alacritty_terminal::event::Event;
use alacritty_terminal::event::{EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::cursor;
use crate::images::Images;
use crate::locking::lock;
use crate::notification_sequence::NotificationText;
use crate::process;
use crate::shell_host::{Connection, Feed, ListedShell, ShellId};
use crate::shell_integration::{CommandMark, CommandReport, ShellIntegration};
use crate::shell_program::Shell;
#[cfg(windows)]
use crate::shell_program::program_name;

pub(crate) mod hosted;

/// What the connection's reader thread tells the view of a shell's terminal.
pub(crate) enum FeedEvent {
    /// An event of alacritty's terminal state.
    Terminal(Event),
    /// A program sent a notification sequence, which alacritty's parser ignores.
    Notification(NotificationText),
}

/// Forwards events from the connection's reader thread to whoever holds the receiver.
#[derive(Clone)]
pub(crate) struct Listener {
    sender: UnboundedSender<FeedEvent>,
}

impl Listener {
    /// A listener and the receiver of the events it forwards.
    pub(crate) fn new() -> (Listener, UnboundedReceiver<FeedEvent>) {
        let (sender, receiver) = unbounded();
        (Listener { sender }, receiver)
    }

    /// Forwards the notification that a program sent.
    pub(crate) fn notify(&self, text: NotificationText) {
        self.send(FeedEvent::Notification(text));
    }

    fn send(&self, event: FeedEvent) {
        // The send fails only once the view that holds the receiver is gone, and then no one
        // is left to tell.
        let _ = self.sender.unbounded_send(event);
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.send(FeedEvent::Terminal(event));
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

/// What a shell reported last in OSC 133 marks (`shell_integration::CommandReport`), which
/// the connection's reader thread sets and the `Pty` reads.
#[derive(Clone, Default)]
pub(crate) struct ReportedCommands(Arc<Mutex<CommandReport>>);

impl ReportedCommands {
    pub(crate) fn get(&self) -> CommandReport {
        *lock(&self.0)
    }

    /// Keeps the report after `marks`, which arrived at `now`.
    pub(crate) fn add(&self, marks: &[CommandMark], now: Instant) {
        let mut report = lock(&self.0);
        *report = marks
            .iter()
            .fold(*report, |report, &mark| report.after(mark, now));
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

/// The command in a terminal's foreground: its name, and the process whose number names
/// Claude Code's session file when the command is Claude Code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Foreground {
    /// The name of the command, as a title shows it.
    pub(crate) name: String,
    /// The process that leads the command's process group on macOS and Linux, and the
    /// shell's newest child on Windows.
    pub(crate) pid: u32,
}

/// A running shell and its terminal state. Dropping it hangs up the shell, unless `detach`
/// left it running in the shell host.
pub(crate) struct Pty {
    term: Arc<FairMutex<Term<Listener>>>,
    /// The images of the terminal, which the reader thread updates with the terminal state.
    /// Lock the terminal state first, as the reader thread does.
    images: Arc<Mutex<Images>>,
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
    reported_commands: ReportedCommands,
}

impl Pty {
    /// Opens `shell` with the variables of `env` in `folder` on a new PTY of `size` in the
    /// shell host of `connection`, with `shell_integration`, and returns the PTY with the
    /// receiver of its events. The terminal keeps `scrollback` lines above its screen and shows
    /// `restored_text` above the shell's output, and so does the shell host's terminal, so a
    /// later launch that attaches the shell shows it too.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of `ToHost::Open` come on top of the connection that sends it"
    )]
    pub(crate) fn spawn(
        connection: &Arc<Connection>,
        shell: &Shell,
        folder: &Path,
        size: Size,
        scrollback: usize,
        env: &BTreeMap<String, String>,
        restored_text: &[u8],
        shell_integration: ShellIntegration,
    ) -> anyhow::Result<(Pty, UnboundedReceiver<FeedEvent>)> {
        let (mut feed, events) = Feed::new(size, scrollback);
        feed.advance(restored_text);
        let shown = Shown::of(&feed);
        let (shell, pid) = connection.open(
            shell,
            folder,
            size,
            scrollback,
            env,
            restored_text,
            shell_integration,
            feed,
        )?;
        let listed = ListedShell {
            shell,
            pid,
            size,
            scrollback,
        };
        Ok((shown.into_pty(connection, &listed, folder), events))
    }

    /// Shows a shell that runs in the shell host of `connection`: the state of the shell
    /// host's terminal rebuilds it in a new terminal state of the shell's size and scrollback
    /// size, with its screen, scrollback and modes, and its later output follows (ADR 0009).
    /// `saved_folder` is the terminal's folder on Windows until the shell reports one. Returns
    /// `None` when the shell has ended.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn attach(
        connection: &Arc<Connection>,
        listed: &ListedShell,
        saved_folder: &Path,
    ) -> anyhow::Result<Option<(Pty, UnboundedReceiver<FeedEvent>)>> {
        let (feed, events) = Feed::new(listed.size, listed.scrollback);
        let shown = Shown::of(&feed);
        if !connection.attach(listed.shell, feed)? {
            return Ok(None);
        }
        Ok(Some((
            shown.into_pty(connection, listed, saved_folder),
            events,
        )))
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

    /// The images of the terminal. Lock the terminal state before them.
    pub(crate) fn images(&self) -> &Arc<Mutex<Images>> {
        &self.images
    }

    /// The scrollback and the screen with their colors and styles, as the shell host writes
    /// them to the terminal's file, which a window keeps of a terminal that it closes.
    pub(crate) fn text(&self) -> Vec<u8> {
        crate::shell_host::text_of(&mut self.term.lock())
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

    /// What the shell reported last in OSC 133 marks: its running command and the exit status
    /// of its last command.
    pub(crate) fn command_report(&self) -> CommandReport {
        self.reported_commands.get()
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
        self.foreground().map(|foreground| foreground.name)
    }

    /// The command in the foreground and the leader of its process group, which is the
    /// command's own process when the shell started it alone, or `None` while the shell is
    /// idle.
    #[cfg(unix)]
    pub(crate) fn foreground(&self) -> Option<Foreground> {
        let group = self.foreground_process_group()?;
        if group == self.pid as i32 {
            return None;
        }
        Some(Foreground {
            name: process::group_command_name(group)?,
            pid: group as u32,
        })
    }

    /// The program file of the command in the foreground, with its links resolved, or `None`
    /// while the shell is idle. Claude Code's process on macOS is named after its version, and
    /// its program file says what it is (`docs/facts.md`, Claude Code in Ruta and in tests).
    #[cfg(unix)]
    pub(crate) fn foreground_program(&self) -> Option<PathBuf> {
        let group = self.foreground_process_group()?;
        if group == self.pid as i32 {
            return None;
        }
        process::program_path(group as u32)
    }

    /// `None`, because the name of the command in the foreground is its program file's name on
    /// Windows, so the program file says nothing more.
    #[cfg(windows)]
    #[expect(clippy::unused_self, reason = "the Unix version reads the PTY")]
    pub(crate) fn foreground_program(&self) -> Option<PathBuf> {
        None
    }

    /// The name of the shell's newest child process without `.exe`, or `None` while the
    /// shell has no child.
    #[cfg(windows)]
    pub(crate) fn foreground_command(&self) -> Option<String> {
        newest_foregrounds(&[self.pid])
            .pop()
            .flatten()
            .map(|foreground| foreground.name)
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

    /// Tells the shell host which Claude Code session runs in the shell's foreground, or that
    /// none does, for the shell's terminal file.
    pub(crate) fn record_claude_session(&self, session: Option<&crate::claude_session::SessionId>) {
        self.connection.record_claude_session(self.shell, session);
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
        let mut term = self.term.lock();
        term.resize(size);
        lock(&self.images).resize(size);
        drop(term);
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
    newest_foregrounds(pids).iter().flatten().count()
}

/// The newest child process of each of the shells `pids`, in their order, with its name
/// without `.exe`, or `None` for a shell without a child. One snapshot of the system's
/// processes answers for all the shells, so the status poll asks this once for every terminal.
#[cfg(windows)]
pub(crate) fn newest_foregrounds(pids: &[u32]) -> Vec<Option<Foreground>> {
    process::newest_children(pids)
        .into_iter()
        .map(|child| {
            child.map(|(pid, name)| Foreground {
                name: program_name(&name).to_owned(),
                pid,
            })
        })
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
    images: Arc<Mutex<Images>>,
    #[cfg(any(windows, test))]
    reported_folder: ReportedFolder,
    reported_commands: ReportedCommands,
}

impl Shown {
    fn of(feed: &Feed) -> Shown {
        Shown {
            term: feed.term(),
            images: feed.images(),
            #[cfg(any(windows, test))]
            reported_folder: feed.reported_folder(),
            reported_commands: feed.reported_commands(),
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
            images: self.images,
            size: listed.size,
            pid: listed.pid,
            shell: listed.shell,
            connection: Arc::clone(connection),
            detached: Cell::new(false),
            #[cfg(windows)]
            folder: folder.to_path_buf(),
            #[cfg(any(windows, test))]
            reported_folder: self.reported_folder,
            reported_commands: self.reported_commands,
        }
    }
}

/// The terminal state of a new shell of `size` that keeps `scrollback` lines above its screen.
pub(crate) fn new_term(size: Size, scrollback: usize, listener: Listener) -> Term<Listener> {
    Term::new(term_config(scrollback), &size, listener)
}

/// The settings of every terminal state, the window's and the shell host's alike, so that both
/// parse a shell's output the same way and keep the same `scrollback` lines.
pub(crate) fn term_config(scrollback: usize) -> Config {
    // Programs such as Claude Code ask for the Kitty keyboard protocol to tell Shift+Enter
    // from Enter, and alacritty_terminal ignores the request unless this is on.
    Config {
        kitty_keyboard: true,
        scrolling_history: scrollback,
        // The window draws the config file's cursor for this style, so a change of the file
        // reaches every terminal whose program set no cursor.
        default_cursor_style: cursor::UNSET,
        ..Config::default()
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

#[cfg(test)]
mod tests;
