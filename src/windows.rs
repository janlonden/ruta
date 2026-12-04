//! The app's windows: the windows a launch restores, the command that opens a new window,
//! saving the windows after each change and on quit, and the confirmation before ending every
//! terminal or restarting. This module is in the shell. `docs/design.md`, sections "Windows and quitting"
//! and "Updates", holds the rules.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use gpui::{App, AppContext, Bounds, Global, Task, WindowHandle, point, px, size};

use crate::actions::{EndAllAndQuit, NewWindow, Quit, Restart};
use crate::confirmation_view::ask_before_ending;
use crate::saved::{self, RestoredWindow, Saved, SavedWindow, Writer};
use crate::settings;
use crate::shell_program::Shell;
use crate::update;
use crate::window::{
    RutaWindow, disconnect_from_shell_host, end_all_shells, end_shell_host_of_other_version,
    home_folder, other_version_shells, running_shells, shell_count, speaks_this_version,
    start_notifications,
};

/// How long the app waits after a change before it saves the windows, so a drag that moves a
/// window doesn't write on every frame (`docs/design.md`, "Windows and quitting").
const SAVE_PAUSE: Duration = Duration::from_millis(500);

/// Opens the saved windows, or one window on a first launch, and starts the checks for an
/// Update. A terminal runs the user's login shell when the config file names no shell. On
/// macOS and Linux a launch while another Ruta of the same program is connected to the shell
/// host asks that Ruta for a new window and quits, so only one Ruta talks to a shell host.
pub fn start(cx: &mut App) {
    #[cfg(unix)]
    {
        crate::window::connect_to_shell_host(cx);
        if crate::window::hand_over(cx) {
            cx.quit();
            return;
        }
    }
    start_notifications(cx);
    crate::updates::start(cx);
    start_with(saved::default_path(), Shell::login(), cx);
}

/// `start` with the saved arrangement at `saved_path`, and terminals that run `shell` when the
/// config file names none.
// The handlers of `NewWindow` and of a later launch keep `shell` after this call returns, so
// the function takes it owned and hands the handlers a clone.
#[allow(clippy::needless_pass_by_value)]
fn start_with(saved_path: Option<PathBuf>, shell: Shell, cx: &mut App) {
    if let Some(path) = &saved_path {
        cx.set_global(Saving {
            writer: Writer::new(path.clone()),
            taken: 0,
            waiting: None,
            shells_end: false,
        });
    }
    cx.set_global(Closed(None));
    cx.on_action(|_: &Quit, cx| end_after_dispatch(Ending::Quit, cx));
    cx.on_action(|_: &EndAllAndQuit, cx| end_after_dispatch(Ending::EndAll, cx));
    cx.on_action(|_: &Restart, cx| restart(cx));
    cx.on_action({
        let shell = shell.clone();
        move |_: &NewWindow, cx| {
            // The window that got the key can't be read until its dispatch ends.
            let shell = shell.clone();
            cx.defer(move |cx| open_new_window(shell, cx));
        }
    });
    if let Some(mut requests) = crate::window::window_requests(cx) {
        let shell = shell.clone();
        cx.spawn(async move |cx| {
            while requests.next().await.is_some() {
                cx.update(|cx| {
                    open_new_window(shell.clone(), cx);
                    cx.activate(true);
                });
            }
        })
        .detach();
    }
    cx.on_window_closed(|cx, _| {
        // On macOS an app stays open without windows, and the next window brings back the
        // terminals of the last one.
        if ruta_windows(cx).is_empty() && !cfg!(target_os = "macos") {
            cx.quit();
        } else {
            save_soon(cx);
        }
    })
    .detach();
    // A quit from the Dock menu or from logging out doesn't go through `Quit`.
    cx.on_app_quit(|cx| {
        save_now(cx);
        disconnect_from_shell_host(cx);
        async {}
    })
    .detach();
    cx.observe_global::<settings::FontSizeChange>(save_soon)
        .detach();

    let saved = saved_path.as_deref().map_or_default(saved::load);
    settings::set_font_size_change(saved.font_size_change, cx);
    open_restored(&saved, shell, cx);
    ask_to_end_other_version(cx);
}

