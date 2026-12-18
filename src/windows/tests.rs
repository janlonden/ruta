//! These tests start the app's windows from a saved file in a scratch folder. Each terminal
//! runs a real `/bin/sh`, or `cmd.exe` on Windows, except in the tests of the resume line in
//! PowerShell after a restart.

use std::path::{Path, PathBuf};

use gpui::{AnyWindowHandle, TestAppContext, VisualTestContext, WindowHandle};

use super::saving::SAVE_PAUSE;
use super::*;
use crate::actions::bind_default_keys;
#[cfg(unix)]
use crate::claude_notifications;
use crate::claude_session::SessionId;
use crate::command::Platform;
use crate::config::Config;
use crate::grid::tests::rect;
use crate::grid::{GridSize, TerminalId};
use crate::preview::{DiffForm, Place};
use crate::saved::tests::{hosted, terminal};
use crate::saved::{self, SavedWindow};
use crate::settings;
use crate::shell_host::{HostId, ShellId};
use crate::sidebar::{SidebarState, View};
use crate::status::Mark;
#[cfg(unix)]
use crate::status_poll::STATUS_INTERVAL;
use crate::testing::{self, sh};
use crate::updates;
use crate::window::RutaWindow;

#[cfg(windows)]
mod shell_integration;

fn start(saved_path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    cx.update(shell_host_connection::connect_to_test_host);
    launch(saved_path, cx)
}

/// Starts the app as its first launch does, with no state file at `saved_path`, so it shows
/// the welcome.
fn first_start(saved_path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    cx.update(shell_host_connection::connect_to_test_host);
    launch_with(saved_path, cx)
}

/// Starts the app as a launch does, with the shell host of the socket `socket`, which another
/// app of the test may have used before.
fn start_on(
    socket: &Path,
    saved_path: &Path,
    cx: &mut TestAppContext,
) -> Vec<WindowHandle<RutaWindow>> {
    cx.update(|cx| shell_host_connection::connect_to_test_host_at(socket, cx));
    launch(saved_path, cx)
}

/// Starts the app as a launch after the first does, so the welcome doesn't take the keyboard
/// from the terminals. Without a state file at `saved_path` it writes one that records only
/// that the welcome was seen.
fn launch(saved_path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    if !saved_path.exists() {
        let seen = saved::Saved {
            welcome_seen: true,
            ..saved::Saved::default()
        };
        saved::save(saved_path, &seen).unwrap();
    }
    launch_with(saved_path, cx)
}

/// Starts the app with the state file at `saved_path` as it is.
fn launch_with(saved_path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    launch_running(saved_path, sh(), cx)
}

/// Starts the app with the state file at `saved_path` as it is, with terminals that run
/// `shell`.
fn launch_running(
    saved_path: &Path,
    shell: Shell,
    cx: &mut TestAppContext,
) -> Vec<WindowHandle<RutaWindow>> {
    cx.executor().allow_parking();
    cx.update(bind_default_keys);
    cx.update(|cx| start_with(Some(saved_path.to_path_buf()), shell, cx));
    cx.run_until_parked();
    ruta_windows(cx)
}

/// A shell host that runs in a thread of the test, and its socket.
fn shell_host() -> (PathBuf, std::thread::JoinHandle<()>) {
    let socket = crate::shell_host::tests::new_socket();
    let host = crate::shell_host::tests::serve_in_thread(&socket);
    (socket, host)
}

/// A command line that runs for 30 seconds, in the shell of the tests.
const SLEEP: &str = if cfg!(windows) {
    "ping -n 30 127.0.0.1 >NUL"
} else {
    "sleep 30"
};

/// A command line that runs for about half a second.
const SHORT_SLEEP: &str = if cfg!(windows) {
    "ping -n 2 127.0.0.1 >NUL"
} else {
    "sleep 0.5"
};

/// A command line that runs `first` and then `second`.
fn both(first: &str, second: &str) -> String {
    let and = if cfg!(windows) { "&" } else { ";" };
    format!("{first} {and} {second}")
}

/// A command line that prints `word` with a text that the shell fills in, and what it prints.
/// The typed line on the screen doesn't hold what the output holds.
fn echo(word: &str) -> (String, String) {
    if cfg!(windows) {
        (format!("echo {word}-%OS%"), format!("{word}-Windows_NT"))
    } else {
        (format!("echo {word}-$((6*7))"), format!("{word}-42"))
    }
}

/// A command line that changes to `folder`.
fn cd(folder: &Path) -> String {
    if cfg!(windows) {
        format!("cd /d \"{}\"", folder.display())
    } else {
        format!("cd {}", folder.display())
    }
}

/// Types `line` at once and Enter into the focused terminal of `window`.
fn type_line_into(window: WindowHandle<RutaWindow>, line: &str, cx: &mut TestAppContext) {
    let mut window_cx = VisualTestContext::from_window(window.into(), cx);
    testing::type_line_at_once(line, &mut window_cx);
}

/// The text on the screen of terminal `id`, line after line with no line breaks.
fn screen(window: WindowHandle<RutaWindow>, id: TerminalId, cx: &mut TestAppContext) -> String {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).map_or_else(String::new, |view| {
                view.read(cx)
                    .pty()
                    .term()
                    .lock()
                    .renderable_content()
                    .display_iter
                    .map(|cell| cell.c)
                    .collect()
            })
        })
        .unwrap()
}

#[cfg(unix)]
fn mark(window: WindowHandle<RutaWindow>, id: TerminalId, cx: &mut TestAppContext) -> Mark {
    window
        .read_with(cx, |this, _| this.status(id).unwrap().mark())
        .unwrap()
}

/// The shells that run in the shell host of `socket`, as another connection lists them.
fn running_shells(socket: &Path) -> usize {
    crate::shell_host::Connection::connect(socket)
        .unwrap()
        .list()
        .unwrap()
        .shells
        .len()
}

/// Waits until the shell host of `socket` has no window connected but the one that asks. A
/// quit closes the window's connection at once, and the shell host's thread of that
/// connection forgets the window later. Until then the shell host sends the window's output
/// to it, and the output counts as received.
fn wait_until_no_window_is_connected(socket: &Path) {
    let asking = crate::shell_host::Connection::connect(socket).unwrap();
    testing::wait_for("the shell host forgets the window", || {
        !asking.hand_over().unwrap()
    });
}

/// `windows` as they are saved without the shells of the shell host, which a test can't
/// know beforehand.
fn without_shells(windows: Vec<SavedWindow>) -> Vec<SavedWindow> {
    saved_windows(windows, 0).without_shells().windows
}

fn ruta_windows(cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    cx.update(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|window: AnyWindowHandle| window.downcast::<RutaWindow>())
            .collect()
    })
}

/// Runs the app until a condition that a shell makes true holds.
fn wait_for(
    what: &str,
    cx: &mut TestAppContext,
    mut condition: impl FnMut(&mut TestAppContext) -> bool,
) {
    testing::wait_for(what, || {
        cx.run_until_parked();
        condition(cx)
    });
}

/// The terminal's folder as its shell reports it.
fn folder(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| this.terminal(id)?.read(cx).pty().folder())
        .unwrap()
}

/// The focused terminal of `window`.
fn focused_terminal(window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) -> TerminalId {
    window
        .read_with(cx, |this, _| this.arrangement().focused().unwrap())
        .unwrap()
}

fn has_running_command(window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) -> bool {
    window
        .read_with(cx, RutaWindow::has_running_command)
        .unwrap()
}

/// Two windows: one with two terminals, a minimized one and the sidebar hidden, and one with
/// a renamed terminal and the changes list. Each terminal has a folder of its own in
/// `scratch`.
fn two_windows(scratch: &Path) -> Vec<SavedWindow> {
    let folder = |name: &str| {
        let folder = scratch.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    };
    vec![
        SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(24, 12).unwrap()),
            terminals: vec![
                terminal(rect(0, 0, 12, 12), folder("a"), None),
                terminal(rect(12, 0, 12, 12), folder("b"), None),
            ],
            minimized: vec![terminal(rect(12, 6, 12, 6), folder("c"), Some("server"))],
            focused: Some(1),
            sidebar: SidebarState {
                shown: false,
                view: View::FileTree,
            },
        },
        SavedWindow {
            bounds: None,
            grid: Some(GridSize::new(24, 12).unwrap()),
            terminals: vec![terminal(rect(0, 0, 24, 12), folder("d"), Some("logs"))],
            minimized: vec![],
            focused: Some(0),
            sidebar: SidebarState {
                shown: true,
                view: View::ChangesList,
            },
        },
    ]
}

fn saved_windows(windows: Vec<SavedWindow>, font_size_change: i32) -> saved::Saved {
    saved::Saved {
        windows,
        font_size_change,
        claude_notifications_declined: false,
        diff_form: DiffForm::Unified,
        preview_place: Place::Over,
        sidebar_width: None,
        panel_width: None,
        shell_host: None,
        welcome_seen: false,
    }
}

fn welcome_is_open(window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) -> bool {
    window
        .read_with(cx, |this, _| this.welcome().is_some())
        .unwrap()
}

fn without_bounds(windows: Vec<SavedWindow>) -> Vec<SavedWindow> {
    windows
        .into_iter()
        .map(|window| SavedWindow {
            bounds: None,
            ..window
        })
        .collect()
}

