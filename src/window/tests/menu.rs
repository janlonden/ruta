//! The context menu in a window, and the macOS menu bar.

use gpui::{Modifiers, MouseButton, TestAppContext};

use super::*;
use crate::menu::Handoff;
use crate::window::sidebar::Handoffs;

pub(super) fn right_click(position: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::default());
}

pub(super) fn menu_labels(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<Vec<String>> {
    window
        .read_with(cx, |this, cx| {
            this.menu().map(|view| {
                view.read(cx)
                    .menu()
                    .items()
                    .iter()
                    .map(|item| item.label.to_string())
                    .collect()
            })
        })
        .unwrap()
}

/// A window with two terminals, the second one focused, and the id of the first.
fn two_terminals(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let repo = testing::repo(name, &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    assert_ne!(focused(&window, &mut cx), first);
    (window, cx, first)
}

#[gpui::test]
fn a_right_click_on_a_title_focuses_the_terminal_and_opens_its_menu(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-open", cx);
    let at = title_bounds(first, &mut cx).center();
    right_click(at, &mut cx);
    assert_eq!(focused(&window, &mut cx), first);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap(),
        [
            "New terminal",
            "Split side by side",
            "Split one above the other",
            "Minimize",
            "Zoom",
            "Close",
            "Rename",
            "Distribute evenly"
        ]
    );
}

#[gpui::test]
fn the_arrows_and_enter_run_an_item_of_the_menu(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-keys", cx);
    right_click(title_bounds(first, &mut cx).center(), &mut cx);
    // Minimize is the fourth item.
    cx.simulate_keystrokes("down down down enter");
    assert!(menu_labels(&window, &mut cx).is_none());
    assert_eq!(minimized(&window, &mut cx).len(), 1);
    assert_eq!(rects(&window, &mut cx).len(), 1);

    // Up from the first item wraps to the last, Distribute evenly, which changes nothing.
    let rest = focused(&window, &mut cx);
    right_click(title_bounds(rest, &mut cx).center(), &mut cx);
    cx.simulate_keystrokes("up enter");
    assert!(menu_labels(&window, &mut cx).is_none());
    assert_eq!(rects(&window, &mut cx).len(), 1);
}

#[gpui::test]
fn escape_closes_the_menu_and_the_keyboard_returns_to_the_terminal(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-escape", cx);
    right_click(title_bounds(first, &mut cx).center(), &mut cx);
    cx.simulate_keystrokes("escape");
    assert!(menu_labels(&window, &mut cx).is_none());
    assert_eq!(rects(&window, &mut cx).len(), 2);
    cx.simulate_input("echo back");
    wait_for("the focused terminal gets the keys", &mut cx, |cx| {
        screen_text(&window, first, cx).contains("echo back")
    });
}

#[gpui::test]
fn a_click_outside_closes_the_menu_and_runs_nothing(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-outside", cx);
    right_click(title_bounds(first, &mut cx).center(), &mut cx);
    let item = cx.debug_bounds("menu-item-0").unwrap();
    // The menu opens at the pointer, so the window's bottom right corner is outside it.
    let corner = gpui::point(item.right() + px(300.), item.bottom() + px(300.));
    cx.simulate_click(corner, Modifiers::default());
    assert!(menu_labels(&window, &mut cx).is_none());
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_press_of_any_button_outside_the_menu_or_the_palette_closes_it(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-outside-buttons", cx);
    let grid = bounds("grid", &mut cx);
    // The menu opens at the title's middle and the palette near the window's top.
    let outside = grid.bottom_right() - gpui::point(px(10.), px(10.));
    let back = MouseButton::Navigate(gpui::NavigationDirection::Back);
    for button in [MouseButton::Right, MouseButton::Middle, back] {
        right_click(title_bounds(first, &mut cx).center(), &mut cx);
        cx.simulate_mouse_down(outside, button, Modifiers::default());
        cx.simulate_mouse_up(outside, button, Modifiers::default());
        assert!(menu_labels(&window, &mut cx).is_none(), "{button:?}");

        press("cmd-shift-p", &mut cx);
        cx.simulate_mouse_down(outside, button, Modifiers::default());
        cx.simulate_mouse_up(outside, button, Modifiers::default());
        assert!(!palette_is_open(&window, &mut cx), "{button:?}");
    }
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_click_on_an_item_runs_it(cx: &mut TestAppContext) {
    let (window, mut cx, first) = two_terminals("menu-click", cx);
    right_click(title_bounds(first, &mut cx).center(), &mut cx);
    let item = cx.debug_bounds("menu-item-1").unwrap();
    cx.simulate_click(item.center(), Modifiers::default());
    assert!(menu_labels(&window, &mut cx).is_none());
    assert_eq!(rects(&window, &mut cx).len(), 3);
}

#[gpui::test]
fn a_right_click_on_a_minimized_terminal_offers_restore_and_close(cx: &mut TestAppContext) {
    let (window, mut cx, _) = two_terminals("menu-minimized", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(minimized(&window, &mut cx).len(), 2);

    right_click(cx.debug_bounds("minimized-0").unwrap().center(), &mut cx);
    assert_eq!(menu_labels(&window, &mut cx).unwrap(), ["Restore", "Close"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(minimized(&window, &mut cx).len(), 1);

    right_click(cx.debug_bounds("minimized-0").unwrap().center(), &mut cx);
    cx.simulate_keystrokes("down enter");
    // The terminal's shell is idle, so it closes without asking.
    assert_eq!(minimized(&window, &mut cx).len(), 0);
}

#[gpui::test]
fn a_right_click_on_a_sidebar_entry_offers_its_menu_and_copy_path_copies(cx: &mut TestAppContext) {
    let repo = testing::repo("menu-sidebar", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| !this.sidebar(cx).entries().is_empty())
            .unwrap()
    });
    let entry = cx.debug_bounds("sidebar-entry-0").unwrap();
    right_click(entry.center(), &mut cx);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap(),
        [
            "Copy path",
            "Open in editor",
            "New terminal here",
            "Show in file manager",
            "Open with default app",
            "Close all folders"
        ]
    );
    cx.simulate_keystrokes("enter");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.map(PathBuf::from), Some(repo.join("a.txt")));
    assert!(menu_labels(&window, &mut cx).is_none());
}

#[gpui::test]
fn the_menu_of_a_sidebar_entry_hands_its_path_to_the_file_manager_and_the_default_app(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("menu-handoff", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| !this.sidebar(cx).entries().is_empty())
            .unwrap()
    });
    let entry = cx.debug_bounds("sidebar-entry-0").unwrap();
    right_click(entry.center(), &mut cx);
    run_menu_item("Show in file manager", &window, &mut cx);
    right_click(entry.center(), &mut cx);
    run_menu_item("Open with default app", &window, &mut cx);

    let path = repo.join("a.txt");
    let handoffs = cx.update(|_, cx| cx.default_global::<Handoffs>().0.clone());
    assert_eq!(
        handoffs,
        [
            (Handoff::ShowInFileManager, path.clone()),
            (Handoff::OpenWithDefaultApp, path)
        ]
    );
}

