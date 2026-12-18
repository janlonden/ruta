//! A drag of the left edge of the preview beside the grid sets its width in every window, in
//! whole characters, between the default width and the width of the grid beside it, and a
//! double click resets it (`docs/design.md`, Look).

use gpui::{Point, TestAppContext, point};

use super::*;
use crate::window::edges::tests::{press_and_move, release};

/// The width of one character of the one font: 7.2 pixels at 12 in the test text system.
fn character(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| f32::from(look::character_width(window, cx)))
}

/// The width the preview beside the grid shows.
fn panel_width(cx: &mut VisualTestContext) -> f32 {
    f32::from(bounds("preview-panel", cx).size.width)
}

/// A point on the left edge of the preview beside the grid: in the middle of the space between
/// the terminals and the panel, half way down the panel.
fn panel_edge(cx: &mut VisualTestContext) -> Point<Pixels> {
    let panel = bounds("preview-panel", cx);
    point(panel.left() - px(4.), panel.center().y)
}

/// Drags the left edge of the preview beside the grid `by` pixels sideways.
fn drag_panel_edge(by: f32, cx: &mut VisualTestContext) {
    let from = panel_edge(cx);
    let to = press_and_move(from, by, cx);
    release(to, cx);
}

/// The width of the window's one terminal, the grid as it shows.
fn grid_width(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> f32 {
    f32::from(focused_box(window, cx).size.width)
}

fn assert_width(cx: &mut VisualTestContext, expected: f32) {
    let width = panel_width(cx);
    // The layout rounds to whole device pixels.
    assert!((width - expected).abs() < 1., "{width} is not {expected}");
}

/// A window 1600 by 800 pixels with the sidebar hidden, showing `a.txt` in the preview beside
/// the grid.
fn window_beside(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    window_beside_at(name, 1600., cx)
}

/// A window `width` by 800 pixels with the sidebar hidden, showing `a.txt` in the preview beside
/// the grid.
fn window_beside_at(
    name: &str,
    width: f32,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx, _) =
        window_with_file(name, "a.txt", b"a\n", size(px(width), px(800.)), cx);
    click("preview-Move", 1, &mut cx);
    (window, cx)
}

#[gpui::test]
fn a_drag_of_the_edge_widens_the_panel_in_whole_characters_and_narrows_the_grid_as_much(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("panel-width-drag", cx);
    let character = character(&mut cx);
    assert_width(&mut cx, 400.);
    let grid = grid_width(&window, &mut cx);

    // 400 pixels are 55.6 characters, and the drag adds 10 more.
    drag_panel_edge(-10. * character, &mut cx);
    let width = panel_width(&mut cx);
    assert_width(&mut cx, 66. * character);
    let narrowed = grid - grid_width(&window, &mut cx);
    assert!((narrowed - (width - 400.)).abs() < 1., "{narrowed} {width}");
}

#[gpui::test]
fn a_double_click_on_the_edge_resets_the_width(cx: &mut TestAppContext) {
    let (_, mut cx) = window_beside("panel-width-reset", cx);
    drag_panel_edge(-80., &mut cx);
    assert!(panel_width(&mut cx) > 450.);

    let edge = panel_edge(&mut cx);
    click_at(edge, 2, &mut cx);
    assert_width(&mut cx, 400.);
}

/// Checks that a drag of the edge in a window `window_width` wide stops at the default width
/// and where the grid is as wide as the panel.
fn assert_drag_stops(name: &str, window_width: f32, cx: &mut TestAppContext) {
    let (window, mut cx) = window_beside_at(name, window_width, cx);
    let character = character(&mut cx);

    // The least width is the default, rounded up to whole characters.
    drag_panel_edge(1000., &mut cx);
    assert_width(&mut cx, 56. * character);

    drag_panel_edge(-2000., &mut cx);
    let width = panel_width(&mut cx);
    let grid = grid_width(&window, &mut cx);
    // One character less of the panel gives the grid one more, so the grid is less than two
    // characters wider than the panel.
    assert!(
        grid >= width && grid < width + 2. * character,
        "in a window {window_width} wide the grid is {grid} beside a panel of {width}"
    );
}

#[gpui::test]
fn a_drag_stops_at_the_default_width_and_where_the_grid_is_as_wide_as_the_panel(
    cx: &mut TestAppContext,
) {
    assert_drag_stops("panel-width-limits", 1600., cx);
}

/// Screen check 8 found the widest drag in a window 1100 wide leaving the panel 541.5 wide
/// beside a grid of 534.5.
#[gpui::test]
fn in_a_window_1100_wide_a_drag_stops_where_the_grid_is_as_wide_as_the_panel(
    cx: &mut TestAppContext,
) {
    assert_drag_stops("panel-width-limits-1100", 1100., cx);
}

#[gpui::test]
fn a_new_window_opens_the_panel_at_the_dragged_width(cx: &mut TestAppContext) {
    let (window, mut cx) = window_beside("panel-width-windows", cx);
    let character = character(&mut cx);
    drag_panel_edge(-10. * character, &mut cx);
    press("escape", &mut cx);

    let folder = window
        .read_with(&cx, RutaWindow::focused_folder)
        .unwrap()
        .unwrap();
    let (other, mut other_cx) = open_without_sidebar(&folder, &mut cx);
    other_cx.simulate_resize(size(px(1600.), px(800.)));
    open_from_file_search(&other, &mut other_cx);
    assert_width(&mut other_cx, 66. * character);
}