#[gpui::test]
fn a_launch_restores_both_windows_with_their_sidebars_and_idle_shells_in_their_folders(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("restore");
    let path = scratch.join("windows.json");
    saved::save(&path, &saved_windows(two_windows(&scratch), 0)).unwrap();

    let windows = start(&path, cx);
    assert_eq!(windows.len(), 2);

    let first = windows[0]
        .read_with(cx, |this, _| {
            let arrangement = this.arrangement();
            (
                arrangement.grid().terminals().collect::<Vec<_>>(),
                arrangement.focused(),
                this.arrangement()
                    .minimized_terminals()
                    .into_iter()
                    .map(|terminal| terminal.title)
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap();
    assert_eq!(
        first,
        (
            vec![
                (TerminalId(1), rect(0, 0, 12, 12)),
                (TerminalId(2), rect(12, 0, 12, 12))
            ],
            Some(TerminalId(2)),
            vec!["server".to_string()],
        )
    );
    let second_title = windows[1]
        .read_with(cx, |this, _| {
            this.status(TerminalId(1)).unwrap().title().to_string()
        })
        .unwrap();
    assert_eq!(second_title, "logs");
    let sidebars: Vec<SidebarState> = windows
        .iter()
        .map(|window| window.read_with(cx, RutaWindow::sidebar_state).unwrap())
        .collect();
    assert_eq!(
        sidebars,
        vec![
            SidebarState {
                shown: false,
                view: View::FileTree,
            },
            SidebarState {
                shown: true,
                view: View::ChangesList,
            },
        ]
    );

    for (window, id, name) in [
        (windows[0], 1, "a"),
        (windows[0], 2, "b"),
        (windows[0], 3, "c"),
        (windows[1], 1, "d"),
    ] {
        let expected = scratch.join(name);
        wait_for(&format!("the shell starts in {name}"), cx, |cx| {
            folder(window, TerminalId(id), cx).as_ref() == Some(&expected)
        });
        let mark = window
            .read_with(cx, |this, _| this.status(TerminalId(id)).unwrap().mark())
            .unwrap();
        assert_eq!(mark, Mark::Idle);
    }
}

#[gpui::test]
fn quitting_saves_the_windows_as_the_launch_restored_them(cx: &mut TestAppContext) {
    let scratch = testing::folder("save");
    let path = scratch.join("windows.json");
    saved::save(&path, &saved_windows(two_windows(&scratch), 0)).unwrap();
    let windows = start(&path, cx);
    wait_for("every shell started", cx, |cx| {
        folder(windows[0], TerminalId(3), cx).is_some()
            && folder(windows[1], TerminalId(1), cx).is_some()
    });
    std::fs::remove_file(&path).unwrap();

    cx.quit();
    assert_eq!(
        without_shells(without_bounds(saved::load(&path).windows)),
        two_windows(&scratch)
    );
}

#[gpui::test]
fn a_launch_restores_the_font_size_change_and_quitting_saves_it(cx: &mut TestAppContext) {
    let scratch = testing::folder("font-size-change");
    let path = scratch.join("windows.json");
    cx.update(|cx| settings::set_font_size_change(0, cx));
    saved::save(&path, &saved_windows(two_windows(&scratch), 4)).unwrap();
    let windows = start(&path, cx);
    assert_eq!(cx.update(|cx| settings::font_size_change(cx)), 4);
    assert_eq!(cx.update(|cx| crate::look::font_size(cx)), 16.);

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-="));
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).font_size_change, 5);
}

#[gpui::test]
fn a_launch_opens_a_diff_in_the_saved_form_and_a_quit_saves_the_last_switch(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("diff-form-launch", &[("a.txt", "a\n")]);
    testing::write(&repo, "a.txt", "a\nmore\n");
    let path = testing::folder("diff-form-launch-state").join("windows.json");
    let window = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: vec![terminal(rect(0, 0, 24, 12), repo, None)],
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState {
            shown: true,
            view: View::ChangesList,
        },
    };
    let saved = saved::Saved {
        diff_form: DiffForm::SideBySide,
        preview_place: Place::Over,
        ..saved_windows(vec![window], 0)
    };
    saved::save(&path, &saved).unwrap();
    let windows = start(&path, cx);
    let diff_form =
        |cx: &mut TestAppContext| windows[0].read_with(cx, RutaWindow::diff_form).unwrap();
    wait_for("the changes list shows the change", cx, |cx| {
        windows[0].read_with(cx, RutaWindow::changed_files).unwrap() == 1
    });

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g enter"));
    wait_for("the diff shows", cx, |cx| diff_form(cx).is_some());
    assert_eq!(diff_form(cx), Some(DiffForm::SideBySide));

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.run_until_parked();
    let segment = window_cx.debug_bounds("preview-Unified").unwrap().center();
    window_cx.simulate_click(segment, gpui::Modifiers::default());
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).diff_form, DiffForm::Unified);
}

#[gpui::test]
fn a_launch_restores_the_place_of_the_preview_and_a_quit_saves_the_last_move(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("preview-place-launch");
    let path = scratch.join("windows.json");
    let saved = saved::Saved {
        preview_place: Place::Beside,
        ..saved_windows(two_windows(&scratch), 0)
    };
    saved::save(&path, &saved).unwrap();
    let windows = start(&path, cx);
    assert_eq!(cx.update(|cx| settings::preview_place(cx)), Place::Beside);

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.dispatch_action(crate::actions::ShowPreviewOver);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).preview_place, Place::Over);
}

#[gpui::test]
fn a_launch_restores_the_sidebar_width_and_quitting_saves_it(cx: &mut TestAppContext) {
    let scratch = testing::folder("sidebar-width");
    let path = scratch.join("windows.json");
    let saved = saved::Saved {
        sidebar_width: Some(40),
        panel_width: None,
        ..saved_windows(two_windows(&scratch), 0)
    };
    saved::save(&path, &saved).unwrap();
    let windows = start(&path, cx);
    assert_eq!(cx.update(|cx| settings::sidebar_width(cx)), Some(40));
    // The second window shows its sidebar.
    let mut window_cx = VisualTestContext::from_window(windows[1].into(), cx);
    window_cx.run_until_parked();
    let character = window_cx.update(|window, cx| crate::look::character_width(window, cx));
    let width = window_cx.debug_bounds("sidebar").unwrap().size.width;
    assert!((width - character * 40.).abs() < gpui::px(1.), "{width:?}");

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).sidebar_width, Some(40));
}

#[gpui::test]
fn a_launch_restores_the_width_of_the_preview_beside_the_grid_and_quitting_saves_it(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("panel-width");
    let path = scratch.join("windows.json");
    let saved = saved::Saved {
        panel_width: Some(60),
        ..saved_windows(two_windows(&scratch), 0)
    };
    saved::save(&path, &saved).unwrap();
    let windows = start(&path, cx);
    assert_eq!(cx.update(|cx| settings::panel_width(cx)), Some(60));

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).panel_width, Some(60));
}

#[gpui::test]
fn a_launch_from_a_file_without_a_change_has_the_font_size_of_the_config(cx: &mut TestAppContext) {
    let path = testing::folder("no-font-size-change").join("windows.json");
    cx.update(|cx| settings::set_font_size_change(3, cx));
    start(&path, cx);
    assert_eq!(cx.update(|cx| settings::font_size_change(cx)), 0);
}

#[gpui::test]
fn the_first_window_opens_with_the_grid_size_and_font_of_the_config_file(cx: &mut TestAppContext) {
    let scratch = testing::folder("launch-config");
    let config_path = scratch.join("ruta").join("config.toml");
    testing::write(
        &scratch,
        "ruta/config.toml",
        "[grid]\ncolumns = 30\n[font]\nfamily = \"Menlo\"\n",
    );
    let saved_path = scratch.join("windows.json");
    cx.executor().allow_parking();
    cx.update(|cx| {
        shell_host_connection::connect_to_test_host(cx);
        settings::watch(
            config_path,
            move |cx| start_with(Some(saved_path), sh(), cx),
            cx,
        );
    });
    // The file is read off the main thread, so no window opens, and none draws a frame, with
    // the defaults in the meantime.
    assert_eq!(ruta_windows(cx).len(), 0);
    assert_eq!(
        cx.update(|cx| settings::config(cx).grid.columns()),
        crate::config::COLUMNS
    );

    wait_for("the first window", cx, |cx| !ruta_windows(cx).is_empty());
    let window = ruta_windows(cx)[0];
    let (columns, family) = window
        .read_with(cx, |this, cx| {
            (
                this.arrangement().grid().columns(),
                crate::look::font_family(cx),
            )
        })
        .unwrap();
    assert_eq!(columns, 30);
    assert_eq!(family.as_ref(), "Menlo");
}

