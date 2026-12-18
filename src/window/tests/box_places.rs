//! Where the boxes over the grid lie in the window, from `docs/design.md`, sections "Look" and
//! "Settings": in the middle of the grid, at least the sheet's margin from the terminals at each
//! side of the grid, and the sheet's margin under the toolbar. The command palette and Themes lie over the
//! Toolbar, and `palette_box.rs` and `choose_theme.rs` check their place.

use gpui::{Bounds, TestAppContext};

use super::*;
use crate::look::SHEET_MARGIN;

/// The font sizes that each test checks: the default, and one at which the sheet's width at
/// that size is wider than the grid less its margins.
const SIZES: [f32; 2] = [12., 16.];

/// A window 1100 by 700 pixels with the sidebar, as the audit had it.
fn wide_window(name: &str, cx: &mut TestAppContext) -> VisualTestContext {
    window_of(name, 1100., cx).1
}

/// A window `width` by 700 pixels with the sidebar.
fn window_of(
    name: &str,
    width: f32,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx) = open(&testing::folder(name), cx);
    cx.simulate_resize(size(px(width), px(700.)));
    (window, cx)
}

fn set_font_size(font_size: f32, cx: &mut VisualTestContext) {
    change_config(&format!("[font]\nsize = {font_size}"), cx);
}

fn left_and_right(bounds: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(bounds.left()), f32::from(bounds.right()))
}

/// Checks that the element of `selector` lies in the middle of the grid, as wide as `width`
/// at the default font size scaled to `font_size`, and narrower where that leaves less than the
/// sheet's margin from the terminals at each side of the grid. The window's one terminal is the
/// grid as it shows.
fn assert_in_middle_of_grid(
    selector: &'static str,
    width: f32,
    font_size: f32,
    cx: &mut VisualTestContext,
) {
    let window = cx
        .update(|window, _| window.window_handle().downcast::<RutaWindow>())
        .expect("a Ruta window");
    let (grid_left, grid_right) = left_and_right(focused_box(&window, cx));
    let (left, right) = left_and_right(bounds(selector, cx));
    let at = format!(
        "{selector} at size {font_size}: {left} to {right} in a grid from {grid_left} to {grid_right}"
    );
    assert!(
        (f32::midpoint(left, right) - f32::midpoint(grid_left, grid_right)).abs() < 0.5,
        "{at} lies in the middle of the grid"
    );
    let room = grid_right - grid_left - 2. * SHEET_MARGIN;
    let wanted = (width * font_size / 12.).min(room);
    assert!((right - left - wanted).abs() < 0.5, "{at} is {wanted} wide");
}

#[gpui::test]
fn the_welcome_sits_in_the_middle_of_the_grid(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-lists", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_in_middle_of_grid("welcome-box", 420., font_size, &mut cx);
        press("escape", &mut cx);
    }
}

/// Screen check 8 found the sheet 4 closer to the terminals than its margin, because it counted
/// the margin from the grid's element. In a window 500 wide the Welcome and the confirmation
/// are narrower than their width, so the margin decides their sides.
#[gpui::test]
fn in_a_narrow_window_the_welcome_and_the_confirmation_keep_the_sheets_margin_from_the_terminals(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = window_of("box-places-narrow", 500., cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    cx.dispatch_action(crate::actions::ToggleSidebar);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_in_middle_of_grid("welcome-box", 420., font_size, &mut cx);
        press("escape cmd-shift-p", &mut cx);
        type_line("about", &mut cx);
        assert_in_middle_of_grid("confirmation-box", 420., font_size, &mut cx);
        press("escape", &mut cx);
    }
}

/// Checks that the element of `selector` starts the sheet's margin under the toolbar.
fn assert_sheet_margin_under_toolbar(
    selector: &'static str,
    font_size: f32,
    cx: &mut VisualTestContext,
) {
    let toolbar_bottom = f32::from(bounds("toolbar", cx).bottom());
    let top = f32::from(bounds(selector, cx).top());
    assert!(
        (top - toolbar_bottom - SHEET_MARGIN).abs() < 0.5,
        "{selector} at size {font_size} starts at {top}, {SHEET_MARGIN} under the toolbar's \
         bottom at {toolbar_bottom}"
    );
}

#[gpui::test]
fn every_box_over_the_grid_starts_the_sheets_margin_under_the_toolbar(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-top", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_sheet_margin_under_toolbar("welcome-box", font_size, &mut cx);
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_confirmation_that_ruta_draws_sits_in_the_middle_of_the_grid_the_sheets_margin_under_the_toolbar(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("box-places-confirmation", cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        type_line("about", &mut cx);
        assert_in_middle_of_grid("confirmation-box", 420., font_size, &mut cx);
        assert_sheet_margin_under_toolbar("confirmation-box", font_size, &mut cx);
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_explanation_of_a_setting_starts_where_the_rows_icon_starts(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-text", cx);
    press("cmd-,", &mut cx);
    assert_eq!(
        bounds("settings-explanation", &mut cx).left(),
        bounds("palette-lead-0", &mut cx).left()
    );
}

#[gpui::test]
fn a_settings_rows_icon_starts_as_far_inside_its_row_as_a_sidebar_entrys_arrow(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("box-places-row-inset", &[("src/a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the folder", &mut cx, |cx| {
        entries(&window, cx) == ["src"]
    });
    let entry = bounds("sidebar-entry-0", &mut cx).left();
    let entry_text = bounds("sidebar-arrow-0", &mut cx).left();
    press("cmd-,", &mut cx);
    let row = bounds("palette-row-0", &mut cx).left();
    let row_icon = bounds("palette-lead-0", &mut cx).left();
    assert_eq!(row_icon - row, entry_text - entry);
}