/// Asks whether to end the shell host that speaks another protocol version, which no window
/// can talk to, and restarts once it has ended it. Until then each terminal shows why its
/// shell can't start (`docs/design.md`, Updates).
fn ask_to_end_other_version(cx: &mut App) {
    let Some(count) = other_version_shells(cx) else {
        return;
    };
    // Without the program's path there is nothing to restart, and the terminals keep showing
    // why their shells can't start.
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let path = update::restart_path(&program).to_path_buf();
    end(Ending::Restart(path, Shells::OtherVersionEnded(count)), cx);
}

/// Opens the windows of `saved` with the shells that run in the shell host, or one window in
/// the home folder when none is left to open.
// Each window takes its own clone of `shell`, so the last could take it owned.
#[allow(clippy::needless_pass_by_value)]
fn open_restored(saved: &Saved, shell: Shell, cx: &mut App) {
    let running = running_shells(cx);
    let size = settings::config(cx).grid;
    let windows = saved.restore(size, &home_folder(), Path::is_dir, &running);
    if windows.is_empty() {
        open_window(Start::Folder(&home_folder()), shell.clone(), cx);
    }
    for window in windows {
        open_window(Start::Restored(window), shell.clone(), cx);
    }
}

/// Opens a new window: the last window that closed, with its terminals, when Ruta stayed open
/// without windows, or else one terminal in the folder of the active window's focused terminal
/// (`docs/design.md`, Windows and quitting).
fn open_new_window(shell: Shell, cx: &mut App) {
    if let Some(closed) = cx.global_mut::<Closed>().0.take() {
        let saved = Saved {
            windows: vec![closed],
            font_size_change: settings::font_size_change(cx),
        };
        open_restored(&saved, shell, cx);
        return;
    }
    let folder = focused_folder_of_active_window(cx).unwrap_or_else(home_folder);
    open_window(Start::Folder(&folder), shell, cx);
}

/// The last window, as it was when it closed, until the next window opens with its terminals.
/// A save while no window is open saves it.
struct Closed(Option<SavedWindow>);

impl Global for Closed {}

/// Keeps `window`, the last window, which is closing with its terminals left running, for the
/// next window and for the saves until then.
pub(crate) fn remember_closed(window: SavedWindow, cx: &mut App) {
    cx.set_global(Closed(Some(window)));
}

/// Opens a new window when none is open, for a click on the Dock icon of a macOS Ruta without
/// windows.
pub fn reopen(cx: &mut App) {
    if ruta_windows(cx).is_empty() {
        cx.dispatch_action(&NewWindow);
    }
}

/// Ends the app as `ending` says once the dispatch of the action ends, because the window
/// that got the key can't be read until then.
fn end_after_dispatch(ending: Ending, cx: &mut App) {
    cx.defer(move |cx| end(ending, cx));
}

/// Restarts into the program file that an install put in place. When the new program speaks
/// the shell host's protocol version, the restart keeps the shells, and else it asks before it
/// ends them (`docs/design.md`, Updates).
fn restart(cx: &mut App) {
    // The palette and the update pill offer the restart only once the program file changed.
    let Some(program) = crate::updates::changed_program(cx).map(Path::to_path_buf) else {
        return;
    };
    cx.spawn(async move |cx| {
        let path = update::restart_path(&program).to_path_buf();
        let same_version = cx
            .background_spawn(async move { speaks_this_version(&program) })
            .await;
        cx.update(|cx| {
            let shells = if same_version {
                Shells::Kept
            } else {
                Shells::Ended(shell_count(cx))
            };
            end(Ending::Restart(path, shells), cx);
        });
    })
    .detach();
}

/// What a window opens with.
enum Start<'a> {
    /// A saved window, rebuilt for the shells that run.
    Restored(RestoredWindow),
    /// One terminal in a folder.
    Folder(&'a Path),
}

/// The folder of the focused terminal of the active window, where a new window starts
/// (`docs/design.md`, "Windows and quitting"). It is `None` with no active window, and when the
/// active window isn't a Ruta window, such as the confirmation dialog on Linux.
fn focused_folder_of_active_window(cx: &mut App) -> Option<PathBuf> {
    cx.active_window()?
        .downcast::<RutaWindow>()?
        .read_with(cx, RutaWindow::focused_folder)
        .ok()
        .flatten()
}