#[gpui::test]
fn a_first_launch_opens_one_window_with_one_terminal(cx: &mut TestAppContext) {
    let path = testing::folder("first").join("windows.json");
    let windows = first_start(&path, cx);
    assert_eq!(windows.len(), 1);
    let count = windows[0]
        .read_with(cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap();
    assert_eq!(count, 1);
}

#[gpui::test]
fn a_terminals_shell_finds_ruta_named_in_its_environment(cx: &mut TestAppContext) {
    let path = testing::folder("named").join("windows.json");
    let windows = start(&path, cx);
    let line = if cfg!(windows) {
        "echo [%RUTA%-%TERM_PROGRAM%]"
    } else {
        "echo \"[$RUTA-$TERM_PROGRAM]\""
    };
    type_line_into(windows[0], line, cx);
    wait_for("the shell prints the variables", cx, |cx| {
        screen(windows[0], TerminalId(1), cx).contains("[1-ruta]")
    });
}

#[gpui::test]
fn a_launch_without_a_state_file_shows_the_welcome(cx: &mut TestAppContext) {
    let path = testing::folder("welcome-first").join("windows.json");
    let windows = first_start(&path, cx);
    assert!(welcome_is_open(windows[0], cx));
}

#[gpui::test]
fn the_state_file_records_the_welcome_once_it_shows(cx: &mut TestAppContext) {
    let path = testing::folder("welcome-recorded").join("windows.json");
    first_start(&path, cx);
    cx.executor().advance_clock(SAVE_PAUSE);
    cx.run_until_parked();
    assert!(saved::load(&path).welcome_seen);
}

#[gpui::test]
fn the_launch_after_the_welcome_showed_does_not_show_it(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("welcome-second").join("windows.json");
    let windows = first_start(&path, cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    // Saved windows count as seen too, so the file keeps only the record, as after the last
    // shell exits.
    let saved = saved::Saved {
        windows: Vec::new(),
        ..saved::load(&path)
    };
    saved::save(&path, &saved).unwrap();

    let windows = start(&path, cx_b);
    assert!(!welcome_is_open(windows[0], cx_b));
}

#[gpui::test]
fn a_state_file_with_saved_windows_and_no_record_of_the_welcome_does_not_show_it(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("welcome-update");
    let path = scratch.join("windows.json");
    saved::save(&path, &saved_windows(two_windows(&scratch), 0)).unwrap();
    let windows = start(&path, cx);
    assert!(windows.iter().all(|&window| !welcome_is_open(window, cx)));
}

#[gpui::test]
fn the_new_window_key_opens_a_window_with_one_terminal(cx: &mut TestAppContext) {
    let path = testing::folder("new-window").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-n"));
    let windows = ruta_windows(cx);
    assert_eq!(windows.len(), 2);
    let count = windows[1]
        .read_with(cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap();
    assert_eq!(count, 1);
}

/// The keys go to the terminal that has the keyboard, so the commands win over the xterm
/// sequences that the keys would send to its shell.
#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn alt_and_an_arrow_moves_the_focus_and_alt_shift_and_an_arrow_swaps(cx: &mut TestAppContext) {
    let path = testing::folder("alt-arrows").join("windows.json");
    let windows = start(&path, cx);
    let left = focused_terminal(windows[0], cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let right = focused_terminal(windows[0], cx);
    assert_ne!(right, left);

    window_cx.simulate_keystrokes("alt-left");
    assert_eq!(focused_terminal(windows[0], cx), left);

    window_cx.simulate_keystrokes("alt-shift-right");
    let terminals = windows[0]
        .read_with(cx, |this, _| {
            this.arrangement().grid().terminals().collect::<Vec<_>>()
        })
        .unwrap();
    assert_eq!(
        terminals,
        vec![(left, rect(12, 0, 12, 12)), (right, rect(0, 0, 12, 12))]
    );
    assert_eq!(focused_terminal(windows[0], cx), left);
}

#[gpui::test]
fn a_new_window_opens_in_the_folder_of_the_focused_terminal(cx: &mut TestAppContext) {
    let scratch = testing::folder("new-window-folder");
    let path = scratch.join("windows.json");
    let first = two_windows(&scratch).remove(1);
    saved::save(&path, &saved_windows(vec![first], 0)).unwrap();
    let windows = start(&path, cx);
    let expected = folder(windows[0], focused_terminal(windows[0], cx), cx);
    assert!(
        expected
            .as_ref()
            .is_some_and(|folder| folder.ends_with("d"))
    );

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    // The test platform has no active window until one asks to be.
    window_cx.update(|window, _| window.activate_window());
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-n"));
    let windows = ruta_windows(cx);
    assert_eq!(windows.len(), 2);
    assert_eq!(
        folder(windows[1], focused_terminal(windows[1], cx), cx),
        expected
    );
}

#[gpui::test]
fn without_an_active_ruta_window_a_new_window_opens_in_the_home_folder(cx: &mut TestAppContext) {
    let scratch = testing::folder("new-window-home");
    let path = scratch.join("windows.json");
    let first = two_windows(&scratch).remove(1);
    saved::save(&path, &saved_windows(vec![first], 0)).unwrap();
    let windows = start(&path, cx);
    assert!(
        folder(windows[0], focused_terminal(windows[0], cx), cx)
            .is_some_and(|folder| folder.ends_with("d"))
    );

    // The test platform has no active window until one asks to be, as when every window is
    // closed or another app's window is in front.
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-n"));
    let windows = ruta_windows(cx);
    assert_eq!(windows.len(), 2);
    let home = std::fs::canonicalize(crate::window::home_folder()).unwrap();
    wait_for("the shell reports its folder", cx, |cx| {
        folder(windows[1], focused_terminal(windows[1], cx), cx)
            .and_then(|folder| std::fs::canonicalize(folder).ok())
            .is_some_and(|folder| folder == home)
    });
}

/// The folder of the first terminal of the first window in the state file at `path`.
#[cfg(unix)]
fn saved_folder(path: &Path) -> Option<PathBuf> {
    let saved = saved::load(path);
    Some(saved.windows.first()?.terminals.first()?.folder.clone())
}

// The test needs a `cd` without output. `testing::QUIET_PROMPT` quiets `/bin/sh`. On Windows
// a shell's folder reaches Ruta only as output, the OSC 7 or OSC 9;9 that its prompt prints.
#[cfg(unix)]
#[gpui::test]
fn after_a_key_ends_the_rest_of_the_status_poll_its_next_round_saves_the_folder_of_a_quiet_cd(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("save-after-rest");
    let path = scratch.join("windows.json");
    let moved = scratch.join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    let windows = start(&path, cx);
    let id = focused_terminal(windows[0], cx);
    let write = |bytes: Vec<u8>, cx: &mut TestAppContext| {
        windows[0]
            .read_with(cx, |this, cx| {
                this.terminal(id).unwrap().read(cx).pty().write(bytes);
            })
            .unwrap();
    };
    write(testing::QUIET_PROMPT.to_vec(), cx);
    testing::wait_for("the status poll rests", || {
        cx.executor().advance_clock(STATUS_INTERVAL);
        cx.run_until_parked();
        windows[0]
            .read_with(cx, |this, _| this.status_poll_rests())
            .unwrap()
    });
    write(format!("cd '{}'\r", moved.display()).into_bytes(), cx);
    wait_for("the shell is in the new folder", cx, |cx| {
        folder(windows[0], id, cx).as_ref() == Some(&moved)
    });
    cx.executor()
        .advance_clock(STATUS_INTERVAL * 2 + SAVE_PAUSE);
    cx.run_until_parked();
    assert_ne!(saved_folder(&path).as_ref(), Some(&moved));

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes("a");
    cx.executor().advance_clock(STATUS_INTERVAL + SAVE_PAUSE);
    cx.run_until_parked();
    assert_eq!(saved_folder(&path), Some(moved));
}

#[gpui::test]
fn quitting_while_idle_saves_without_asking(cx: &mut TestAppContext) {
    let path = testing::folder("quit-idle").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    assert!(!window_cx.has_pending_prompt());
    assert_eq!(saved::load(&path).windows.len(), 1);
}

#[gpui::test]
fn quitting_with_a_running_command_saves_without_asking(cx: &mut TestAppContext) {
    let path = testing::folder("quit-running").join("windows.json");
    let windows = start(&path, cx);
    type_line_into(windows[0], SLEEP, cx);
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    assert!(!window_cx.has_pending_prompt());
    assert_eq!(saved::load(&path).windows.len(), 1);
}

#[gpui::test]
fn a_quit_and_a_new_start_show_the_same_terminals_with_their_earlier_output(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("relaunch").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let (before, printed_before) = echo("before");
    type_line_into(windows[0], &before, cx_a);
    wait_for("the shell prints", cx_a, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&printed_before)
    });
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));

    let windows = start_on(&socket, &path, cx_b);
    assert_eq!(windows.len(), 1);
    wait_for("the replay shows the earlier output", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&printed_before)
    });
    assert_eq!(running_shells(&socket), 1);
    let (after, printed_after) = echo("after");
    type_line_into(windows[0], &after, cx_b);
    wait_for("the shell takes input", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&printed_after)
    });
}

