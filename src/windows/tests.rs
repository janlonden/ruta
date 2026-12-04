//! These tests start the app's windows from a saved file in a scratch folder. Each terminal
//! runs a real `/bin/sh`.

use std::path::{Path, PathBuf};

use gpui::{AnyWindowHandle, TestAppContext, VisualTestContext, WindowHandle};

use super::*;
use crate::actions::bind_default_keys;
use crate::grid::tests::rect;
use crate::grid::{GridSize, TerminalId};
use crate::saved::tests::terminal;
use crate::saved::{self, SavedWindow};
use crate::settings;
use crate::sidebar::{SidebarState, View};
use crate::status::Mark;
use crate::testing::{self, sh};
use crate::updates;
use crate::window::RutaWindow;

fn start(saved_path: &Path, cx: &mut TestAppContext) -> Vec<WindowHandle<RutaWindow>> {
    cx.executor().allow_parking();
    cx.update(bind_default_keys);
    cx.update(crate::window::connect_to_test_shell_host);
    cx.update(|cx| start_with(Some(saved_path.to_path_buf()), sh(), cx));
    cx.run_until_parked();
    ruta_windows(cx)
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
    }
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
        without_bounds(saved::load(&path).windows),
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
        crate::window::connect_to_test_shell_host(cx);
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
    let windows = start(&path, cx);
    assert_eq!(windows.len(), 1);
    let count = windows[0]
        .read_with(cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap();
    assert_eq!(count, 1);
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
fn quitting_with_a_running_command_asks_first(cx: &mut TestAppContext) {
    let path = testing::folder("quit-running").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_input("sleep 30");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    assert!(window_cx.has_pending_prompt());
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    assert!(!path.exists());

    window_cx.simulate_keystrokes(&crate::test_keys("cmd-q"));
    window_cx.simulate_prompt_answer("Quit");
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).windows.len(), 1);
}

/// The program file in the restart tests, in the app bundle that a restart starts.
const PROGRAM: &str = "/Applications/Ruta.app/Contents/MacOS/ruta";

/// Records that an install replaced the program file, as the watch would, and runs "Restart
/// Ruta" from the palette.
fn restart_ruta(window_cx: &mut VisualTestContext) {
    window_cx.update(|_, cx| updates::set_program_changed(PathBuf::from(PROGRAM), cx));
    window_cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    window_cx.simulate_input("restart ruta");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    window_cx.run_until_parked();
}

#[gpui::test]
fn restart_ruta_while_idle_saves_and_starts_the_app_bundle_without_asking(cx: &mut TestAppContext) {
    let path = testing::folder("restart-idle").join("windows.json");
    let windows = start(&path, cx);
    let mut restarted = cx.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    restart_ruta(&mut window_cx);
    assert!(!window_cx.has_pending_prompt());
    assert_eq!(saved::load(&path).windows.len(), 1);
    assert_eq!(
        restarted.try_recv().unwrap(),
        Some((Some(PathBuf::from("/Applications/Ruta.app")), Vec::new()))
    );
}

#[gpui::test]
fn a_click_on_the_update_pill_restarts_ruta_once_the_program_file_changed(cx: &mut TestAppContext) {
    let path = testing::folder("restart-pill").join("windows.json");
    let windows = start(&path, cx);
    let mut restarted = cx.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.update(|_, cx| updates::set_program_changed(PathBuf::from(PROGRAM), cx));
    window_cx.run_until_parked();
    let pill = window_cx.debug_bounds("update-pill").unwrap().center();
    window_cx.simulate_click(pill, gpui::Modifiers::default());
    window_cx.run_until_parked();
    assert!(restarted.try_recv().unwrap().is_some());
}

#[gpui::test]
fn restart_ruta_with_a_running_command_asks_first(cx: &mut TestAppContext) {
    let path = testing::folder("restart-running").join("windows.json");
    let windows = start(&path, cx);
    let mut restarted = cx.expect_restart();
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_input("sleep 30");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    restart_ruta(&mut window_cx);
    assert!(window_cx.has_pending_prompt());
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    assert!(!path.exists());
    assert_eq!(restarted.try_recv().unwrap(), None);

    restart_ruta(&mut window_cx);
    window_cx.simulate_prompt_answer("Restart");
    window_cx.run_until_parked();
    assert_eq!(saved::load(&path).windows.len(), 1);
    assert!(restarted.try_recv().unwrap().is_some());
}

#[gpui::test]
fn closing_a_window_with_a_running_command_asks_first(cx: &mut TestAppContext) {
    let path = testing::folder("close-running").join("windows.json");
    let windows = start(&path, cx);
    let mut window_cx = VisualTestContext::from_window(windows[0].into(), cx);
    window_cx.simulate_input("sleep 30");
    window_cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("sleep runs", cx, |cx| has_running_command(windows[0], cx));

    assert!(!window_cx.simulate_close());
    window_cx.simulate_prompt_answer("Cancel");
    window_cx.run_until_parked();
    assert_eq!(ruta_windows(cx).len(), 1);

    assert!(!window_cx.simulate_close());
    window_cx.simulate_prompt_answer("Close");
    window_cx.run_until_parked();
    assert_eq!(ruta_windows(cx).len(), 0);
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
