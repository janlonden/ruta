//! The app's windows: the windows a launch restores, the command that opens a new window,
//! and the ending of the app that the core module `ending` plans. `windows/saving.rs` saves
//! the windows after each change and at the end. This module is in the shell. `docs/design.md`, sections "Windows and
//! quitting" and "Updates", holds the rules.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use futures::StreamExt;
use gpui::{App, AppContext, Bounds, Global, Task, WindowHandle, point, px, size};

use crate::actions::{EndAllAndQuit, NewWindow, Quit, Restart};
use crate::confirmation_view::ask_before_ending;
use crate::ending::{Confirmation, Ending, Plan, Save, Shells, ShellsAtEnd, Then};
use crate::saved::{self, ReadyStart, RestoredWindow, Saved, SavedWindow, files_to_read};
use crate::settings;
use crate::shell_host::{
    program_speaks_this_version, read_terminal_files, remove_left_over_files,
    terminals_folder_next_to,
};
use crate::shell_host_connection::{
    self, disconnect, end_all_shells, end_shell_host_of_other_version, host_id,
    other_version_shells, running_commands, running_shells, shell_count,
};
use crate::shell_program::Shell;
use crate::update;
use crate::window::{RutaWindow, home_folder, start_notifications};

/// Opens the saved windows, or one window on a first launch, and starts the checks for an
/// Update. A terminal runs the user's login shell when the config file names no shell. A
/// launch while another Ruta of the same program is connected to the shell host asks that Ruta
/// for a new window and quits, so only one Ruta talks to a shell host.
pub fn start(cx: &mut App) {
    shell_host_connection::connect(cx);
    if shell_host_connection::hand_over(cx) {
        cx.quit();
        return;
    }
    start_notifications(cx);
    crate::updates::start(cx);
    crate::claude_notifications::start(cx);
    crate::window::find_claude_sessions(cx);
    start_with(saved::default_path(), Shell::login(), cx);
}

/// What the app was launched with, which every window that it opens needs.
#[derive(Clone)]
struct Launch {
    /// The shell of a terminal when the config file names none.
    shell: Shell,
    /// The folder of the terminal files next to the saved windows, or `None` without a state
    /// file.
    terminals: Option<PathBuf>,
}

