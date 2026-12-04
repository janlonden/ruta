//! The app's windows: the windows a launch restores, the command that opens a new window,
//! saving the arrangement on quit, and the confirmation before quitting or restarting. This
//! module is in the shell. `docs/design.md`, sections "Windows and quitting" and "Updates",
//! holds the rules.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext, Bounds, WindowHandle, point, px, size};

use crate::actions::{NewWindow, Quit, Restart};
use crate::confirmation_view::ask_before_ending;
use crate::saved::{self, Saved, SavedWindow};
use crate::settings;
use crate::shell_program::Shell;
use crate::update;
use crate::window::{RutaWindow, home_folder, start_notifications};

/// Opens the saved windows, or one window on a first launch, and starts the checks for an
/// Update. A terminal runs the user's login shell when the config file names no shell.
pub fn start(cx: &mut App) {
    start_notifications(cx);
    crate::updates::start(cx);
    crate::claude_bell::start(cx);
    start_with(saved::default_path(), Shell::login(), cx);
}

/// `start` with the saved arrangement at `saved_path`, and terminals that run `shell` when the
/// config file names none.
// The handlers below keep `saved_path` and `shell` after this call returns, so the function
// takes them owned and hands each handler a clone.
#[allow(clippy::needless_pass_by_value)]
fn start_with(saved_path: Option<PathBuf>, shell: Shell, cx: &mut App) {
    cx.on_action({
        let saved_path = saved_path.clone();
        move |_: &Quit, cx| end_after_dispatch(saved_path.clone(), Ending::Quit, cx)
    });
    cx.on_action({
        let saved_path = saved_path.clone();
        move |_: &Restart, cx| {
            // The palette and the update pill offer the restart only once the program file
            // changed.
            let Some(program) = crate::updates::changed_program(cx) else {
                return;
            };
            let ending = Ending::Restart(update::restart_path(program).to_path_buf());
            end_after_dispatch(saved_path.clone(), ending, cx);
        }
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
        }
    })
    .detach();
    // A quit from the Dock menu or from logging out doesn't go through `Quit`.
    cx.on_app_quit({
        let saved_path = saved_path.clone();
        move |cx| {
            save(saved_path.as_deref(), cx);
            async {}
        }
    })
    .detach();

    let Saved {
        windows,
        font_size_change,
        claude_bell_declined,
    } = saved_path.as_deref().map_or_default(saved::load);
    settings::set_font_size_change(font_size_change, cx);
    crate::claude_bell::set_declined(claude_bell_declined, cx);
    if windows.is_empty() {
        open_window(Start::Folder(&home_folder()), shell.clone(), cx);
    }
    for window in &windows {
        open_window(Start::Saved(window), shell.clone(), cx);
    }
}

/// Ends the app as `ending` says once the dispatch of the action ends, because the window
/// that got the key can't be read until then.
fn end_after_dispatch(saved_path: Option<PathBuf>, ending: Ending, cx: &mut App) {
    cx.defer(move |cx| end(saved_path, ending, cx));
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
    if let Err(error) = opened {
        eprintln!("ruta: could not open a window: {error}");
    }
}

fn ruta_windows(cx: &App) -> Vec<WindowHandle<RutaWindow>> {
    cx.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<RutaWindow>())
        .collect()
}

fn save(saved_path: Option<&Path>, cx: &mut App) {
    let Some(path) = saved_path else {
        return;
    };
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
        claude_bell_declined: crate::claude_bell::is_declined(cx),
    };
    if let Err(error) = saved::save(path, &saved) {
        eprintln!(
            "ruta: could not save the windows to {}: {error:#}",
            path.display()
        );
    }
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
fn end(saved_path: Option<PathBuf>, ending: Ending, cx: &mut App) {
    let running = ruta_windows(cx).into_iter().any(|handle| {
        handle
            .read_with(cx, RutaWindow::has_running_command)
            .unwrap_or(false)
    });
    let asking = cx.active_window().or_else(|| cx.windows().first().copied());
    let Some(asking) = asking.filter(|_| running) else {
        save_and_end(saved_path.as_deref(), ending, cx);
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
                    cx.update(|cx| save_and_end(saved_path.as_deref(), ending, cx));
                }
            })
            .detach();
        })
        .ok();
}

fn save_and_end(saved_path: Option<&Path>, ending: Ending, cx: &mut App) {
    save(saved_path, cx);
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
