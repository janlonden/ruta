//! The app's windows: the windows a launch restores, the command that opens a new window,
//! saving the windows after each change and on quit, and the confirmation before quitting or
//! restarting. This module is in the shell. `docs/design.md`, sections "Windows and quitting"
//! and "Updates", holds the rules.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, AppContext, Bounds, Global, Task, WindowHandle, point, px, size};

use crate::actions::{NewWindow, Quit, Restart};
use crate::confirmation_view::ask_before_ending;
use crate::saved::{self, Saved, SavedWindow, Writer};
use crate::settings;
use crate::shell_program::Shell;
use crate::update;
use crate::window::{RutaWindow, end_all_shells, home_folder, start_notifications};

/// How long the app waits after a change before it saves the windows, so a drag that moves a
/// window doesn't write on every frame (`docs/design.md`, "Windows and quitting").
const SAVE_PAUSE: Duration = Duration::from_millis(500);

/// Opens the saved windows, or one window on a first launch, and starts the checks for an
/// Update. A terminal runs the user's login shell when the config file names no shell.
pub fn start(cx: &mut App) {
    start_notifications(cx);
    crate::updates::start(cx);
    #[cfg(unix)]
    crate::window::connect_to_shell_host(cx);
    start_with(saved::default_path(), Shell::login(), cx);
}

/// `start` with the saved arrangement at `saved_path`, and terminals that run `shell` when the
/// config file names none.
// The handler of `NewWindow` keeps `shell` after this call returns, so the function takes it
// owned and hands the handler a clone.
#[allow(clippy::needless_pass_by_value)]
fn start_with(saved_path: Option<PathBuf>, shell: Shell, cx: &mut App) {
    if let Some(path) = &saved_path {
        cx.set_global(Saving {
            writer: Writer::new(path.clone()),
            taken: 0,
            waiting: None,
        });
    }
    cx.on_action(|_: &Quit, cx| end_after_dispatch(Ending::Quit, cx));
    cx.on_action(|_: &Restart, cx| {
        // The palette and the update pill offer the restart only once the program file
        // changed.
        let Some(program) = crate::updates::changed_program(cx) else {
            return;
        };
        let ending = Ending::Restart(update::restart_path(program).to_path_buf());
        end_after_dispatch(ending, cx);
    });
    cx.on_action({
        let shell = shell.clone();
        move |_: &NewWindow, cx| {
            // The window that got the key can't be read until its dispatch ends.
            let shell = shell.clone();
            cx.defer(move |cx| {
                let folder = focused_folder_of_active_window(cx).unwrap_or_else(home_folder);
                open_window(Start::Folder(&folder), shell, cx);
            });
        }
    });
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        } else {
            save_soon(cx);
        }
    })
    .detach();
    // A quit from the Dock menu or from logging out doesn't go through `Quit`.
    cx.on_app_quit(|cx| {
        save_now(cx);
        end_all_shells(cx);
        async {}
    })
    .detach();
    cx.observe_global::<settings::FontSizeChange>(save_soon)
        .detach();

    let Saved {
        windows,
        font_size_change,
    } = saved_path.as_deref().map_or_default(saved::load);
    settings::set_font_size_change(font_size_change, cx);
    if windows.is_empty() {
        open_window(Start::Folder(&home_folder()), shell.clone(), cx);
    }
    for window in &windows {
        open_window(Start::Saved(window), shell.clone(), cx);
    }
}

/// Ends the app as `ending` says once the dispatch of the action ends, because the window
/// that got the key can't be read until then.
fn end_after_dispatch(ending: Ending, cx: &mut App) {
    cx.defer(move |cx| end(ending, cx));
}

/// What a window opens with.
#[derive(Clone, Copy)]
enum Start<'a> {
    /// The window as it was saved.
    Saved(&'a SavedWindow),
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
    let saved_bounds = match start {
        Start::Saved(saved) => saved.bounds,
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
            Start::Saved(saved) => RutaWindow::from_saved(shell, saved, window, cx),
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
    let windows: Vec<SavedWindow> = ruta_windows(cx)
        .into_iter()
        .filter_map(|handle| {
            handle
                .update(cx, |this, window, cx| this.saved(window, cx))
                .ok()
        })
        .collect();
    let saved = Saved {
        windows,
        font_size_change: settings::font_size_change(cx),
    };
    let saving = cx.global_mut::<Saving>();
    saving.taken += 1;
    Some(Write {
        writer: saving.writer.clone(),
        number: saving.taken,
        saved,
    })
}

/// How the app ends once it saved the windows.
enum Ending {
    Quit,
    /// A restart that starts this path, the program file or the app bundle around it, after
    /// the app quit. The launch restores the saved windows.
    Restart(PathBuf),
}

impl Ending {
    /// The detail and the answer of the confirmation while a command runs.
    fn confirmation(&self) -> (&'static str, &'static str) {
        match self {
            Ending::Quit => ("Quitting ends it.", "Quit"),
            Ending::Restart(_) => ("Restarting ends it.", "Restart"),
        }
    }
}

/// Saves the windows and ends the app as `ending` says. GPUI can't cancel a quit once it has
/// started, so the confirmation comes first.
fn end(ending: Ending, cx: &mut App) {
    let running = ruta_windows(cx).into_iter().any(|handle| {
        handle
            .read_with(cx, RutaWindow::has_running_command)
            .unwrap_or(false)
    });
    let asking = cx.active_window().or_else(|| cx.windows().first().copied());
    let Some(asking) = asking.filter(|_| running) else {
        save_and_end(ending, cx);
        return;
    };
    let (detail, answer) = ending.confirmation();
    // The update fails only once the window that asks is closed, and then the app has no
    // window left to ask in and nothing left to quit.
    asking
        .update(cx, |_, window, cx| {
            let ends = ask_before_ending("A command is running.", detail, answer, window, cx);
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
    save_now(cx);
    match ending {
        Ending::Quit => cx.quit(),
        Ending::Restart(path) => {
            cx.set_restart_path(path);
            cx.restart();
        }
    }
}

// These tests run `/bin/sh` in each terminal.
#[cfg(all(test, unix))]
mod tests;