/// Clicks the item of the open menu that says `label`.
fn run_menu_item(label: &str, window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    let labels = menu_labels(window, cx).expect("a menu is open");
    let index = labels
        .iter()
        .position(|item| item == label)
        .unwrap_or_else(|| panic!("the menu has {label}: {labels:?}"));
    let item = cx
        .debug_bounds(format!("menu-item-{index}").leak())
        .unwrap();
    cx.simulate_click(item.center(), Modifiers::default());
}

/// Right-clicks the sidebar entry at `path`, relative to `repo`, once the sidebar lists it.
fn right_click_entry(
    repo: &Path,
    path: &str,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) {
    let path = repo.join(path);
    wait_for("the sidebar lists the entry", cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                let sidebar = this.sidebar(cx);
                (0..sidebar.entries().len())
                    .any(|index| sidebar.path_of(index) == Some(path.clone()))
            })
            .unwrap()
    });
    let index = window
        .read_with(cx, |this, cx| {
            let sidebar = this.sidebar(cx);
            (0..sidebar.entries().len())
                .position(|index| sidebar.path_of(index) == Some(path.clone()))
                .unwrap()
        })
        .unwrap();
    let entry = cx
        .debug_bounds(format!("sidebar-entry-{index}").leak())
        .unwrap();
    right_click(entry.center(), cx);
}

