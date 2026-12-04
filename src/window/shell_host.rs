//! The app's connection to the shell host, which every window opens its shells through on
//! macOS and Linux. Windows keeps its own PTYs until ticket 05 of `.scratch/shell-host`. This
//! module is in the shell.

use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::App;

use crate::pty::{Event, Pty};
#[cfg(unix)]
use crate::shell_host::{Connection, ListedShell, OtherVersion};
use crate::shell_program::Shell;
use crate::terminal_view::INITIAL_SIZE;

/// The connection to the shell host, or why the app has none, and the shells it listed last.
#[cfg(unix)]
struct ShellHost {
    connection: Result<Arc<Connection>, String>,
    listed: Vec<ListedShell>,
    /// The socket of a shell host of another protocol version and its number of shells, which
    /// the launch asks to end.
    other_version: Option<(PathBuf, usize)>,
}

#[cfg(unix)]
impl gpui::Global for ShellHost {}

#[cfg(unix)]
impl ShellHost {
    fn new(connection: Result<Arc<Connection>, String>) -> ShellHost {
        ShellHost {
            connection,
            listed: Vec::new(),
            other_version: None,
        }
    }

    /// The result of a connect to the shell host at `socket`.
    fn connected(socket: &Path, connection: anyhow::Result<Arc<Connection>>) -> ShellHost {
        let other_version = connection
            .as_ref()
            .err()
            .and_then(anyhow::Error::downcast_ref::<OtherVersion>)
            .map(|other| (socket.to_path_buf(), other.shells as usize));
        ShellHost {
            other_version,
            ..ShellHost::new(connection.map_err(|error| format!("{error:#}")))
        }
    }
}

/// The connection of the app, once it has one.
#[cfg(unix)]
fn connection(cx: &App) -> Option<&Arc<Connection>> {
    cx.try_global::<ShellHost>()?.connection.as_ref().ok()
}

/// Connects to the shell host of the running program, and starts it when none listens. A
/// failure shows when a terminal opens, as the reason its shell can't start.
#[cfg(unix)]
pub(crate) fn connect_to_shell_host(cx: &mut App) {
    let host = match crate::shell_host::socket() {
        Ok(socket) => ShellHost::connected(&socket, crate::shell_host::connect(&socket)),
        Err(error) => ShellHost::new(Err(format!("{error:#}"))),
    };
    cx.set_global(host);
}

/// Connects to a new shell host that runs in a thread of the test, unless the app has one.
#[cfg(all(test, unix))]
pub(crate) fn connect_to_test_shell_host(cx: &mut App) {
    if !cx.has_global::<ShellHost>() {
        let connection = crate::shell_host::tests::connection();
        cx.set_global(ShellHost::new(Ok(connection)));
    }
}

