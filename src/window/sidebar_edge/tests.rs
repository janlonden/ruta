//! What the tests of the sidebar's edge share on every platform: the window tests of the
//! sidebar's width, and the tests of `windows` that save the width.

use gpui::{Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};

/// The width the sidebar shows.
pub(crate) fn sidebar_width(cx: &mut VisualTestContext) -> f32 {
    cx.run_until_parked();
    let sidebar = cx.debug_bounds("sidebar").expect("the sidebar is drawn");
    f32::from(sidebar.size.width)
}

/// A point on the sidebar's right edge, half way down the window.
pub(crate) fn sidebar_edge(cx: &mut VisualTestContext) -> Point<Pixels> {
    let height = cx.update(|window, _| window.viewport_size().height);
    point(px(sidebar_width(cx)), height / 2.)
}

/// Presses the sidebar's edge and moves the pointer `by` pixels sideways, in steps, without
/// letting go.
pub(crate) fn press_and_move_sidebar_edge(by: f32, cx: &mut VisualTestContext) -> Point<Pixels> {
    let from = sidebar_edge(cx);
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
pub(crate) fn drag_sidebar_edge(by: f32, cx: &mut VisualTestContext) {
    let to = press_and_move_sidebar_edge(by, cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}
