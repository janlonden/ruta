//! A drag of the sidebar's right edge sets its width in every window, between 20 characters or
//! the width of the toolbar's labels and half the window, and a double click resets it.

use gpui::{Modifiers, MouseButton, TestAppContext};

use super::*;
use crate::window::sidebar_edge::tests::{
    drag_sidebar_edge, press_and_move_sidebar_edge, sidebar_edge, sidebar_width,
};

/// The width of one character of the one font. The test text system gives each character 0.6
/// of the font size, so 7.2 pixels at 12.
fn character(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| f32::from(look::character_width(window, cx)))
}

/// The saved width in characters, which every window reads.
fn saved_width(cx: &mut VisualTestContext) -> Option<u16> {
    cx.update(|_, cx| settings::sidebar_width(cx))
}

fn assert_width(cx: &mut VisualTestContext, expected: f32) {
    let width = sidebar_width(cx);
    // The layout rounds to whole device pixels.
    assert!((width - expected).abs() < 1., "{width} is not {expected}");
}

#[gpui::test]
fn a_drag_of_the_edge_sets_the_width_in_whole_characters_in_every_window(cx: &mut TestAppContext) {
    let (_, mut first) = open(&testing::folder("sidebar-width-a"), cx);
    let (_, mut second) = open(&testing::folder("sidebar-width-b"), cx);
    let character = character(&mut first);
    assert!((character - 7.2).abs() < 0.001, "{character}");
    assert_width(&mut first, 260.);

    // 260 pixels are 36.1 characters, and the drag adds 10 more.
    drag_sidebar_edge(10. * character, &mut first);
    assert_eq!(saved_width(&mut first), Some(46));
    assert_width(&mut first, 46. * character);
    second.run_until_parked();
    assert_width(&mut second, 46. * character);
}

#[gpui::test]
fn a_drag_stops_at_the_labels_and_at_half_the_window(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-limits"), cx);
    let character = character(&mut cx);

    drag_sidebar_edge(-1000., &mut cx);
    // The labels keep their part's padding after them (`docs/design.md`, Toolbar).
    let labels_end =
        f32::from(bounds("sidebar-label-changes", &mut cx).right()) + look::BAR_PART_PADDING;
    let width = sidebar_width(&mut cx);
    assert!(width >= labels_end && width >= 20. * character, "{width}");
    assert!(
        width - character < labels_end.max(20. * character),
        "{width}"
    );

    drag_sidebar_edge(2000., &mut cx);
    let half = f32::from(cx.update(|window, _| window.viewport_size().width)) / 2.;
    let width = sidebar_width(&mut cx);
    assert!(width <= half && width > half - character, "{width} {half}");
}

#[gpui::test]
fn a_double_click_on_the_edge_resets_the_width(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-reset"), cx);
    drag_sidebar_edge(80., &mut cx);
    assert!(saved_width(&mut cx).is_some());

    let edge = sidebar_edge(&mut cx);
    click_at(edge, 2, &mut cx);
    assert_eq!(saved_width(&mut cx), None);
    assert_width(&mut cx, 260.);
}

#[gpui::test]
fn a_narrow_window_shows_half_its_width_and_keeps_the_saved_width(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-narrow"), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    drag_sidebar_edge(150., &mut cx);
    let saved = saved_width(&mut cx);
    let wide = sidebar_width(&mut cx);

    cx.simulate_resize(size(px(600.), px(700.)));
    cx.run_until_parked();
    assert_width(&mut cx, 300.);
    assert_eq!(saved_width(&mut cx), saved);

    cx.simulate_resize(size(px(1100.), px(700.)));
    cx.run_until_parked();
    assert_width(&mut cx, wide);
}

#[gpui::test]
fn the_terminals_give_way_and_their_shells_get_the_new_size_once_the_drag_ends(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("sidebar-width-shells"), cx);
    let id = focused(&window, &mut cx);
    let rect = rects(&window, &mut cx);
    let before = columns_and_rows(&window, id, &mut cx);

    let to = press_and_move_sidebar_edge(100., &mut cx);
    assert_eq!(columns_and_rows(&window, id, &mut cx), before);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let after = columns_and_rows(&window, id, &mut cx);
    assert!(after.0 < before.0, "{before:?} {after:?}");
    assert_eq!(after.1, before.1);
    // The terminals keep their cells of the grid.
    assert_eq!(rects(&window, &mut cx), rect);
}

/// Adds ten changed files one at a time, so the number in the label "Changes" gets a second
/// digit, then switches to the changes list. The sidebar must keep its width at each step.
fn assert_the_contents_keep_the_width(
    repo: &Path,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) {
    let width = sidebar_width(cx);
    for count in 1..=10 {
        testing::write(repo, &format!("{count}.txt"), "x\n");
        wait_for("the sidebar lists the new file", cx, |cx| {
            entries(window, cx).len() == count
        });
        assert_eq!(sidebar_width(cx), width, "with {count} changes");
    }
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g"));
    assert_eq!(sidebar_width(cx), width, "with the changes list");
}

#[gpui::test]
fn the_narrowest_sidebar_keeps_its_width_when_the_number_of_changes_gets_a_digit(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sidebar-width-changes", &[]);
    let (window, mut cx) = open(&repo, cx);
    drag_sidebar_edge(-1000., &mut cx);
    assert_the_contents_keep_the_width(&repo, &window, &mut cx);

    // In a window where the folder has no room to spare, it starts one gap after the longer
    // label, which reaches past the sidebar's edge.
    let width = sidebar_width(&mut cx);
    cx.simulate_resize(size(px(500.), px(700.)));
    assert_eq!(sidebar_width(&mut cx), width);
    let label = bounds("sidebar-label-changes", &mut cx);
    let folder = bounds("toolbar-folder", &mut cx);
    let gap = f32::from(folder.left() - label.right());
    assert!((gap - look::BAR_ITEM_GAP).abs() <= 1., "{gap}");
}

#[gpui::test]
fn the_default_width_at_a_small_font_size_stays_when_the_number_of_changes_gets_a_digit(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sidebar-width-changes-small", &[]);
    let (window, mut cx) = open(&repo, cx);
    // At 8 pixels the labels need more than the default width on macOS, where the window
    // buttons before them keep their size.
    for _ in 0..4 {
        cx.simulate_keystrokes(&crate::test_keys("cmd--"));
    }
    assert_the_contents_keep_the_width(&repo, &window, &mut cx);
}