/// Opens a window as `start` says.
fn open_window(start: Start, shell: Shell, cx: &mut App) {
    let saved_bounds = match &start {
        Start::Restored(restored) => restored.bounds,
        Start::Folder(_) => None,
    };
    let bounds = saved_bounds
        .map(|bounds| {
            Bounds::new(
                point(px(bounds.x), px(bounds.y)),
                size(px(bounds.width), px(bounds.height)),
            )
        })
        // A display that was there when the window was saved may be gone.
        .filter(|bounds| {
            cx.displays()
                .iter()
                .any(|display| display.bounds().intersects(bounds))
        });
    let options = RutaWindow::options(bounds, cx);
    let opened = cx.open_window(options, |window, cx| {
        cx.new(|cx| match start {
            Start::Restored(restored) => {
                RutaWindow::from_saved(shell, restored.restored, restored.sidebar, window, cx)
            }
            Start::Folder(folder) => RutaWindow::new(shell, folder, window, cx),
        })
    });
    match opened {
        Ok(_) => save_soon(cx),
        Err(error) => eprintln!("ruta: could not open a window: {error}"),
    }
}

fn ruta_windows(cx: &App) -> Vec<WindowHandle<RutaWindow>> {
    cx.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<RutaWindow>())
        .collect()
}

/// The saving of the windows to the state file. The app has it once `start_with` was given a
/// state file, so a test that opens a window on its own saves nothing.
struct Saving {
    writer: Writer,
    /// The number of the last write that took the windows, which orders the writes.
    taken: u64,
    /// The save that waits for the pause after the last change to end. Replacing it cancels
    /// it.
    waiting: Option<Task<()>>,
    /// Set once the app ends every shell, so the saves leave out the shells and the next
    /// launch starts new ones.
    shells_end: bool,
}

impl Global for Saving {}

/// A save of the windows as they were when it took them.
struct Write {
    writer: Writer,
    number: u64,
    saved: Saved,
}

impl Write {
    /// Writes the state file, and prints why when it can't, as the app has no window to show
    /// it in when it quits.
    fn run(&self) {
        if let Err(error) = self.writer.write(&self.saved, self.number) {
            eprintln!(
                "ruta: could not save the windows to {}: {error:#}",
                self.writer.path().display()
            );
        }
    }
}

/// Saves the windows off the main thread once `SAVE_PAUSE` passes without another change.
/// Each change of what a launch restores calls it: the arrangement, the windows, the sidebar
/// and the font size (`docs/design.md`, "Windows and quitting").
pub(crate) fn save_soon(cx: &mut App) {
    if !cx.has_global::<Saving>() {
        return;
    }
    let waiting = cx.spawn(async |cx| {
        cx.background_executor().timer(SAVE_PAUSE).await;
        let Some(write) = cx.update(take_windows) else {
            return;
        };
        cx.background_executor()
            .spawn(async move { write.run() })
            .await;
    });
    cx.global_mut::<Saving>().waiting = Some(waiting);
}

/// Saves the windows on the main thread, for a quit or a restart, and cancels the save that
/// waits for the pause to end.
fn save_now(cx: &mut App) {
    if !cx.has_global::<Saving>() {
        return;
    }
    cx.global_mut::<Saving>().waiting = None;
    if let Some(write) = take_windows(cx) {
        write.run();
    }
}

/// The windows as a launch would restore them, numbered after every write that took them
/// before, or `None` when the app saves nothing.
fn take_windows(cx: &mut App) -> Option<Write> {
    if !cx.has_global::<Saving>() {
        return None;
    }
    let mut windows: Vec<SavedWindow> = ruta_windows(cx)
        .into_iter()
        .filter_map(|handle| {
            handle
                .update(cx, |this, window, cx| this.saved(window, cx))
                .ok()
        })
        .collect();
    if windows.is_empty() {
        windows.extend(
            cx.try_global::<Closed>()
                .and_then(|closed| closed.0.clone()),
        );
    }
    let saved = Saved {
        windows,
        font_size_change: settings::font_size_change(cx),
    };
    let saving = cx.global_mut::<Saving>();
    let saved = if saving.shells_end {
        saved.without_shells()
    } else {
        saved
    };
    saving.taken += 1;
    Some(Write {
        writer: saving.writer.clone(),
        number: saving.taken,
        saved,
    })
}