#[gpui::test]
fn a_cleared_scrollback_stays_cleared_after_a_quit_and_a_new_start(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("clear-relaunch").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let before = print(windows[0], "before", cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-k"));
    quit(windows[0], cx_a);
    // The shell host handles the quit window's messages in order, and the new start's in a
    // thread of its own, so the clear is done once the shell host has forgotten the window.
    wait_until_no_window_is_connected(&socket);

    let windows = start_on(&socket, &path, cx_b);
    print(windows[0], "after", cx_b);
    let text = scrollback_and_screen(windows[0], TerminalId(1), cx_b);
    assert!(!text.contains(&before), "{text}");
}

/// How many character cells of terminal `id`'s screen show an image.
#[cfg(unix)]
fn cells_with_images(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
) -> usize {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).map_or(0, |view| {
                let pty = view.read(cx).pty();
                let (term, images) = pty.locked();
                term.renderable_content()
                    .display_iter
                    .filter(|indexed| images.shown(indexed.cell).is_some())
                    .count()
            })
        })
        .unwrap()
}

// The test prints the image with `cat`, which cmd lacks, and a Windows terminal goes through
// ConPTY, which nobody has checked with Kitty's protocol.
#[cfg(unix)]
#[gpui::test]
fn an_image_shows_again_after_a_quit_and_a_new_start(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let scratch = testing::folder("relaunch-image");
    let path = scratch.join("windows.json");
    let output = scratch.join("image.out");
    let png = testing::png(
        2,
        2,
        alacritty_terminal::vte::ansi::Rgb { r: 0, g: 0, b: 255 },
    );
    let command = format!(
        "\x1b_Ga=T,f=100,c=2,r=1;{}\x1b\\",
        crate::images::base64_of(&png)
    );
    std::fs::write(&output, command).unwrap();
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    type_line_into(windows[0], &format!("cat {}", output.display()), cx_a);
    wait_for("cat shows the image", cx_a, |cx| {
        cells_with_images(windows[0], TerminalId(1), cx) == 2
    });
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));

    let windows = start_on(&socket, &path, cx_b);
    wait_for("the replay shows the image", cx_b, |cx| {
        cells_with_images(windows[0], TerminalId(1), cx) == 2
    });
}

#[gpui::test]
fn a_shell_that_exits_while_ruta_is_closed_is_gone_and_its_neighbour_grows(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("relaunch-exited").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    type_line_into(windows[0], &both(SHORT_SLEEP, "exit"), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    testing::wait_for("the shell exits", || running_shells(&socket) == 1);

    let windows = start_on(&socket, &path, cx_b);
    let terminals = windows[0]
        .read_with(cx_b, |this, _| {
            this.arrangement().grid().terminals().collect::<Vec<_>>()
        })
        .unwrap();
    assert_eq!(terminals, vec![(TerminalId(1), rect(0, 0, 24, 12))]);
}

// The shell is a script named `pwsh` that runs `/bin/sh`, which a Windows runner has no
// program for.
#[cfg(unix)]
#[gpui::test]
fn a_launch_that_shows_a_running_shell_keeps_the_quoting_and_name_of_its_program(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    use std::os::unix::fs::PermissionsExt;

    use crate::shell_program::ShellKind;

    let scratch = testing::folder("relaunch-program");
    let path = scratch.join("windows.json");
    // The script leaves out the arguments of PowerShell's shell integration, which `/bin/sh`
    // doesn't take.
    let pwsh = scratch.join("pwsh");
    std::fs::write(&pwsh, "#!/bin/sh\nexec /bin/sh\n").unwrap();
    std::fs::set_permissions(&pwsh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (socket, _host) = shell_host();
    cx_a.update(|cx| shell_host_connection::connect_to_test_host_at(&socket, cx));
    let program = Shell {
        program: pwsh.to_string_lossy().into_owned(),
        args: vec![],
    };
    let windows = launch_running(&path, program, cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));

    // The next launch would start `/bin/sh` in a new terminal, as after a change of the
    // config file's `shell`.
    let windows = start_on(&socket, &path, cx_b);
    assert_eq!(running_shells(&socket), 1);
    let (kind, title) = windows[0]
        .read_with(cx_b, |this, cx| {
            let kind = this.terminal(TerminalId(1)).unwrap().read(cx).shell_kind();
            let title = this.status(TerminalId(1)).unwrap().title().to_string();
            (kind, title)
        })
        .unwrap();
    assert_eq!((kind, title.as_str()), (ShellKind::PowerShell, "pwsh"));
}

#[gpui::test]
fn a_launch_on_a_new_shell_host_restores_the_terminals_with_new_shells_in_their_folders(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let scratch = testing::folder("new-shell-host");
    let path = scratch.join("windows.json");
    let inner = scratch.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    type_line_into(windows[0], &cd(&inner), cx_a);
    wait_for("the shell changes its folder", cx_a, |cx| {
        folder(windows[0], TerminalId(2), cx).as_ref() == Some(&inner)
    });
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));

    // A logout or a reboot ends the shell host, and the launch after it starts a new one.
    let (new_socket, _new_host) = shell_host();
    let windows = start_on(&new_socket, &path, cx_b);
    assert_eq!(windows.len(), 1);
    let terminals = windows[0]
        .read_with(cx_b, |this, _| {
            this.arrangement().grid().terminals().count()
        })
        .unwrap();
    assert_eq!(terminals, 2);
    assert_eq!(folder(windows[0], TerminalId(2), cx_b), Some(inner));
    assert_eq!(running_shells(&new_socket), 2);
}

/// A shell host in a thread of the test that writes its terminal files in the folder of the
/// saved windows at `saved_path`, as every shell host of the user does, after the app's wait.
/// It returns the socket and what writes every terminal at the signal of a logout.
fn shell_host_next_to(saved_path: &Path) -> (PathBuf, impl Fn()) {
    shell_host_next_to_writing_after(saved_path, crate::shell_host::QUIET)
}

/// `shell_host_next_to` with a shell host that writes the file of a terminal once its output
/// has stopped for `quiet`.
fn shell_host_next_to_writing_after(
    saved_path: &Path,
    quiet: std::time::Duration,
) -> (PathBuf, impl Fn()) {
    let socket = crate::shell_host::tests::new_socket();
    let terminals = saved_path.parent().unwrap().join("terminals");
    let session_end =
        crate::shell_host::tests::serve_in_thread_writing_to(&socket, &terminals, quiet);
    (socket, move || session_end.write_every_terminal())
}

/// The names of the terminal files next to the saved windows at `saved_path`.
fn terminal_files(saved_path: &Path) -> Vec<String> {
    std::fs::read_dir(saved_path.parent().unwrap().join("terminals")).map_or_default(|entries| {
        entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    })
}

/// The start of the dim line between the saved text and the new shell.
const RESTORED: &str = "Restored from ";

/// Types a line into the focused terminal of `window` that prints a word, and returns the
/// word once the shell has printed it.
fn print(window: WindowHandle<RutaWindow>, word: &str, cx: &mut TestAppContext) -> String {
    let (line, printed) = echo(word);
    type_line_into(window, &line, cx);
    wait_for("the shell prints", cx, |cx| {
        screen(window, TerminalId(1), cx).contains(&printed)
    });
    printed
}

fn quit(window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) {
    let mut window_cx = VisualTestContext::from_window(window.into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
}

/// The characters and text colors of every cell of terminal `id`, from the top of its
/// scrollback to the bottom of its screen. On Windows a new shell's pseudoconsole clears the
/// screen when it starts, which moves the restored text into the scrollback (`docs/facts.md`,
/// "Windows"), so the restart tests read both.
fn cells_of(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
) -> Vec<(char, alacritty_terminal::vte::ansi::Color)> {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line};
    window
        .read_with(cx, |this, cx| {
            let view = this.terminal(id).unwrap().read(cx);
            let term = view.pty().term().lock();
            let grid = term.grid();
            (grid.topmost_line().0..=grid.bottommost_line().0)
                .flat_map(|line| {
                    (0..grid.columns()).map(move |column| {
                        let cell = &grid[Line(line)][Column(column)];
                        (cell.c, cell.fg)
                    })
                })
                .collect()
        })
        .unwrap()
}

/// The text of the scrollback and the screen of terminal `id`, as `cells_of` reads them.
fn scrollback_and_screen(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
) -> String {
    cells_of(window, id, cx)
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// The text colors of the character cells of the first `text` in the scrollback and on the
/// screen of terminal `id`.
fn colors_of(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    text: &str,
    cx: &mut TestAppContext,
) -> Vec<alacritty_terminal::vte::ansi::Color> {
    let cells = cells_of(window, id, cx);
    let wanted: Vec<char> = text.chars().collect();
    let start = cells
        .windows(wanted.len())
        .position(|run| run.iter().map(|(c, _)| *c).eq(wanted.iter().copied()))
        .unwrap();
    cells[start..start + wanted.len()]
        .iter()
        .map(|(_, fg)| *fg)
        .collect()
}

#[gpui::test]
fn a_launch_after_a_restart_shows_the_saved_text_and_a_dim_line_above_a_new_prompt(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("restart").join("windows.json");
    let (socket, log_out) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx_a);
    let saved = print(windows[0], "saved", cx_a);
    quit(windows[0], cx_a);
    log_out();
    assert_eq!(terminal_files(&path).len(), 1);

    // A reboot ended the shell host, and the launch after it starts a new one.
    let (new_socket, _) = shell_host_next_to(&path);
    let windows = start_on(&new_socket, &path, cx_b);
    let after = print(windows[0], "after", cx_b);
    let shown = scrollback_and_screen(windows[0], TerminalId(1), cx_b);
    let (saved_at, restored_at, after_at) = (
        shown.find(&saved).unwrap(),
        shown.find(RESTORED).unwrap(),
        shown.find(&after).unwrap(),
    );
    assert!(saved_at < restored_at && restored_at < after_at, "{shown}");
    let dim = alacritty_terminal::vte::ansi::Color::Named(
        alacritty_terminal::vte::ansi::NamedColor::BrightBlack,
    );
    assert!(
        colors_of(windows[0], TerminalId(1), RESTORED, cx_b)
            .iter()
            .all(|&color| color == dim)
    );
}

