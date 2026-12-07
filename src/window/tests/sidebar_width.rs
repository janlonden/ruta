//! A drag of the sidebar's right edge sets its width in every window, between 20 characters or
//! the width of the toolbar's labels and half the window, and a double click resets it.

use gpui::{Modifiers, MouseButton, TestAppContext, point};

use super::*;

/// The width the sidebar shows.
fn sidebar_width(cx: &mut VisualTestContext) -> f32 {
    f32::from(bounds("sidebar", cx).size.width)
}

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

/// A point on the sidebar's right edge, half way down the window.
fn edge(cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
    let height = cx.update(|window, _| window.viewport_size().height);
    point(px(sidebar_width(cx)), height / 2.)
}

/// Presses the sidebar's edge and moves the pointer `by` pixels sideways, in steps, without
/// letting go.
fn press_and_move_edge(by: f32, cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
    let from = edge(cx);
    let none = Modifiers::default();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    let to = from + point(px(by), px(0.));
    for step in 1..=4 {
        let position = from + point(px(by * step as f32 / 4.), px(0.));
        cx.simulate_mouse_move(position, MouseButton::Left, none);
    }
    cx.run_until_parked();
    to
}

/// Drags the sidebar's edge `by` pixels sideways.
fn drag_edge(by: f32, cx: &mut VisualTestContext) {
    let to = press_and_move_edge(by, cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn a_drag_of_the_edge_sets_the_width_in_whole_characters_in_every_window(cx: &mut TestAppContext) {
    let (_, mut first) = open(&testing::folder("sidebar-width-a"), cx);
    let (_, mut second) = open(&testing::folder("sidebar-width-b"), cx);
    let character = character(&mut first);
    assert!((character - 7.2).abs() < 0.001, "{character}");
    assert_width(&mut first, 260.);

    // 260 pixels are 36.1 characters, and the drag adds 10 more.
    drag_edge(10. * character, &mut first);
    assert_eq!(saved_width(&mut first), Some(46));
    assert_width(&mut first, 46. * character);
    second.run_until_parked();
    assert_width(&mut second, 46. * character);
}

#[gpui::test]
fn a_drag_stops_at_the_labels_and_at_half_the_window(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-limits"), cx);
    let character = character(&mut cx);

    drag_edge(-1000., &mut cx);
    let labels_end = f32::from(bounds("sidebar-label-changes", &mut cx).right());
    let width = sidebar_width(&mut cx);
    assert!(width >= labels_end && width >= 20. * character, "{width}");
    assert!(
        width - character < labels_end.max(20. * character),
        "{width}"
    );

    drag_edge(2000., &mut cx);
    let half = f32::from(cx.update(|window, _| window.viewport_size().width)) / 2.;
    let width = sidebar_width(&mut cx);
    assert!(width <= half && width > half - character, "{width} {half}");
}

#[gpui::test]
fn a_double_click_on_the_edge_resets_the_width(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-reset"), cx);
    drag_edge(80., &mut cx);
    assert!(saved_width(&mut cx).is_some());

    let edge = edge(&mut cx);
    click_at(edge, 2, &mut cx);
    assert_eq!(saved_width(&mut cx), None);
    assert_width(&mut cx, 260.);
}

#[gpui::test]
fn a_narrow_window_shows_half_its_width_and_keeps_the_saved_width(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("sidebar-width-narrow"), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    drag_edge(150., &mut cx);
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

    let to = press_and_move_edge(100., &mut cx);
    assert_eq!(columns_and_rows(&window, id, &mut cx), before);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let after = columns_and_rows(&window, id, &mut cx);
    assert!(after.0 < before.0, "{before:?} {after:?}");
    assert_eq!(after.1, before.1);
    // The terminals keep their cells of the grid.
    assert_eq!(rects(&window, &mut cx), rect);
}
