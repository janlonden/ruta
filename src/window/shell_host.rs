//! The app's connection to the shell host, which every window opens its shells through on
//! macOS and Linux. Windows keeps its own PTYs until ticket 05 of `.scratch/shell-host`. This
//! module is in the shell.

use std::path::Path;
#[cfg(unix)]
use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::App;

use crate::pty::{Event, Pty};
#[cfg(unix)]
use crate::shell_host::Connection;
use crate::shell_program::Shell;
use crate::terminal_view::INITIAL_SIZE;

/// The connection to the shell host, or why the app has none.
#[cfg(unix)]
struct ShellHost(Result<Arc<Connection>, String>);

#[cfg(unix)]
impl gpui::Global for ShellHost {}

/// Connects to the shell host of the running program, and starts it when none listens. A
/// failure shows when a terminal opens, as the reason its shell can't start.
#[cfg(unix)]
pub(crate) fn connect_to_shell_host(cx: &mut App) {
    let connection = crate::shell_host::connect().map_err(|error| format!("{error:#}"));
    cx.set_global(ShellHost(connection));
}

/// Connects to a new shell host that runs in a thread of the test, unless the app has one.
#[cfg(all(test, unix))]
pub(crate) fn connect_to_test_shell_host(cx: &mut App) {
    if !cx.has_global::<ShellHost>() {
        cx.set_global(ShellHost(Ok(crate::shell_host::tests::connection())));
    }
}

/// Starts `shell` in `folder` in a new PTY, and returns it with the receiver of its events.
///
/// # Errors
///
/// Returns why the shell can't start, or why the app has no shell host.
#[cfg(unix)]
pub(crate) fn spawn(
    shell: &Shell,
    folder: &Path,
    cx: &App,
) -> anyhow::Result<(Pty, UnboundedReceiver<Event>)> {
    match cx.try_global::<ShellHost>() {
        Some(ShellHost(Ok(connection))) => Pty::spawn(connection, shell, folder, INITIAL_SIZE),
        Some(ShellHost(Err(problem))) => anyhow::bail!("{problem}"),
        None => anyhow::bail!("the app has no shell host"),
    }
}

/// Starts `shell` in `folder` in a new PTY of Ruta's own, and returns it with the receiver of
/// its events.
///
/// # Errors
///
/// Returns the error of the system call that failed.
#[cfg(windows)]
pub(crate) fn spawn(
    shell: &Shell,
    folder: &Path,
    _: &App,
) -> anyhow::Result<(Pty, UnboundedReceiver<Event>)> {
    Pty::spawn(shell, folder, INITIAL_SIZE)
}

/// Ends every shell of the shell host, for a quit or a restart (`docs/design.md`, Windows and
/// quitting).
#[cfg(unix)]
pub(crate) fn end_all_shells(cx: &App) {
    if let Some(ShellHost(Ok(connection))) = cx.try_global::<ShellHost>() {
        connection.end_all();
    }
}

/// Does nothing, because on Windows the shells end with the app.
#[cfg(windows)]
pub(crate) fn end_all_shells(_: &App) {}