#[gpui::test]
fn a_launch_removes_only_the_terminal_files_that_no_saved_window_names(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("left-over-files").join("windows.json");
    let (socket, write_every_terminal) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx_a);
    print(windows[0], "saved", cx_a);
    quit(windows[0], cx_a);
    write_every_terminal();
    let named = terminal_files(&path);
    assert_eq!(named.len(), 1);
    let terminals = path.parent().unwrap().join("terminals");
    let left_over = ["0000000000000def-3", "0000000000000def-3.partial"];
    for name in left_over {
        std::fs::write(terminals.join(name), b"{\"saved\":1}\nold").unwrap();
    }

    // A development build launches on a shell host of its own, while the shells of the first
    // still run.
    let (other_socket, _) = shell_host_next_to(&path);
    start_on(&other_socket, &path, cx_b);
    testing::wait_for(
        "the launch removes the files that no saved window names",
        || left_over.iter().all(|name| !terminals.join(name).exists()),
    );
    let files = terminal_files(&path);
    assert!(named.iter().all(|name| files.contains(name)), "{files:?}");
}

#[gpui::test]
fn a_quit_after_a_restart_keeps_the_saved_text_in_the_shell_host(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
    cx_c: &mut TestAppContext,
) {
    let path = testing::folder("restart-quit").join("windows.json");
    let (socket, log_out) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx_a);
    let saved = print(windows[0], "saved", cx_a);
    quit(windows[0], cx_a);
    log_out();
    let (new_socket, _) = shell_host_next_to(&path);
    let windows = start_on(&new_socket, &path, cx_b);
    print(windows[0], "after", cx_b);
    quit(windows[0], cx_b);

    let windows = start_on(&new_socket, &path, cx_c);
    wait_for("the replay shows the saved text", cx_c, |cx| {
        let shown = scrollback_and_screen(windows[0], TerminalId(1), cx);
        shown.contains(&saved) && shown.contains(RESTORED)
    });
}

#[gpui::test]
fn a_launch_on_the_shell_host_that_numbered_the_saved_windows_shows_no_saved_text(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("relaunch-files").join("windows.json");
    let (socket, write_every_terminal) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx_a);
    let saved = print(windows[0], "saved", cx_a);
    write_every_terminal();
    quit(windows[0], cx_a);

    let windows = start_on(&socket, &path, cx_b);
    wait_for("the replay shows the earlier output", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&saved)
    });
    assert!(!screen(windows[0], TerminalId(1), cx_b).contains(RESTORED));
    assert_eq!(running_shells(&socket), 1);
}

#[gpui::test]
fn a_launch_after_end_all_terminals_and_quit_shows_empty_terminals(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("end-all-files").join("windows.json");
    let (socket, _) = shell_host_next_to_writing_after(&path, crate::shell_host::tests::TEST_QUIET);
    let windows = start_on(&socket, &path, cx_a);
    let saved = print(windows[0], "saved", cx_a);
    testing::wait_for_showing(
        "the shell host writes the terminal",
        || terminal_files(&path).len() == 1,
        || format!("{:?}", terminal_files(&path)),
    );
    cx_a.update(|cx| cx.dispatch_action(&crate::actions::EndAllAndQuit));
    cx_a.run_until_parked();
    testing::wait_for("the shell host removes the file", || {
        terminal_files(&path).is_empty()
    });

    let (new_socket, _) = shell_host_next_to(&path);
    let windows = start_on(&new_socket, &path, cx_b);
    print(windows[0], "after", cx_b);
    let shown = screen(windows[0], TerminalId(1), cx_b);
    assert!(
        !shown.contains(&saved) && !shown.contains(RESTORED),
        "{shown}"
    );
}

/// The id of the Claude Code session in the session file of the tests.
const SESSION: &str = "83dbcdc2-77e6-4905-acf2-3eb2563223cd";

/// Whether a terminal file next to the saved windows at `saved_path` records `SESSION`.
#[cfg(unix)]
fn a_terminal_file_records_the_session(saved_path: &Path) -> bool {
    let terminals = saved_path.parent().unwrap().join("terminals");
    terminal_files(saved_path).iter().any(|name| {
        std::fs::read(terminals.join(name))
            .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(SESSION))
    })
}

/// Runs a program named `claude` in the focused terminal of `window`, writes its session file
/// with `SESSION` into `sessions`, and waits until the shell host has written the session to
/// the terminal's file next to the saved windows at `saved_path`. `log_out` writes the files
/// at once. Returns the program's process.
#[cfg(unix)]
fn run_claude_with_a_session(
    window: WindowHandle<RutaWindow>,
    saved_path: &Path,
    log_out: &impl Fn(),
    cx: &mut TestAppContext,
) -> i32 {
    let scratch = saved_path.parent().unwrap();
    let sessions = scratch.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    cx.update(|cx| crate::window::set_claude_sessions_folder(sessions.clone(), cx));
    run_claude(window, scratch, cx);
    let pid = window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let view = this.terminal(id).unwrap().read(cx);
            view.pty().probe().foreground.unwrap().pid as i32
        })
        .unwrap();
    let file = serde_json::json!({ "pid": pid, "sessionId": SESSION, "kind": "interactive" });
    std::fs::write(sessions.join(format!("{pid}.json")), file.to_string()).unwrap();
    wait_for_terminal_file(saved_path, log_out, cx, true);
    pid
}

/// Runs the window's poll and writes the terminal files until a file records `SESSION`, or
/// until none does when `recorded` is false.
#[cfg(unix)]
fn wait_for_terminal_file(
    saved_path: &Path,
    log_out: &impl Fn(),
    cx: &mut TestAppContext,
    recorded: bool,
) {
    wait_for("the shell host writes the session", cx, |cx| {
        cx.executor()
            .advance_clock(crate::status_poll::STATUS_INTERVAL);
        cx.run_until_parked();
        log_out();
        a_terminal_file_records_the_session(saved_path) == recorded
    });
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn a_terminal_whose_claude_code_ended_records_no_session(cx: &mut TestAppContext) {
    let path = testing::folder("claude-ended").join("windows.json");
    let (socket, log_out) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx);
    let pid = run_claude_with_a_session(windows[0], &path, &log_out, cx);
    crate::process::terminate_group(pid);
    wait_for_terminal_file(&path, &log_out, cx, false);
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn a_launch_after_a_restart_types_claude_resume_into_the_new_shell_of_a_terminal_that_ran_it(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("restart-claude").join("windows.json");
    let (socket, log_out) = shell_host_next_to(&path);
    let windows = start_on(&socket, &path, cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    assert_eq!(focused_terminal(windows[0], cx_a), TerminalId(2));
    run_claude_with_a_session(windows[0], &path, &log_out, cx_a);
    quit(windows[0], cx_a);

    // A reboot ended the shell host, and the launch after it starts a new one.
    let (new_socket, _) = shell_host_next_to(&path);
    let windows = start_on(&new_socket, &path, cx_b);
    let resume = format!("claude --resume {SESSION}");
    wait_for("the new shell gets the line", cx_b, |cx| {
        let shown = screen(windows[0], TerminalId(2), cx);
        shown
            .find(RESTORED)
            .is_some_and(|restored| shown[restored..].contains(&resume))
    });
    // The launch typed into both new shells at once, if it typed into the first.
    assert!(!screen(windows[0], TerminalId(1), cx_b).contains("--resume"));
}

/// How long a test waits for PowerShell. It can take more than the tests' usual 5 seconds to
/// start on a busy CI runner, as in `src/pty/tests/shell_integration.rs`.
const POWERSHELL_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Starts the app as a launch after a reboot does, with one saved terminal whose terminal file
/// records `SESSION` and whose new shell is `shell`, and checks that the shell runs `claude
/// --resume` with the session and then runs a line that the test types. The `claude` that it
/// runs writes its arguments to a file.
fn assert_a_launch_after_a_restart_runs_claude_resume_in(shell: Shell, cx: &mut TestAppContext) {
    let scratch = testing::folder("restart-resume");
    let path = scratch.join("windows.json");
    let host = HostId(1);
    let session = SessionId::new(SESSION);
    crate::shell_host::tests::write_terminal_file(
        &scratch.join("terminals"),
        host,
        ShellId(1),
        b"",
        session,
    );
    let window = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: vec![hosted(rect(0, 0, 24, 12), 1)],
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState {
            shown: false,
            view: View::FileTree,
        },
    };
    let saved = saved::Saved {
        shell_host: Some(host),
        ..saved_windows(vec![window], 0)
    };
    saved::save(&path, &saved).unwrap();
    let bin = scratch.join("bin");
    let arguments = testing::install_claude_that_records_its_arguments(&bin);
    let mut config = Config::defaults(Platform::current());
    config.env = [("PATH".to_string(), testing::path_with_first(&bin))].into();
    cx.update(|cx| settings::apply(Ok(config), cx));

    // No shell host knows the saved shell, as after a reboot.
    cx.update(shell_host_connection::connect_to_test_host);
    let window = launch_running(&path, shell, cx)[0];
    let id = focused_terminal(window, cx);
    let resume = format!("--resume {SESSION}");
    wait_for_powershell("the new shell runs claude --resume", window, id, cx, |_| {
        std::fs::read_to_string(&arguments).is_ok_and(|read| read.contains(&resume))
    });
    // PowerShell reads keys at the prompt after a program, which prints the D mark.
    wait_for_powershell("the prompt after claude", window, id, cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                let view = this.terminal(id).unwrap().read(cx);
                view.pty().command_report().last_ended().is_some()
            })
            .unwrap()
    });
    type_line_into(window, "'after-' + 6*7", cx);
    wait_for_powershell("the typed line runs", window, id, cx, |cx| {
        screen(window, id, cx).contains("after-42")
    });
}

