//! The context menu of a right-click in a terminal's text (`docs/design.md`, Mouse).

use gpui::{Modifiers, MouseButton, TestAppContext};

use super::links::{link_modifier, point_with_link_modifier, preview_path, run, shows_link};
use super::menu::{menu_labels, right_click};
use super::mouse::{start_mouse_program, text_point, two_terminals};
use super::*;

#[gpui::test]
fn a_right_click_in_the_text_opens_the_menu_of_the_text(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu"), cx);
    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap(),
        ["Paste", "Select all", "Find", "Clear scrollback"]
    );
}

#[gpui::test]
fn copy_in_the_menu_of_the_text_copies_the_selection(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu-copy"), cx);
    let id = focused(&window, &mut cx);
    // No `clear` before the command: the `clear` of Linux's ncurses erases the scrollback
    // after the screen (`CSI 3 J` last), and the one of macOS before it, so the copied text
    // would start with the output line only on Linux.
    testing::type_line_at_once("echo copy-$((6*7))", &mut cx);
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("copy-42")
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-a"));

    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(menu_labels(&window, &mut cx).unwrap()[0], "Copy");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(menu_labels(&window, &mut cx).is_none());
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert!(
        copied
            .as_deref()
            .is_some_and(|text| text.contains("\ncopy-42\n")),
        "copied: {copied:?}"
    );
}

#[gpui::test]
fn open_link_in_the_menu_opens_the_url_under_the_pointer(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu-link"), cx);
    let id = focused(&window, &mut cx);
    run(
        "echo https://example.com/$((6*7)).",
        "https://example.com/42.",
        &window,
        id,
        &mut cx,
    );

    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap()[..2],
        ["Open link", "Copy link"]
    );
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/42"));

    right_click(text_point(1., 0.), &mut cx);
    cx.simulate_keystrokes("down enter");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("https://example.com/42"));
}

#[gpui::test]
fn a_path_offers_its_link_only_once_the_check_has_found_its_file(cx: &mut TestAppContext) {
    let repo = testing::repo("text-menu-path", &[("docs/guide.md", "# Guide\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    let id = focused(&window, &mut cx);
    run(
        "cd docs && echo guide.md:$((1+2)):7",
        "guide.md:3:7",
        &window,
        id,
        &mut cx,
    );

    // Without the link modifier no check has run, and the menu doesn't wait for one.
    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(menu_labels(&window, &mut cx).unwrap()[0], "Paste");
    cx.simulate_keystrokes("escape");

    point_with_link_modifier(text_point(1., 0.), &mut cx);
    let right_click_held = |cx: &mut VisualTestContext| {
        let position = text_point(1., 0.);
        cx.simulate_mouse_down(position, MouseButton::Right, link_modifier());
        cx.simulate_mouse_up(position, MouseButton::Right, link_modifier());
        cx.run_until_parked();
    };
    right_click_held(&mut cx);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap()[..2],
        ["Open link", "Copy link"]
    );
    cx.simulate_keystrokes("down enter");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("guide.md:3:7"));

    right_click_held(&mut cx);
    cx.simulate_keystrokes("enter");
    wait_for("the preview opens", &mut cx, |cx| {
        preview_path(&window, cx).is_some()
    });
    assert_eq!(
        preview_path(&window, &mut cx),
        Some(repo.join("docs/guide.md"))
    );
}

#[gpui::test]
fn a_path_that_the_check_found_stays_a_link_in_the_menu_after_the_modifier_is_up(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("text-menu-path-released", &[("docs/guide.md", "# Guide\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    let id = focused(&window, &mut cx);
    run(
        "cd docs && echo guide.md:$((1+2)):7",
        "guide.md:3:7",
        &window,
        id,
        &mut cx,
    );
    point_with_link_modifier(text_point(1., 0.), &mut cx);
    wait_for("the check finds the file", &mut cx, |cx| {
        shows_link(&window, id, cx)
    });
    cx.simulate_modifiers_change(Modifiers::none());

    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(
        menu_labels(&window, &mut cx).unwrap()[..2],
        ["Open link", "Copy link"]
    );
    cx.simulate_keystrokes("escape");

    // A plain click still selects text and opens nothing.
    click_at(text_point(1., 0.), 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx), None);
}

#[gpui::test]
fn a_right_click_on_a_terminal_without_the_focus_focuses_it_and_opens_the_menu(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = two_terminals("text-menu-unfocused", cx);
    // GPUI tells the window about a click's focus only while the window is active, so the
    // arrangement follows the click.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    assert!(!has_keyboard(&window, left, &mut cx));

    right_click(text_point(1., 0.), &mut cx);
    assert_eq!(focused(&window, &mut cx), left);
    assert!(menu_labels(&window, &mut cx).is_some());
    cx.simulate_keystrokes("escape");
    assert!(has_keyboard(&window, left, &mut cx));
}

#[gpui::test]
fn a_right_click_in_mouse_mode_goes_to_the_program(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu-report"), cx);
    let id = focused(&window, &mut cx);
    start_mouse_program(&window, id, &mut cx);

    right_click(text_point(1., 1.), &mut cx);
    wait_for(
        "the program prints the press and the release",
        &mut cx,
        |cx| screen_text(&window, id, cx).contains("^[[<2;1;2M^[[<2;1;2m"),
    );
    assert!(menu_labels(&window, &mut cx).is_none());
}

#[gpui::test]
fn shift_and_a_right_click_in_mouse_mode_open_the_menu(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu-shift"), cx);
    let id = focused(&window, &mut cx);
    start_mouse_program(&window, id, &mut cx);

    let position = text_point(1., 1.);
    cx.simulate_mouse_down(position, MouseButton::Right, Modifiers::shift());
    cx.simulate_mouse_up(position, MouseButton::Right, Modifiers::shift());
    cx.run_until_parked();
    assert!(menu_labels(&window, &mut cx).is_some());
    assert!(!screen_text(&window, id, &mut cx).contains("^[["));
}

#[gpui::test]
fn a_menu_moved_inside_the_window_ends_where_the_terminals_end(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-menu-edge"), cx);
    let id = focused(&window, &mut cx);
    let terminal = bounds(format!("terminal-{}: focused", id.0).leak(), &mut cx);
    // A right-click in the text near the bottom right corner, where the menu has no room.
    right_click(
        terminal.bottom_right() - gpui::point(px(30.), px(30.)),
        &mut cx,
    );
    assert!(menu_labels(&window, &mut cx).is_some());
    let menu = bounds("menu", &mut cx);
    assert_eq!(menu.right(), terminal.right());
    assert_eq!(menu.bottom(), terminal.bottom());
}