#[gpui::test]
fn new_terminal_here_on_a_folder_starts_a_terminal_in_that_folder(cx: &mut TestAppContext) {
    let repo = testing::repo("menu-here-folder", &[("inner/b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    let first = focused(&window, &mut cx);
    right_click_entry(&repo, "inner", &window, &mut cx);
    run_menu_item("New terminal here", &window, &mut cx);
    let second = focused(&window, &mut cx);
    assert_ne!(second, first);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert!(has_keyboard(&window, second, &mut cx));
    assert_eq!(
        folder_of(&window, second, &mut cx),
        Some(repo.join("inner"))
    );
}

#[gpui::test]
fn new_terminal_here_on_a_file_starts_a_terminal_in_the_files_folder(cx: &mut TestAppContext) {
    let repo = testing::repo("menu-here-file", &[("inner/b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    let first = focused(&window, &mut cx);
    right_click_entry(&repo, "inner", &window, &mut cx);
    cx.simulate_keystrokes("escape");
    // The right-click selected the folder, and the arrow opens it.
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e right"));
    right_click_entry(&repo, "inner/b.txt", &window, &mut cx);
    run_menu_item("New terminal here", &window, &mut cx);
    let second = focused(&window, &mut cx);
    assert_ne!(second, first);
    assert!(has_keyboard(&window, second, &mut cx));
    assert_eq!(
        folder_of(&window, second, &mut cx),
        Some(repo.join("inner"))
    );
}

#[gpui::test]
fn the_menu_bar_lists_the_commands_and_the_minimized_terminals(cx: &mut TestAppContext) {
    let (window, mut cx, _) = two_terminals("menu-bar", cx);
    if !cfg!(target_os = "macos") {
        // GPUI's test platform keeps the menus that the app sets, and its list is empty
        // until then.
        assert!(
            cx.update(|_, cx| cx.get_menus())
                .unwrap_or_default()
                .is_empty(),
            "only macOS has a menu bar"
        );
        return;
    }
    let names = |cx: &mut VisualTestContext| -> Vec<(String, Vec<String>)> {
        cx.update(|_, cx| cx.get_menus())
            .unwrap()
            .into_iter()
            .map(|menu| {
                // The test reads only the actions of GPUI's menu items.
                #[allow(clippy::wildcard_enum_match_arm)]
                let items = menu
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        gpui::OwnedMenuItem::Action { name, .. } => Some(name.clone()),
                        _ => None,
                    })
                    .collect();
                (menu.name.to_string(), items)
            })
            .collect()
    };
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let before = names(&mut cx);
    assert_eq!(before[4].0, "Window");
    assert_eq!(
        before[4].1,
        ["Minimize terminal", "Zoom terminal", "Minimize", "Zoom"]
    );
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(minimized(&window, &mut cx).len(), 1);
    let after = names(&mut cx);
    assert_eq!(after[4].1.len(), 5);
    assert!(after[4].1[2].starts_with("Restore "), "{:?}", after[4].1);
}

#[gpui::test]
fn about_ruta_in_the_app_menu_shows_the_version(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("menu-about"), cx);
    // The app menu's item dispatches the command's action, as a key does.
    cx.dispatch_action(crate::actions::About);
    assert_eq!(cx.pending_prompt(), Some(about_dialog()));
}

#[gpui::test]
fn the_window_menu_follows_a_title_that_a_minimized_program_sets(cx: &mut TestAppContext) {
    let (window, mut cx, _) = two_terminals("menu-bar-title", cx);
    if !cfg!(target_os = "macos") {
        return;
    }
    // The test reads only the actions of GPUI's menu items.
    #[allow(clippy::wildcard_enum_match_arm)]
    let restore_items = |cx: &mut VisualTestContext| -> Vec<String> {
        cx.update(|_, cx| cx.get_menus())
            .unwrap()
            .into_iter()
            .flat_map(|menu| menu.items)
            .filter_map(|item| match item {
                gpui::OwnedMenuItem::Action { name, .. } if name.starts_with("Restore ") => {
                    Some(name)
                }
                _ => None,
            })
            .collect()
    };
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let second = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-m"));
    assert_eq!(restore_items(&mut cx), ["Restore sh"]);
    window
        .read_with(&cx, |this, cx| {
            this.terminal(second)
                .unwrap()
                .read(cx)
                .pty()
                .write(b"printf '\\033]2;remote\\007'\r".to_vec());
        })
        .unwrap();
    wait_for(
        "the minimized terminal takes the program's title",
        &mut cx,
        |cx| minimized(&window, cx)[0].title == "remote",
    );
    assert_eq!(restore_items(&mut cx), ["Restore remote"]);
}