/// Runs the app until `condition` holds, for up to `POWERSHELL_WAIT`. A failure prints the
/// screen of terminal `id`.
fn wait_for_powershell(
    what: &str,
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
    mut condition: impl FnMut(&mut TestAppContext) -> bool,
) {
    let shown = std::cell::RefCell::new(String::new());
    testing::wait_up_to(
        POWERSHELL_WAIT,
        what,
        || {
            cx.run_until_parked();
            *shown.borrow_mut() = screen(window, id, cx);
            condition(cx)
        },
        || format!("the screen shows {:?}", shown.borrow()),
    );
}

// pwsh shows its first prompt before it reads keys, and a line typed then doesn't run
// (`docs/facts.md`, PowerShell). GitHub's macOS runners have pwsh.
#[cfg(unix)]
#[gpui::test]
fn a_launch_after_a_restart_runs_claude_resume_in_a_new_pwsh(cx: &mut TestAppContext) {
    let Some(pwsh) = testing::shell_in_scratch_home("pwsh", &["-NoLogo"], &[]) else {
        return;
    };
    assert_a_launch_after_a_restart_runs_claude_resume_in(pwsh, cx);
}

#[cfg(unix)]
#[gpui::test]
fn a_launch_after_a_restart_runs_claude_resume_in_a_new_pwsh_without_psreadline(
    cx: &mut TestAppContext,
) {
    let profile = (
        ".config/powershell/Microsoft.PowerShell_profile.ps1",
        "Remove-Module PSReadLine\n",
    );
    let Some(pwsh) = testing::shell_in_scratch_home("pwsh", &["-NoLogo"], &[profile]) else {
        return;
    };
    assert_a_launch_after_a_restart_runs_claude_resume_in(pwsh, cx);
}

/// Makes the FIFO `bell` in `folder` and types a command into the focused terminal that
/// reads a line from it, then rings the bell and makes the file `rung`.
#[cfg(unix)]
fn ring_on_signal(folder: &Path, window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) {
    let made = std::process::Command::new("mkfifo")
        .arg(folder.join("bell"))
        .status()
        .unwrap();
    assert!(made.success());
    type_line_into(
        window,
        &format!(
            "cd {}; read line < bell; printf 'rang-%s\\a' $((6*7)); touch rung",
            folder.display()
        ),
        cx,
    );
}

/// Writes the line that `ring_on_signal` waits for, and waits until the shell has rung.
#[cfg(unix)]
fn ring(folder: &Path) {
    // Opening the FIFO waits until the shell opens it too.
    std::fs::write(folder.join("bell"), "go\n").unwrap();
    testing::wait_for("the shell rings the bell", || folder.join("rung").exists());
}

// Windows has no FIFO for the test to hold the bell back with.
#[cfg(unix)]
#[gpui::test]
fn a_bell_rung_while_no_window_is_connected_sets_the_attention_mark_at_the_launch(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let scratch = testing::folder("bell-while-closed");
    let path = scratch.join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    ring_on_signal(&scratch, windows[0], cx_a);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    wait_until_no_window_is_connected(&socket);
    ring(&scratch);
    // The shell host reads the bell before the shell runs `touch`, and a moment more lets
    // its thread keep it.
    std::thread::sleep(std::time::Duration::from_millis(100));

    let windows = start_on(&socket, &path, cx_b);
    wait_for("the replay shows the output", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains("rang-42")
    });
    assert_eq!(mark(windows[0], TerminalId(1), cx_b), Mark::Attention);
}

// Windows has no FIFO for the test to hold the bell back with.
#[cfg(unix)]
#[gpui::test]
fn a_bell_rung_before_the_quit_sets_no_mark_at_the_launch(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let scratch = testing::folder("bell-before-quit");
    let path = scratch.join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    ring_on_signal(&scratch, windows[0], cx_a);
    ring(&scratch);
    wait_for("the first window gets the bell", cx_a, |cx| {
        mark(windows[0], TerminalId(1), cx) == Mark::Attention
    });
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));

    let windows = start_on(&socket, &path, cx_b);
    wait_for("the replay shows the output", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains("rang-42")
    });
    assert_eq!(mark(windows[0], TerminalId(1), cx_b), Mark::Idle);
}

#[gpui::test]
fn closing_one_of_two_windows_ends_its_shells(cx: &mut TestAppContext) {
    let scratch = testing::folder("close-one");
    let path = scratch.join("windows.json");
    saved::save(&path, &saved_windows(two_windows(&scratch), 0)).unwrap();
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx);
    assert_eq!(running_shells(&socket), 4);

    let mut window_cx = VisualTestContext::from_window(windows[1].into(), cx);
    assert!(window_cx.simulate_close());
    window_cx.update(|window, _| window.remove_window());
    window_cx.run_until_parked();
    testing::wait_for("the window's shell ends", || running_shells(&socket) == 3);
}

#[gpui::test]
fn closing_the_last_window_keeps_its_terminals_without_asking(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("close-last").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let (kept, printed) = echo("kept");
    type_line_into(windows[0], &both(&kept, SLEEP), cx_a);
    wait_for("sleep runs", cx_a, |cx| has_running_command(windows[0], cx));
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    assert!(window_cx.simulate_close());
    window_cx.update(|window, _| window.remove_window());
    cx_a.run_until_parked();
    assert_eq!(running_shells(&socket), 1);

    // On macOS Ruta stays open and the next window brings the terminals back. On Linux Ruta
    // quits, and the next launch brings them back.
    let (windows, cx) = if cfg!(target_os = "macos") {
        cx_a.update(|cx| cx.dispatch_action(&crate::actions::NewWindow));
        cx_a.run_until_parked();
        (ruta_windows(cx_a), cx_a)
    } else {
        (start_on(&socket, &path, cx_b), cx_b)
    };
    assert_eq!(windows.len(), 1);
    wait_for("the replay shows the output", cx, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&printed)
    });
    assert!(has_running_command(windows[0], cx));
}

// The first round of the status poll used to come `STATUS_INTERVAL` after the window opened,
// so the window came back with the shell's name and the idle mark (audit finding 0602). The
// test's clock doesn't move, so no round of the poll's timer runs.
#[cfg(unix)]
#[gpui::test]
fn the_last_window_comes_back_with_the_title_and_mark_of_its_running_command(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("close-last-running").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    type_line_into(windows[0], SLEEP, cx_a);
    wait_for("sleep runs", cx_a, |cx| has_running_command(windows[0], cx));
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    assert!(window_cx.simulate_close());
    window_cx.update(|window, _| window.remove_window());
    cx_a.run_until_parked();

    let (windows, cx) = if cfg!(target_os = "macos") {
        cx_a.update(|cx| cx.dispatch_action(&crate::actions::NewWindow));
        (ruta_windows(cx_a), cx_a)
    } else {
        (start_on(&socket, &path, cx_b), cx_b)
    };
    assert_eq!(windows.len(), 1);
    let title = windows[0]
        .read_with(cx, |this, _| {
            this.status(TerminalId(1)).unwrap().title().to_string()
        })
        .unwrap();
    assert_eq!(title, "sleep");
    assert_eq!(mark(windows[0], TerminalId(1), cx), Mark::Running);
}

#[gpui::test]
fn end_all_terminals_and_quit_asks_ends_every_shell_and_the_shell_host_exits(
    cx: &mut TestAppContext,
) {
    let path = testing::folder("end-all").join("windows.json");
    let (socket, host) = shell_host();
    let windows = start_on(&socket, &path, cx);
    type_line_into(windows[0], SLEEP, cx);
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    window_cx.simulate_input("end all terminals");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    window_cx.run_until_parked();
    let (message, detail) = window_cx.pending_prompt().unwrap();
    assert_eq!(message, "A command is running.");
    assert_eq!(detail, "Quitting ends it.");
    window_cx.simulate_prompt_answer("Quit");
    window_cx.run_until_parked();
    testing::wait_for("the shell host exits", || host.is_finished());
    let saved = saved::load(&path);
    assert_eq!(saved.windows.len(), 1);
    assert_eq!(saved.shells(), Vec::<ShellId>::new());
}

