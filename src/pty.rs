//! A shell that a terminal shows: the shell runs in the shell host, the window's terminal of it
//! holds its terminal state, and the system tells what runs in its foreground. This module is
//! in the edge layer.

use std::borrow::Cow;
use std::cell::Cell;
#[cfg(unix)]
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) use alacritty_terminal::event::Event;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use futures::channel::mpsc::UnboundedReceiver;

use crate::images::Images;
use crate::process;
use crate::shell_host::{Connection, ListedShell, ShellId, ShellStart, WindowTerminal};
pub(crate) use crate::shell_host::{FeedEvent, Listener};
use crate::shell_integration::CommandReport;
use crate::shell_program::Shell;
#[cfg(windows)]
use crate::shell_program::program_name;
use crate::terminal_size::Size;

pub(crate) mod hosted;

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
    terminal: WindowTerminal,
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
}

impl Pty {
    /// Opens a new shell as `start` says in the shell host of `connection`, and returns the PTY
    /// with the receiver of its events. The terminal keeps the start's scrollback lines above
    /// its screen and shows its restored text above the shell's output, and so does the shell
    /// host's terminal, so a later launch that attaches the shell shows it too.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    pub(crate) fn spawn(
        connection: &Arc<Connection>,
        start: ShellStart,
    ) -> anyhow::Result<(Pty, UnboundedReceiver<FeedEvent>)> {
        let (terminal, events) = WindowTerminal::new(start.size, start.scrollback);
        let (size, scrollback, folder) = (start.size, start.scrollback, start.folder.clone());
        let (shell, pid) = connection.open(start, &terminal)?;
        let listed = ListedShell {
            shell,
            pid,
            size,
            scrollback,
        };
        Ok((Pty::showing(terminal, connection, &listed, &folder), events))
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
        let (terminal, events) = WindowTerminal::new(listed.size, listed.scrollback);
        if !connection.attach(listed.shell, &terminal)? {
            return Ok(None);
        }
        Ok(Some((
            Pty::showing(terminal, connection, listed, saved_folder),
            events,
        )))
    }

    /// The PTY of the shell `listed` in the shell host of `connection`, whose output goes
    /// into `terminal`, and which started in `folder` or, for a shell that a launch shows
    /// again, whose terminal was saved there.
    #[cfg_attr(
        unix,
        expect(unused_variables, reason = "only Windows reads the folder")
    )]
    fn showing(
        terminal: WindowTerminal,
        connection: &Arc<Connection>,
        listed: &ListedShell,
        folder: &Path,
    ) -> Pty {
        Pty {
            terminal,
            size: listed.size,
            pid: listed.pid,
            shell: listed.shell,
            connection: Arc::clone(connection),
            detached: Cell::new(false),
            #[cfg(windows)]
            folder: folder.to_path_buf(),
        }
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
        self.terminal.term()
    }

    /// The images of the terminal. Lock the terminal state before them.
    pub(crate) fn images(&self) -> &Arc<Mutex<Images>> {
        self.terminal.images()
    }

    /// The scrollback and the screen with their colors and styles, as the shell host writes
    /// them to the terminal's file, which a window keeps of a terminal that it closes.
    pub(crate) fn text(&self) -> Vec<u8> {
        self.terminal.text()
    }

    /// The size the PTY has, which the view's last paint set.
    pub(crate) fn size(&self) -> Size {
        self.size
    }

    /// The last folder that the shell reported through shell integration.
    #[cfg(any(windows, test))]
    pub(crate) fn reported_folder(&self) -> Option<PathBuf> {
        self.terminal.reported_folder()
    }

    /// What the shell reported last in OSC 133 marks: its running command and the exit status
    /// of its last command.
    pub(crate) fn command_report(&self) -> CommandReport {
        self.terminal.command_report()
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
        self.terminal.resize(size);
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
