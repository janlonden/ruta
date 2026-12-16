//! The app's connection to the shell host, which every window opens its shells through. The
//! edge's `shell_host` makes the connection, and this module keeps it for the app. This module
//! is in the shell.

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::App;

use crate::claude_session::Resume;
use crate::command::Platform;
use crate::process_probe::{self, ProbedShell};
use crate::pty::Pty;
use crate::settings;
use crate::shell_host::FeedEvent;
use crate::shell_host::{
    Connection, HostId, ListedShell, OtherVersion, RestoredShell, RunningShells, ShellStart,
};
use crate::shell_program::Shell;
use crate::terminal_size::Size;

/// The connection to the shell host, or why the app has none.
struct ShellHost {
    connection: Result<Arc<Connection>, String>,
    /// The number that the shell host gave with its last list, or `None` when it gave none.
    host: Option<HostId>,
    /// The socket of a shell host of another protocol version and its number of shells, which
    /// the launch asks to end.
    other_version: Option<(PathBuf, usize)>,
}

impl gpui::Global for ShellHost {}

impl ShellHost {
    fn new(connection: Result<Arc<Connection>, String>) -> ShellHost {
        ShellHost {
            connection,
            host: None,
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
fn connection(cx: &App) -> Option<&Arc<Connection>> {
    cx.try_global::<ShellHost>()?.connection.as_ref().ok()
}

/// Connects to the shell host of the running program, and starts it when none listens. A
/// failure shows when a terminal opens, as the reason its shell can't start.
pub(crate) fn connect(cx: &mut App) {
    let host = match crate::shell_host::address() {
        Ok(socket) => ShellHost::connected(&socket, crate::shell_host::connect(&socket)),
        Err(error) => ShellHost::new(Err(format!("{error:#}"))),
    };
    cx.set_global(host);
}

/// Connects to a new shell host that runs in a thread of the test, unless the app has one.
#[cfg(test)]
pub(crate) fn connect_to_test_host(cx: &mut App) {
    if !cx.has_global::<ShellHost>() {
        let connection = crate::shell_host::tests::connection();
        cx.set_global(ShellHost::new(Ok(connection)));
    }
}

/// Connects to the shell host of the test that listens on `socket`.
#[cfg(test)]
pub(crate) fn connect_to_test_host_at(socket: &Path, cx: &mut App) {
    cx.set_global(ShellHost::connected(socket, Connection::connect(socket)));
}

/// Starts `shell` in `folder` in a new PTY of `size`, with shell integration unless the config
/// file turns it off, and returns it with the receiver of its events. The terminal shows the
/// restored text of `restored` above the new shell, and keeps the lines of scrollback that the
/// config file sets now. The shell gets the `[env]` table that the config file sets now
/// (`docs/design.md`, Terminal features). A Claude Code session of `restored` is resumed in
/// the new shell, with a line that shows in the shell's history (`docs/design.md`, Windows and
/// quitting).
///
/// # Errors
///
/// Returns why the shell can't start, or why the app has no shell host.
pub(crate) fn spawn(
    shell: &Shell,
    folder: &Path,
    size: Size,
    restored: &RestoredShell,
    cx: &App,
) -> anyhow::Result<(Pty, UnboundedReceiver<FeedEvent>)> {
    match cx.try_global::<ShellHost>() {
        Some(ShellHost {
            connection: Ok(connection),
            ..
        }) => {
            let config = settings::config(cx);
            let resume = restored.claude_session.as_ref().map(|session| {
                Resume::of(
                    session,
                    &shell.program,
                    &shell.args,
                    config.shell_integration,
                    Platform::current(),
                )
            });
            let mut env = config.env.clone();
            if let Some(Resume::Variable { name, line }) = &resume {
                env.insert((*name).to_owned(), line.clone());
            }
            let start = ShellStart {
                shell: shell.clone(),
                env,
                folder: folder.to_path_buf(),
                size,
                scrollback: config.scrollback,
                restored_text: restored.restored_text.clone(),
                shell_integration: config.shell_integration,
            };
            let (pty, events) = Pty::spawn(connection, start)?;
            // The shell has started, and it reads the line once it shows its prompt.
            if let Some(Resume::Typed(line)) = resume {
                pty.write(line.into_bytes());
            }
            Ok((pty, events))
        }
        Some(ShellHost {
            connection: Err(problem),
            ..
        }) => anyhow::bail!("{problem}"),
        None => anyhow::bail!("the app has no shell host"),
    }
}

/// The shells that run in the shell host, which `attach` can show, or `None` without a shell
/// host. The app asks once per restore of windows, because a shell may end while no window
/// shows it.
pub(crate) fn running_shells(cx: &mut App) -> Option<RunningShells> {
    let connection = Arc::clone(connection(cx)?);
    let running = connection
        .list()
        .inspect_err(|error| {
            // The windows then open with new shells, as on a launch without a shell host.
            eprintln!("ruta: could not list the shells of the shell host: {error:#}");
        })
        .ok();
    cx.global_mut::<ShellHost>().host = running.as_ref().map(|running| running.host);
    running
}

/// The shell host that numbers the shells, which the saved windows record with their numbers,
/// or `None` before it listed its shells.
pub(crate) fn host_id(cx: &App) -> Option<HostId> {
    cx.try_global::<ShellHost>()?.host
}

/// Shows `listed`, one of `running_shells`, in a new terminal state, or `None` when it ended
/// since or the shell host doesn't answer. `saved_folder` is the folder that the saved file
/// records for its terminal.
pub(crate) fn attach(
    listed: &ListedShell,
    saved_folder: &Path,
    cx: &App,
) -> Option<(Pty, UnboundedReceiver<FeedEvent>)> {
    Pty::attach(connection(cx)?, listed, saved_folder).unwrap_or_else(|error| {
        // The terminal then leaves the window, as when its shell ends.
        eprintln!("ruta: could not show a shell of the shell host: {error:#}");
        None
    })
}

/// Ends every shell of the shell host, for "End all terminals and quit" or a restart
/// (`docs/design.md`, Windows and quitting).
pub(crate) fn end_all_shells(cx: &App) {
    if let Some(connection) = connection(cx) {
        connection.end_all();
    }
}

/// Closes the connection at a quit, so that the shells run on and no terminal ends with them.
pub(crate) fn disconnect(cx: &App) {
    if let Some(connection) = connection(cx) {
        connection.close();
    }
}

/// Asks the Ruta whose window is connected to the shell host to open a new window, and says
/// whether there was one to ask. Only one Ruta process talks to a shell host
/// (`docs/design.md`, Windows and quitting).
pub(crate) fn hand_over(cx: &App) -> bool {
    connection(cx).is_some_and(|connection| {
        connection.hand_over().unwrap_or_else(|error| {
            eprintln!("ruta: could not ask the running Ruta for a window: {error:#}");
            false
        })
    })
}

/// The asks of a later launch to open a new window, which only the first call gets.
pub(crate) fn window_requests(cx: &App) -> Option<UnboundedReceiver<()>> {
    connection(cx)?.take_window_requests()
}

/// How many shells of the shell host have a command running, in the open windows, in the
/// window that closed last and in no window at all, which ending every shell ends.
pub(crate) fn running_commands(cx: &App) -> usize {
    // A shell host that doesn't answer has no shell left that a window shows.
    connection(cx)
        .and_then(|connection| connection.list().ok())
        .map_or(0, |running| {
            let shells: Vec<ProbedShell> = running
                .shells
                .iter()
                .map(|listed| ProbedShell {
                    pid: listed.pid,
                    told_folder: None,
                })
                .collect();
            process_probe::running_commands(&shells)
        })
}

/// The number of shells that run in the shell host, which ending every shell ends.
pub(crate) fn shell_count(cx: &App) -> usize {
    // A shell host that doesn't answer has no shell left that a window shows.
    connection(cx)
        .and_then(|connection| connection.list().ok())
        .map_or(0, |running| running.shells.len())
}

/// The number of shells of the shell host that the launch found speaking another protocol
/// version, or `None` when it found none (`docs/design.md`, Updates).
pub(crate) fn other_version_shells(cx: &App) -> Option<usize> {
    let (_, shells) = cx.try_global::<ShellHost>()?.other_version.as_ref()?;
    Some(*shells)
}

/// Ends every shell of the shell host of another protocol version, and waits until it is
/// gone, so that the next launch starts a shell host of its own. The wait blocks the main
/// thread, as the app is about to restart.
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