#[gpui::test]
fn end_all_terminals_and_quit_with_every_window_closed_asks_about_the_closed_windows_commands(
    cx: &mut TestAppContext,
) {
    let path = testing::folder("end-all-closed").join("windows.json");
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx);
    type_line_into(windows[0], SLEEP, cx);
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    assert!(window_cx.simulate_close());
    window_cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(ruta_windows(cx).len(), 0);

    cx.update(|cx| cx.dispatch_action(&crate::actions::EndAllAndQuit));
    cx.run_until_parked();
    let windows = ruta_windows(cx);
    assert_eq!(windows.len(), 1);
    let window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    let (message, detail) = window_cx.pending_prompt().unwrap();
    assert_eq!(message, "A command is running.");
    assert_eq!(detail, "Quitting ends it.");
    assert_eq!(running_shells(&socket), 1);
}

#[gpui::test]
fn a_second_launch_opens_a_window_in_the_running_app(cx: &mut TestAppContext) {
    let path = testing::folder("hand-over").join("windows.json");
    let (socket, _host) = shell_host();
    start_on(&socket, &path, cx);
    let second = crate::shell_host::Connection::connect(&socket).unwrap();
    assert!(second.hand_over().unwrap());
    wait_for("a second window opens", cx, |cx| {
        ruta_windows(cx).len() == 2
    });
}

/// Records that an install replaced the program file with `program`, as the watch would, and
/// runs "Restart Ruta" from the palette.
fn restart_ruta(program: &Path, window_cx: &mut VisualTestContext) {
    let program = program.to_path_buf();
    window_cx.update(|_, cx| updates::set_program_changed(program, cx));
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    window_cx.simulate_input("restart ruta");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    window_cx.run_until_parked();
}

/// The app bundle around the program file `program`, which a restart starts.
fn bundle(program: &Path) -> PathBuf {
    program.ancestors().nth(3).unwrap().to_path_buf()
}

#[gpui::test]
fn restart_ruta_while_idle_saves_and_starts_the_app_bundle_without_asking(cx: &mut TestAppContext) {
    let path = testing::folder("restart-idle").join("windows.json");
    let program = crate::shell_host::tests::program_of_this_version();
    let windows = start(&path, cx);
    let mut restarted = cx.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    restart_ruta(&program, &mut window_cx);
    assert!(!window_cx.has_pending_prompt());
    assert_eq!(saved::load(&path).windows.len(), 1);
    assert_eq!(
        restarted.try_recv().unwrap(),
        Some((Some(bundle(&program)), Vec::new()))
    );
}

#[gpui::test]
fn a_click_on_the_update_button_restarts_ruta_once_the_program_file_changed(
    cx: &mut TestAppContext,
) {
    let path = testing::folder("restart-button").join("windows.json");
    let program = crate::shell_host::tests::program_of_this_version();
    let windows = start(&path, cx);
    let mut restarted = cx.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.update(|_, cx| updates::set_program_changed(program, cx));
    window_cx.run_until_parked();
    let button = window_cx.debug_bounds("update-button").unwrap().center();
    window_cx.simulate_click(button, gpui::Modifiers::default());
    window_cx.run_until_parked();
    assert!(restarted.try_recv().unwrap().is_some());
}

#[gpui::test]
fn a_restart_into_the_same_protocol_version_keeps_the_terminals_without_asking(
    cx_a: &mut TestAppContext,
    cx_b: &mut TestAppContext,
) {
    let path = testing::folder("restart-same").join("windows.json");
    let program = crate::shell_host::tests::program_of_this_version();
    let (socket, _host) = shell_host();
    let windows = start_on(&socket, &path, cx_a);
    let (kept, printed) = echo("kept");
    type_line_into(windows[0], &both(&kept, SLEEP), cx_a);
    wait_for("sleep runs", cx_a, |cx| has_running_command(windows[0], cx));
    let mut restarted = cx_a.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx_a);
    restart_ruta(&program, &mut window_cx);
    assert!(!window_cx.has_pending_prompt());
    assert!(restarted.try_recv().unwrap().is_some());
    assert_eq!(running_shells(&socket), 1);

    let windows = start_on(&socket, &path, cx_b);
    wait_for("the replay shows the output", cx_b, |cx| {
        screen(windows[0], TerminalId(1), cx).contains(&printed)
    });
    assert!(has_running_command(windows[0], cx_b));
}

#[gpui::test]
fn a_restart_into_another_protocol_version_asks_first_and_ends_the_terminals(
    cx: &mut TestAppContext,
) {
    let path = testing::folder("restart-other").join("windows.json");
    let program = crate::shell_host::tests::program_of_another_version();
    let (socket, host) = shell_host();
    let windows = start_on(&socket, &path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let mut restarted = cx.expect_restart();

    restart_ruta(&program, &mut window_cx);
    let (message, detail) = window_cx.pending_prompt().unwrap();
    assert_eq!(message, "Restarting ends 2 terminals.");
    assert_eq!(detail, "");
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    assert_eq!(restarted.try_recv().unwrap(), None);
    assert_eq!(running_shells(&socket), 2);

    restart_ruta(&program, &mut window_cx);
    window_cx.simulate_prompt_answer("Restart");
    window_cx.run_until_parked();
    assert!(restarted.try_recv().unwrap().is_some());
    testing::wait_for("the shell host exits", || host.is_finished());
    let saved = saved::load(&path);
    assert_eq!(saved.windows.len(), 1);
    assert_eq!(saved.shells(), Vec::<ShellId>::new());
}

#[gpui::test]
fn a_launch_that_finds_a_shell_host_of_another_version_restarts_once_it_has_ended_it(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("other-version");
    let path = scratch.join("windows.json");
    let saved = saved_windows(two_windows(&scratch), 0);
    saved::save(&path, &saved).unwrap();
    let socket = crate::shell_host::tests::new_socket();
    let host = crate::shell_host::tests::serve_another_version_in_thread(&socket, 3);
    let mut restarted = cx.expect_restart();
    let windows = start_on(&socket, &path, cx);
    let window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    let (message, _) = window_cx.pending_prompt().unwrap();
    assert_eq!(message, "Restarting ends 3 terminals.");
    window_cx.simulate_prompt_answer("Restart");
    window_cx.run_until_parked();
    testing::wait_for("the shell host exits", || host.is_finished());
    // The launch after the restart opens the saved windows, whose terminals couldn't start
    // here, with new shells.
    assert_eq!(saved::load(&path), saved.without_shells());
    let program = std::env::current_exe().unwrap();
    assert_eq!(
        restarted.try_recv().unwrap(),
        Some((
            Some(update::restart_path(&program).to_path_buf()),
            Vec::new()
        ))
    );
}

#[gpui::test]
fn a_launch_that_finds_a_shell_host_of_another_version_removes_no_terminal_file(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("other-version-files");
    let path = scratch.join("windows.json");
    let terminals = scratch.join("terminals");
    // The saved windows name the first file, so the launch reads it, and not the second.
    for shell in [4, 5] {
        crate::shell_host::tests::write_terminal_file(
            &terminals,
            HostId(7),
            ShellId(shell),
            b"saved",
            None,
        );
    }
    let mut windows = two_windows(&scratch);
    windows[0].terminals[0].shell = Some(ShellId(4));
    let saved = saved::Saved {
        shell_host: Some(HostId(7)),
        ..saved_windows(windows, 0)
    };
    saved::save(&path, &saved).unwrap();
    let socket = crate::shell_host::tests::new_socket();
    crate::shell_host::tests::serve_another_version_in_thread(&socket, 3);
    let windows = start_on(&socket, &path, cx);
    assert_eq!(windows.len(), 2);
    cx.run_until_parked();
    assert_eq!(terminal_files(&path).len(), 2);
}

#[gpui::test]
fn a_launch_that_finds_a_shell_host_of_another_version_leaves_it_running_on_cancel(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("other-version-cancel");
    let path = scratch.join("windows.json");
    let mut windows = two_windows(&scratch);
    windows[0].terminals[0].shell = Some(ShellId(4));
    let saved = saved::Saved {
        shell_host: Some(crate::shell_host::HostId(7)),
        ..saved_windows(windows, 0)
    };
    saved::save(&path, &saved).unwrap();
    let socket = crate::shell_host::tests::new_socket();
    let host = crate::shell_host::tests::serve_another_version_in_thread(&socket, 3);
    let mut restarted = cx.expect_restart();
    let windows = start_on(&socket, &path, cx);
    // The saves while the question waits leave the file to the Ruta of the other version.
    pass_the_pause(cx);
    let window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    pass_the_pause(cx);
    assert!(!host.is_finished());
    assert_eq!(restarted.try_recv().unwrap(), None);
    assert_eq!(saved::load(&path), saved);
}

#[gpui::test]
fn closing_one_of_two_windows_with_a_running_command_asks_first(cx: &mut TestAppContext) {
    let path = testing::folder("close-running").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-n"));
    type_line_into(windows[0], SLEEP, cx);
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    assert!(!window_cx.simulate_close());
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    assert_eq!(ruta_windows(cx).len(), 2);

    assert!(!window_cx.simulate_close());
    window_cx.simulate_prompt_answer("Close");
    window_cx.run_until_parked();
    assert_eq!(ruta_windows(cx).len(), 1);
}

#[gpui::test]
fn closing_an_idle_window_does_not_ask(cx: &mut TestAppContext) {
    let path = testing::folder("close-idle").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    assert!(window_cx.simulate_close());
}

/// Runs the app past the pause after a change, so the save that the change started runs.
fn pass_the_pause(cx: &mut TestAppContext) {
    cx.executor().advance_clock(SAVE_PAUSE);
    cx.run_until_parked();
}

/// A first launch whose saves after the launch have run, with a context for its window.
fn launched(name: &str, cx: &mut TestAppContext) -> (PathBuf, VisualTestContext) {
    let path = testing::folder(name).join("windows.json");
    let windows = start(&path, cx);
    pass_the_pause(cx);
    let window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    (path, window_cx)
}

fn saved_terminal_count(path: &Path) -> usize {
    saved::load(path)
        .windows
        .iter()
        .map(|window| window.terminals.len())
        .sum()
}

#[gpui::test]
fn a_change_to_the_arrangement_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, mut window_cx) = launched("save-arrangement", cx);
    assert_eq!(saved_terminal_count(&path), 1);

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    window_cx.run_until_parked();
    assert_eq!(saved_terminal_count(&path), 1);
    pass_the_pause(cx);
    assert_eq!(saved_terminal_count(&path), 2);
}

