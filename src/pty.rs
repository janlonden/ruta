//! A shell that a terminal shows: the shell runs in the shell host, its output state holds its
//! terminal state, and the process probe tells what runs in its foreground. This
//! module is in the edge layer.

use std::borrow::Cow;
use std::cell::Cell;
#[cfg(unix)]
use std::ffi::CStr;
use std::ops::DerefMut;
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard};

use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use futures::channel::mpsc::UnboundedReceiver;

use crate::images::Images;
use crate::process_probe::{self, ProbedShell};
use crate::shell_host::{Connection, ListedShell, OutputState, ShellId, ShellStart};
use crate::shell_host::{FeedEvent, Listener};
use crate::shell_integration::CommandReport;
use crate::shell_program::Shell;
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

/// A running shell and its terminal state. Dropping it hangs up the shell, unless `detach`
/// left it running in the shell host.
pub(crate) struct Pty {
    output: OutputState,
    size: Size,
    pid: u32,
    shell: ShellId,
    connection: Arc<Connection>,
    /// Set once `detach` left the shell running in the shell host.
    detached: Cell<bool>,
    /// The folder the shell started in, or the saved folder of a shell that a launch shows
    /// again, until the shell reports one.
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
        let (output, events) = OutputState::new(start.size, start.scrollback);
        let (size, scrollback, folder) = (start.size, start.scrollback, start.folder.clone());
        let program = start.shell.clone();
        let (shell, pid) = connection.open(start, &output)?;
        let listed = ListedShell {
            shell,
            pid,
            size,
            scrollback,
            program,
        };
        Ok((Pty::showing(output, connection, &listed, &folder), events))
    }

    /// Shows a shell that runs in the shell host of `connection`: the state of the shell
    /// host's terminal rebuilds it in a new terminal state of the shell's size and scrollback
    /// size, with its screen, scrollback and modes, and its later output follows (ADR 0009).
    /// `saved_folder` is the terminal's folder until the shell reports one or the system tells
    /// another. Returns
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
        let (output, events) = OutputState::new(listed.size, listed.scrollback);
        if !connection.attach(listed.shell, &output)? {
            return Ok(None);
        }
        Ok(Some((
            Pty::showing(output, connection, listed, saved_folder),
            events,
        )))
    }

    /// The PTY of the shell `listed` in the shell host of `connection`, whose output goes
    /// into `output`, and which started in `folder` or, for a shell that a launch shows
    /// again, whose terminal was saved there.
    fn showing(
        output: OutputState,
        connection: &Arc<Connection>,
        listed: &ListedShell,
        folder: &Path,
    ) -> Pty {
        Pty {
            output,
            size: listed.size,
            pid: listed.pid,
            shell: listed.shell,
            connection: Arc::clone(connection),
            detached: Cell::new(false),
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
        self.output.term()
    }

    /// The terminal state and its images, locked in that order.
    pub(crate) fn locked(
        &self,
    ) -> (
        impl DerefMut<Target = Term<Listener>> + '_,
        MutexGuard<'_, Images>,
    ) {
        self.output.locked()
    }

    /// The scrollback and the screen with their colors and styles, as the shell host writes
    /// them to the terminal's file, which a window keeps of a terminal that it closes.
    pub(crate) fn text(&self) -> Vec<u8> {
        self.output.text()
    }

    /// The size the PTY has, which the view's last paint set.
    pub(crate) fn size(&self) -> Size {
        self.size
    }

    /// The last folder that the shell reported through shell integration.
    pub(crate) fn reported_folder(&self) -> Option<PathBuf> {
        self.output.reported_folder()
    }

    /// What the shell reported last in OSC 133 marks: its running command and the exit status
    /// of its last command.
    pub(crate) fn command_report(&self) -> CommandReport {
        self.output.command_report()
    }

    /// The process id of the shell.
    #[cfg(all(test, unix))]
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// The shell as the process probe asks about it.
    pub(crate) fn probed_shell(&self) -> ProbedShell {
        ProbedShell {
            pid: self.pid,
            told_folder: Some(
                self.output
                    .reported_folder()
                    .unwrap_or_else(|| self.folder.clone()),
            ),
        }
    }

    /// What the process probe finds of the shell. The app asks `process_probe::probe` once for
    /// all the shells of a window, off the main thread.
    #[cfg(test)]
    pub(crate) fn probe(&self) -> crate::process_probe::Answer {
        process_probe::probe(&[self.probed_shell()])
            .pop()
            .unwrap_or_default()
    }

    /// Whether the shell has a command in the foreground (`GLOSSARY.md`, Running terminal).
    pub(crate) fn has_running_command(&self) -> bool {
        process_probe::running_commands(&[self.probed_shell()]) > 0
    }

    /// The name of the command in the foreground, or `None` while the shell is idle.
    pub(crate) fn command_name(&self) -> Option<String> {
        process_probe::command_name(&self.probed_shell())
    }

    /// The working directory of the command in the foreground, or of the shell when it is
    /// idle. On Windows it is the folder the shell last reported, else the one it started in
    /// (ADR 0005).
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        process_probe::folder(&self.probed_shell())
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

    /// Drops the scrollback and the lines above the cursor from the terminal state and from
    /// the shell host's terminal, so that the next window that shows the shell doesn't show
    /// them either (`docs/design.md`, Terminal features).
    pub(crate) fn clear_scrollback(&self) {
        self.output.clear_scrollback();
        self.connection.clear_scrollback(self.shell);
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
        self.output.resize(size);
        self.connection.resize(self.shell, size);
    }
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