/// Connects to the shell host of the test that listens on `socket`.
#[cfg(all(test, unix))]
pub(crate) fn connect_to_test_shell_host_at(socket: &Path, cx: &mut App) {
    cx.set_global(ShellHost::connected(socket, Connection::connect(socket)));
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
        Some(ShellHost {
            connection: Ok(connection),
            ..
        }) => Pty::spawn(connection, shell, folder, INITIAL_SIZE),
        Some(ShellHost {
            connection: Err(problem),
            ..
        }) => anyhow::bail!("{problem}"),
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

/// The numbers of the shells that run in the shell host, which `attach` can show. The app
/// asks once per restore of windows, because a shell may end while no window shows it.
#[cfg(unix)]
pub(crate) fn running_shells(cx: &mut App) -> Vec<u64> {
    let listed = connection(cx).map_or_else(|| Ok(Vec::new()), |connection| connection.list());
    let listed = listed.unwrap_or_else(|error| {
        // The windows then open without the shells, as on a launch without a shell host.
        eprintln!("ruta: could not list the shells of the shell host: {error:#}");
        Vec::new()
    });
    let running = listed.iter().map(|listed| listed.shell.0).collect();
    if cx.has_global::<ShellHost>() {
        cx.global_mut::<ShellHost>().listed = listed;
    }
    running
}

/// Has none, because on Windows the shells end with the app.
#[cfg(windows)]
pub(crate) fn running_shells(_: &mut App) -> Vec<u64> {
    Vec::new()
}

/// Shows `shell`, one of `running_shells`, in a new terminal state, or `None` when it ended
/// since or the shell host doesn't answer.
#[cfg(unix)]
pub(crate) fn attach(shell: u64, cx: &App) -> Option<(Pty, UnboundedReceiver<Event>)> {
    let host = cx.try_global::<ShellHost>()?;
    let connection = host.connection.as_ref().ok()?;
    let listed = host.listed.iter().find(|listed| listed.shell.0 == shell)?;
    Pty::attach(connection, listed).unwrap_or_else(|error| {
        // The terminal then leaves the window, as when its shell ends.
        eprintln!("ruta: could not show a shell of the shell host: {error:#}");
        None
    })
}

/// Has nothing to show, because on Windows no shell outlives the app.
#[cfg(windows)]
pub(crate) fn attach(_: u64, _: &App) -> Option<(Pty, UnboundedReceiver<Event>)> {
    None
}

/// Ends every shell of the shell host, for "End all terminals and quit" or a restart
/// (`docs/design.md`, Windows and quitting).
#[cfg(unix)]
pub(crate) fn end_all_shells(cx: &App) {
    if let Some(connection) = connection(cx) {
        connection.end_all();
    }
}

/// Does nothing, because on Windows the shells end with the app.
#[cfg(windows)]
pub(crate) fn end_all_shells(_: &App) {}

/// Closes the connection at a quit, so that the shells run on and no terminal ends with them.
#[cfg(unix)]
pub(crate) fn disconnect_from_shell_host(cx: &App) {
    if let Some(connection) = connection(cx) {
        connection.close();
    }
}

/// Does nothing, because on Windows the shells end with the app.
#[cfg(windows)]
pub(crate) fn disconnect_from_shell_host(_: &App) {}

/// Asks the Ruta whose window is connected to the shell host to open a new window, and says
/// whether there was one to ask. Only one Ruta process talks to a shell host
/// (`docs/design.md`, Windows and quitting).
#[cfg(unix)]
pub(crate) fn hand_over(cx: &App) -> bool {
    connection(cx).is_some_and(|connection| {
        connection.hand_over().unwrap_or_else(|error| {
            eprintln!("ruta: could not ask the running Ruta for a window: {error:#}");
            false
        })
    })
}

/// The asks of a later launch to open a new window, which only the first call gets.
#[cfg(unix)]
pub(crate) fn window_requests(cx: &App) -> Option<UnboundedReceiver<()>> {
    connection(cx)?.take_window_requests()
}

/// Has none, because on Windows each launch is a Ruta of its own until ticket 05.
#[cfg(windows)]
pub(crate) fn window_requests(_: &App) -> Option<UnboundedReceiver<()>> {
    None
}

/// Whether the program file `program` speaks the protocol version of the shell host, so that
/// a restart into it keeps the shells (`docs/design.md`, Updates). It runs the program, so it
/// belongs off the main thread.
#[cfg(unix)]
pub(crate) fn speaks_this_version(program: &Path) -> bool {
    crate::shell_host::program_speaks_this_version(program)
}

/// Says no, because on Windows the shells end with the app, and a restart ends them.
#[cfg(windows)]
pub(crate) fn speaks_this_version(_: &Path) -> bool {
    false
}

/// The number of shells that run in the shell host, which ending every shell ends.
#[cfg(unix)]
pub(crate) fn shell_count(cx: &App) -> usize {
    // A shell host that doesn't answer has no shell left that a window shows.
    connection(cx)
        .and_then(|connection| connection.list().ok())
        .map_or(0, |listed| listed.len())
}

/// Has none to count, because on Windows the shell host doesn't run yet.
#[cfg(windows)]
pub(crate) fn shell_count(_: &App) -> usize {
    0
}

/// The number of shells of the shell host that the launch found speaking another protocol
/// version, or `None` when it found none (`docs/design.md`, Updates).
#[cfg(unix)]
pub(crate) fn other_version_shells(cx: &App) -> Option<usize> {
    let (_, shells) = cx.try_global::<ShellHost>()?.other_version.as_ref()?;
    Some(*shells)
}

/// Finds none, because on Windows the shell host doesn't run yet.
#[cfg(windows)]
pub(crate) fn other_version_shells(_: &App) -> Option<usize> {
    None
}

/// Ends every shell of the shell host of another protocol version, and waits until it is
/// gone, so that the next launch starts a shell host of its own. The wait blocks the main
/// thread, as the app is about to restart.
#[cfg(unix)]
pub(crate) fn end_shell_host_of_other_version(cx: &App) {
    let Some((socket, _)) = cx
        .try_global::<ShellHost>()
        .and_then(|host| host.other_version.as_ref())
    else {
        return;
    };
    if let Err(error) = crate::shell_host::end_shell_host(socket) {
        // The launch after the restart finds the old shell host again and asks again.
        eprintln!("ruta: could not end the shell host of another version: {error:#}");
    }
}

/// Does nothing, because on Windows the shell host doesn't run yet.
#[cfg(windows)]
pub(crate) fn end_shell_host_of_other_version(_: &App) {}