#[gpui::test]
fn a_folder_change_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, _) = launched("save-cd", cx);
    let inner = testing::folder("save-cd-inner");
    let windows = ruta_windows(cx);
    type_line_into(windows[0], &cd(&inner), cx);
    let saved_folder = |path: &Path| saved::load(path).windows[0].terminals[0].folder.clone();
    testing::wait_for("the new folder is saved", || {
        pass_the_pause(cx);
        saved_folder(&path) == inner
    });
}

#[gpui::test]
fn a_change_to_the_sidebar_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, mut window_cx) = launched("save-sidebar", cx);
    let shown = |path: &Path| saved::load(path).windows[0].sidebar.shown;
    let before = shown(&path);

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    pass_the_pause(cx);
    assert_eq!(shown(&path), !before);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    pass_the_pause(cx);
    assert_eq!(shown(&path), before);
}

#[gpui::test]
fn a_change_to_the_font_size_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    cx.update(|cx| settings::set_font_size_change(0, cx));
    let (path, mut window_cx) = launched("save-font-size", cx);

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-="));
    pass_the_pause(cx);
    assert_eq!(saved::load(&path).font_size_change, 1);
}

#[gpui::test]
fn a_drag_of_the_sidebars_edge_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, mut window_cx) = launched("save-sidebar-width", cx);
    crate::window::drag_sidebar_edge(80., &mut window_cx);
    let dragged = window_cx.update(|_, cx| settings::sidebar_width(cx));
    assert!(dragged.is_some());
    assert_eq!(saved::load(&path).sidebar_width, None);
    pass_the_pause(cx);
    assert_eq!(saved::load(&path).sidebar_width, dragged);
}

#[gpui::test]
fn a_new_window_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, mut window_cx) = launched("save-new-window", cx);

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-n"));
    pass_the_pause(cx);
    assert_eq!(saved::load(&path).windows.len(), 2);
}

#[gpui::test]
fn a_resized_window_is_saved_once_the_pause_ends(cx: &mut TestAppContext) {
    let (path, window_cx) = launched("save-bounds", cx);

    window_cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(700.)));
    pass_the_pause(cx);
    let bounds = saved::load(&path).windows[0].bounds.unwrap();
    assert_eq!((bounds.width, bounds.height), (900., 700.));
}

#[gpui::test]
fn an_edge_drag_saves_once_after_it_ends(cx: &mut TestAppContext) {
    let (path, mut window_cx) = launched("save-drag", cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    pass_the_pause(cx);
    let widths = |path: &Path| -> Vec<u16> {
        saved::load(path).windows[0]
            .terminals
            .iter()
            .map(|terminal| terminal.rect.width)
            .collect()
    };
    assert_eq!(widths(&path), [12, 12]);

    // With the sidebar hidden the grid spans the window but for a gap on each side.
    let viewport = window_cx.update(|window, _| window.viewport_size());
    let grid_width = f32::from(viewport.width) - 2. * crate::look::GAP;
    let at_column = |column: f32| {
        let x = crate::look::GAP + column * grid_width / f32::from(crate::config::COLUMNS);
        gpui::point(gpui::px(x), viewport.height / 2.)
    };
    let none = gpui::Modifiers::default();
    window_cx.simulate_mouse_move(at_column(12.), None, none);
    window_cx.simulate_mouse_down(at_column(12.), gpui::MouseButton::Left, none);
    window_cx.simulate_mouse_move(at_column(16.), gpui::MouseButton::Left, none);
    pass_the_pause(cx);
    assert_eq!(widths(&path), [12, 12]);

    window_cx.simulate_mouse_up(at_column(16.), gpui::MouseButton::Left, none);
    pass_the_pause(cx);
    assert_eq!(widths(&path), [16, 8]);
}

/// Reads Claude Code's settings from a file without the key in `scratch`, and runs a program
/// named `claude` in the focused terminal of `window`.
#[cfg(unix)]
fn run_claude(window: WindowHandle<RutaWindow>, scratch: &Path, cx: &mut TestAppContext) {
    let settings = scratch.join("settings.json");
    std::fs::write(&settings, "{}").unwrap();
    cx.update(|cx| crate::claude_notifications::start_at(settings.clone(), cx));
    let mut window_cx = VisualTestContext::from_window(window.into(), cx);
    claude_notifications::testing::run_claude(window, &settings, &mut window_cx);
}

#[cfg(unix)]
fn claude_notifications_button_is_drawn(
    window: WindowHandle<RutaWindow>,
    cx: &mut TestAppContext,
) -> bool {
    claude_notifications::testing::button_is_drawn(&mut VisualTestContext::from_window(
        window.into(),
        cx,
    ))
}

/// Answers "Not now" on the Notifications button of `window`, which shows it because `claude` runs.
#[cfg(unix)]
fn answer_not_now_on_the_button(window: WindowHandle<RutaWindow>, cx: &mut TestAppContext) {
    assert!(claude_notifications_button_is_drawn(window, cx));
    let mut window_cx = VisualTestContext::from_window(window.into(), cx);
    let button = window_cx
        .debug_bounds("notifications-button")
        .unwrap()
        .center();
    window_cx.simulate_click(button, gpui::Modifiers::default());
    window_cx.simulate_prompt_answer("Not now");
    window_cx.run_until_parked();
    assert!(!claude_notifications_button_is_drawn(window, cx));
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn quitting_saves_the_answer_not_now_to_the_button_of_claude_codes_notifications(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("claude-notifications-not-now-saved");
    let path = scratch.join("windows.json");
    let windows = start(&path, cx);
    run_claude(windows[0], &scratch, cx);
    answer_not_now_on_the_button(windows[0], cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.run_until_parked();
    assert!(saved::load(&path).claude_notifications_declined);
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn the_answer_not_now_to_claude_codes_notifications_is_saved_once_the_pause_ends(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("claude-notifications-not-now-pause");
    let path = scratch.join("windows.json");
    let windows = start(&path, cx);
    run_claude(windows[0], &scratch, cx);
    pass_the_pause(cx);
    assert!(!saved::load(&path).claude_notifications_declined);

    answer_not_now_on_the_button(windows[0], cx);
    assert!(!saved::load(&path).claude_notifications_declined);
    pass_the_pause(cx);
    assert!(saved::load(&path).claude_notifications_declined);
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn a_launch_from_a_state_file_with_the_answer_not_now_shows_no_button(cx: &mut TestAppContext) {
    let scratch = testing::folder("claude-notifications-not-now-launch");
    let path = scratch.join("windows.json");
    let saved = saved::Saved {
        claude_notifications_declined: true,
        sidebar_width: None,
        panel_width: None,
        ..saved_windows(two_windows(&scratch), 0)
    };
    saved::save(&path, &saved).unwrap();
    let windows = start(&path, cx);
    // The focused terminal of the first window has no rename, so its title names `claude`.
    run_claude(windows[0], &scratch, cx);
    assert!(!claude_notifications_button_is_drawn(windows[0], cx));
}

// The test runs `claude` from `testing::install_sleep`, which says why Windows lacks it.
#[cfg(unix)]
#[gpui::test]
fn a_launch_from_a_state_file_with_the_answer_not_now_to_claude_codes_bell_shows_no_button(
    cx: &mut TestAppContext,
) {
    let scratch = testing::folder("claude-bell-not-now-older-ruta");
    let path = scratch.join("windows.json");
    let saved = saved::Saved {
        sidebar_width: None,
        panel_width: None,
        ..saved_windows(two_windows(&scratch), 0)
    };
    saved::save(&path, &saved).unwrap();
    // Ruta 0.5.0 wrote the answer to the offer of Claude Code's bell under this key.
    let mut older: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    older["claude_bell_declined"] = true.into();
    std::fs::write(&path, older.to_string()).unwrap();
    let windows = start(&path, cx);
    run_claude(windows[0], &scratch, cx);
    assert!(!claude_notifications_button_is_drawn(windows[0], cx));
}