/// How the app ends once it saved the windows.
enum Ending {
    /// A quit, which leaves the shells running in the shell host.
    Quit,
    /// "End all terminals and quit", which ends every shell first.
    EndAll,
    /// A restart that starts this path, the program file or the app bundle around it, after
    /// the app quit.
    Restart(PathBuf, Shells),
}

/// What a restart does with the shells of the shell host.
enum Shells {
    /// The new program speaks the shell host's protocol version, and its launch shows the
    /// shells that run.
    Kept,
    /// The new program speaks another version. The restart ends this many shells, and the
    /// launch restores the saved windows with new shells.
    Ended(usize),
    /// The shell host speaks another version than this program. The restart ends it with
    /// this many shells, and the launch starts a new one.
    OtherVersionEnded(usize),
}

impl Ending {
    /// What the confirmation asks while `running` commands run, or `None` when the ending
    /// asks nothing (`docs/design.md`, Windows and quitting).
    fn confirmation(&self, running: usize) -> Option<Confirmation> {
        let (verb, answer) = match self {
            // On Windows each window owns its shells, so a quit and a restart end them until
            // ticket 05 of `.scratch/shell-host` moves them into the shell host.
            Ending::Quit if cfg!(windows) => ("Quitting", "Quit"),
            Ending::Quit | Ending::Restart(_, Shells::Kept) => return None,
            Ending::EndAll => ("Quitting", "Quit"),
            Ending::Restart(_, Shells::Ended(_)) if cfg!(windows) => ("Restarting", "Restart"),
            Ending::Restart(_, Shells::Ended(count) | Shells::OtherVersionEnded(count)) => {
                return Some(Confirmation {
                    message: crate::confirmation::restart_ending_terminals(*count)?,
                    detail: None,
                    answer: "Restart",
                });
            }
        };
        let (message, detail) = crate::confirmation::ending_commands(running, verb)?;
        Some(Confirmation {
            message,
            detail: Some(detail),
            answer,
        })
    }
}

/// The question before an ending that ends running commands or terminals.
struct Confirmation {
    message: String,
    detail: Option<String>,
    answer: &'static str,
}

/// Saves the windows and ends the app as `ending` says. GPUI can't cancel a quit once it has
/// started, so the confirmation comes first.
fn end(ending: Ending, cx: &mut App) {
    let running: usize = ruta_windows(cx)
        .into_iter()
        .map(|handle| {
            handle
                .read_with(cx, RutaWindow::running_commands)
                .unwrap_or(0)
        })
        .sum();
    let asking = cx.active_window().or_else(|| cx.windows().first().copied());
    let question = ending.confirmation(running);
    let (Some(asking), Some(question)) = (asking, question) else {
        save_and_end(ending, cx);
        return;
    };
    // The update fails only once the window that asks is closed, and then the app has no
    // window left to ask in and nothing left to quit.
    asking
        .update(cx, |_, window, cx| {
            let ends = ask_before_ending(
                &question.message,
                question.detail.as_deref(),
                question.answer,
                window,
                cx,
            );
            cx.spawn(async move |cx| {
                if ends.await {
                    cx.update(|cx| save_and_end(ending, cx));
                }
            })
            .detach();
        })
        .ok();
}

fn save_and_end(ending: Ending, cx: &mut App) {
    let ends_shells = match ending {
        Ending::Quit | Ending::Restart(_, Shells::Kept) => false,
        Ending::EndAll | Ending::Restart(_, Shells::Ended(_) | Shells::OtherVersionEnded(_)) => {
            true
        }
    };
    if ends_shells && cx.has_global::<Saving>() {
        cx.global_mut::<Saving>().shells_end = true;
    }
    save_now(cx);
    match ending {
        Ending::EndAll | Ending::Restart(_, Shells::Ended(_)) => end_all_shells(cx),
        Ending::Restart(_, Shells::OtherVersionEnded(_)) => end_shell_host_of_other_version(cx),
        Ending::Quit | Ending::Restart(_, Shells::Kept) => {}
    }
    // The quit disconnects too, but a test's quit doesn't run it.
    disconnect_from_shell_host(cx);
    match ending {
        Ending::Quit | Ending::EndAll => cx.quit(),
        Ending::Restart(path, _) => {
            cx.set_restart_path(path);
            cx.restart();
        }
    }
}

// These tests run `/bin/sh` in each terminal.
#[cfg(all(test, unix))]
mod tests;