/// `start` with the saved arrangement at `saved_path`, and terminals that run `shell` when the
/// config file names none.
fn start_with(saved_path: Option<PathBuf>, shell: Shell, cx: &mut App) {
    let saved = saved_path.as_deref().map_or_default(saved::load);
    let launch = Launch {
        shell,
        terminals: saved_path.as_deref().and_then(terminals_folder_next_to),
    };
    if let Some(path) = saved_path {
        // While the shell host speaks another protocol version no terminal can start, and the
        // file belongs to the Ruta that can talk to it.
        let loaded = other_version_shells(cx).is_some().then(|| saved.clone());
        saving::start_saving(path, loaded, cx);
    }
    cx.set_global(Closed(None));
    cx.on_action(|_: &Quit, cx| end_after_dispatch(Ending::Quit, cx));
    cx.on_action(|_: &EndAllAndQuit, cx| end_after_dispatch(Ending::EndAll, cx));
    cx.on_action(|_: &Restart, cx| restart(cx));
    cx.on_action({
        let launch = launch.clone();
        move |_: &NewWindow, cx| {
            // The window that got the key can't be read until its dispatch ends.
            let launch = launch.clone();
            cx.defer(move |cx| open_new_window(&launch, cx));
        }
    });
    if let Some(mut requests) = shell_host_connection::window_requests(cx) {
        let launch = launch.clone();
        cx.spawn(async move |cx| {
            while requests.next().await.is_some() {
                cx.update(|cx| {
                    open_new_window(&launch, cx);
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
        saving::save_now(Save::WithShells, cx);
        disconnect(cx);
        async {}
    })
    .detach();
    cx.observe_global::<settings::FontSizeChange>(save_soon)
        .detach();
    cx.observe_global::<settings::DiffFormChoice>(save_soon)
        .detach();
    cx.observe_global::<settings::PreviewPlaceChoice>(save_soon)
        .detach();
    cx.observe_global::<settings::SidebarWidth>(save_soon)
        .detach();
    cx.observe_global::<settings::PanelWidth>(save_soon)
        .detach();

    settings::set_font_size_change(saved.font_size_change, cx);
    settings::set_sidebar_width(saved.sidebar_width, cx);
    settings::set_panel_width(saved.panel_width, cx);
    crate::claude_notifications::set_declined(saved.claude_notifications_declined, cx);
    settings::set_diff_form(saved.diff_form, cx);
    settings::set_preview_place(saved.preview_place, cx);
    let shows_welcome = !saved.has_seen_welcome();
    let opened = open_restored(&saved, &launch, cx);
    cx.spawn(async move |cx| {
        opened.await;
        cx.update(|cx| {
            remove_left_over_terminal_files(saved.terminal_files(), launch.terminals, cx);
            if shows_welcome {
                show_welcome(cx);
            }
            ask_to_end_other_version(cx);
        });
    })
    .detach();
}

/// Removes the terminal files in the folder `terminals` that the saved windows of the launch
/// don't name in `named`, off the main thread. It keeps the files of the shell host that the
/// launch listed, because the launch shows each of its shells. Without a shell host that
/// answered, it keeps every file for the next launch (`docs/design.md`, Windows and quitting).
fn remove_left_over_terminal_files(named: Vec<String>, terminals: Option<PathBuf>, cx: &App) {
    if let (Some(host), Some(terminals)) = (host_id(cx), terminals) {
        cx.background_spawn(async move { remove_left_over_files(&terminals, &named, host) })
            .detach();
    }
}

/// Shows the welcome over the grid of the first window, as a first launch does
/// (`docs/design.md`, Welcome).
fn show_welcome(cx: &mut App) {
    let Some(first) = ruta_windows(cx).into_iter().next() else {
        return;
    };
    // The window is open, as the launch just opened it, and a window that closed since has no
    // grid to show the welcome on.
    first.update(cx, RutaWindow::show_welcome).ok();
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
/// the home folder when none is left to open. When their new shells have terminal files, the
/// windows open once the files are read off the main thread. The task ends when the windows
/// are open.
fn open_restored(saved: &Saved, launch: &Launch, cx: &mut App) -> Task<()> {
    let running = running_shells(cx);
    let size = settings::config(cx).grid;
    let windows = saved.restore(size, &home_folder(), Path::is_dir, running.as_ref());
    let files = files_to_read(&windows);
    let shell = launch.shell.clone();
    if files.is_empty() {
        open_windows(
            saved::ready(windows, running.as_ref(), HashMap::new()),
            &shell,
            cx,
        );
        return Task::ready(());
    }
    let terminals = launch.terminals.clone();
    let read = cx.background_spawn(async move {
        terminals.map_or_default(|terminals| read_terminal_files(&terminals, files))
    });
    cx.spawn(async move |cx| {
        // A terminal parses its restored text before its new shell's first output, so no
        // window opens before its files are read.
        let files = read.await;
        cx.update(|cx| open_windows(saved::ready(windows, running.as_ref(), files), &shell, cx));
    })
}

/// Opens `windows`, or one window in the home folder when there are none.
fn open_windows(windows: Vec<RestoredWindow<ReadyStart>>, shell: &Shell, cx: &mut App) {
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
fn open_new_window(launch: &Launch, cx: &mut App) {
    if let Some(closed) = cx.global_mut::<Closed>().0.take() {
        let saved = Saved {
            windows: vec![closed],
            font_size_change: settings::font_size_change(cx),
            claude_notifications_declined: crate::claude_notifications::is_declined(cx),
            diff_form: settings::diff_form(cx),
            preview_place: settings::preview_place(cx),
            sidebar_width: settings::sidebar_width(cx),
            panel_width: settings::panel_width(cx),
            shell_host: host_id(cx),
            // A launch shows the welcome when the file has no record of it, so every save after
            // the launch records it as seen.
            welcome_seen: true,
        };
        open_restored(&saved, launch, cx).detach();
        return;
    }
    let folder = focused_folder_of_active_window(cx).unwrap_or_else(home_folder);
    open_window(Start::Folder(&folder), launch.shell.clone(), cx);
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
    // The palette and the Update button offer the restart only once the program file changed.
    let Some(program) = crate::updates::changed_program(cx).map(Path::to_path_buf) else {
        return;
    };
    cx.spawn(async move |cx| {
        let path = update::restart_path(&program).to_path_buf();
        let same_version = cx
            .background_spawn(async move { program_speaks_this_version(&program) })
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
    Restored(RestoredWindow<ReadyStart>),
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

/// Ends the app as `ending` says, after its question when it asks one. GPUI can't cancel a
/// quit once it has started, so the question comes first.
fn end(ending: Ending, cx: &mut App) {
    let Some(question) = ending.confirmation(|| running_commands(cx)) else {
        carry_out(ending.plan(), cx);
        return;
    };
    if cx.windows().is_empty() {
        // On macOS with every window closed there is no window to ask in, so the last window
        // opens again, with its terminals, and asks.
        cx.dispatch_action(&NewWindow);
        cx.defer(move |cx| ask(ending, &question, cx));
        return;
    }
    ask(ending, &question, cx);
}

/// Asks `question` in the active window, or else the first one, and ends the app as `ending`
/// says on the answer that goes ahead, or as its Cancel says.
fn ask(ending: Ending, question: &Confirmation, cx: &mut App) {
    // Without a window, such as when the window that `end` opened failed to open, nothing
    // ends, because nothing could ask first.
    let Some(asking) = cx.active_window().or_else(|| cx.windows().first().copied()) else {
        return;
    };
    // The update fails only once the window that asks is closed, and then the app has no
    // window left to ask in and nothing left to quit.
    asking
        .update(cx, |_, window, cx| {
            let goes_ahead = ask_before_ending(
                &question.message,
                question.detail.as_deref(),
                question.answer,
                window,
                cx,
            );
            cx.spawn(async move |cx| {
                let ending = if goes_ahead.await {
                    Some(ending)
                } else {
                    ending.cancelled()
                };
                if let Some(ending) = ending {
                    cx.update(|cx| carry_out(ending.plan(), cx));
                }
            })
            .detach();
        })
        .ok();
}

/// Saves the windows, deals with the shells and quits or restarts, as `plan` says.
fn carry_out(plan: Plan, cx: &mut App) {
    saving::save_for_the_last_time(plan.save, cx);
    match plan.shells {
        ShellsAtEnd::Leave => {}
        ShellsAtEnd::EndAll => end_all_shells(cx),
        ShellsAtEnd::EndOtherVersion => end_shell_host_of_other_version(cx),
    }
    // The quit disconnects too, but a test's quit doesn't run it.
    disconnect(cx);
    match plan.then {
        Then::Quit => cx.quit(),
        Then::Restart(path) => {
            cx.set_restart_path(path);
            cx.restart();
        }
    }
}

mod saving;

pub(crate) use saving::save_soon;

// These tests run `/bin/sh` in each terminal, or `cmd.exe` on Windows.
#[cfg(test)]
mod tests;
