//! The lengths of the system in `docs/design.md`, section "Look", as a window draws them at
//! font size 12 and 16: the space between and around the terminals, the insets of a terminal's
//! mark and text, and the heights of the Toolbar and a title row.

use gpui::{Bounds, TestAppContext};

use super::*;

/// The font sizes that each test checks: the default and a larger one, where the heights grow.
pub(super) const SIZES: [f32; 2] = [12., 16.];

/// A control's height at `font_size`: 28 at the default font size, grown with the font size in
/// whole pixels.
pub(super) fn control(font_size: f32) -> f32 {
    (28. * font_size / 12.).round()
}

/// A window 1100 by 700 pixels without the sidebar.
fn window_at(name: &str, cx: &mut TestAppContext) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx) = open_without_sidebar(&testing::folder(name), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    (window, cx)
}

pub(super) fn set_font_size(font_size: f32, cx: &mut VisualTestContext) {
    change_config(&format!("[font]\nsize = {font_size}"), cx);
}

/// The box of terminal `id` as the window draws it.
fn terminal_box(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Bounds<Pixels> {
    let focused = focused(window, cx) == id;
    bounds(
        format!("terminal-{}: {}", id.0, focus_word(focused)).leak(),
        cx,
    )
}

pub(super) fn assert_near(actual: Pixels, wanted: f32, what: &str) {
    let actual = f32::from(actual);
    assert!(
        (actual - wanted).abs() < 0.01,
        "{what} is {actual}, not {wanted}"
    );
}

#[gpui::test]
fn two_terminals_side_by_side_are_8_apart_and_8_from_the_windows_left_right_and_bottom_edges(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_at("system-gaps", cx);
    let first = focused(&window, &mut cx);
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let left = terminal_box(&window, first, &mut cx);
        let right = terminal_box(&window, second, &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        assert_near(
            right.left() - left.right(),
            8.,
            &at("the space between them"),
        );
        assert_near(left.left(), 8., &at("the left terminal's left edge"));
        assert_near(px(1100.) - right.right(), 8., &at("the space at the right"));
        assert_near(
            px(700.) - left.bottom(),
            8.,
            &at("the space under the left one"),
        );
        assert_near(
            px(700.) - right.bottom(),
            8.,
            &at("the space under the right one"),
        );
    }
}

#[gpui::test]
fn a_terminals_mark_and_text_start_12_inside_it_and_its_text_ends_12_above_its_bottom(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_at("system-insets", cx);
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let terminal = terminal_box(&window, id, &mut cx);
        let mark = bounds(format!("title-mark-{}", id.0).leak(), &mut cx);
        let text = bounds("terminal-text", &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        assert_near(mark.left() - terminal.left(), 12., &at("the mark's inset"));
        assert_near(text.left() - terminal.left(), 12., &at("the text's inset"));
        assert_near(
            terminal.bottom() - text.bottom(),
            12.,
            &at("the space under the text"),
        );
    }
}

#[gpui::test]
fn the_toolbar_is_a_control_and_16_high_and_a_title_row_a_control_and_4(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("system-heights", cx);
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let control = control(font_size);
        let toolbar = bounds("toolbar", &mut cx);
        let title_row = bounds(format!("title-{}", id.0).leak(), &mut cx);
        let terminal = terminal_box(&window, id, &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        assert_near(
            toolbar.size.height,
            control + 16.,
            &at("the toolbar's height"),
        );
        assert_near(
            title_row.size.height,
            control + 4.,
            &at("a title row's height"),
        );
        // The toolbar's controls have 8 above and below them, and the terminals start 8
        // under the controls.
        assert_near(
            terminal.top(),
            control + 16.,
            &at("the first terminal's top"),
        );
    }
}
