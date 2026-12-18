//! Where the boxes over the grid and the settings sheet lie in the window, from
//! `docs/design.md`, sections "Look" and "Settings sheet": in the middle of the grid, at
//! least the sheet's margin from each side of the grid, and the sheet's margin under the
//! toolbar. Their query starts where the text of their rows starts.

use gpui::{Bounds, TestAppContext};

use super::*;
use crate::look::{ROW_PADDING, SHEET_MARGIN};

/// The font sizes that each test checks: the default, and one at which the sheet's width at
/// that size is wider than the grid less its margins.
const SIZES: [f32; 2] = [12., 16.];

/// A window 1100 by 700 pixels with the sidebar, as the audit had it.
fn wide_window(name: &str, cx: &mut TestAppContext) -> VisualTestContext {
    let (_window, cx) = open(&testing::folder(name), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    cx
}

fn set_font_size(font_size: f32, cx: &mut VisualTestContext) {
    change_config(&format!("[font]\nsize = {font_size}"), cx);
}

fn left_and_right(bounds: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(bounds.left()), f32::from(bounds.right()))
}

/// Checks that the element of `selector` lies in the middle of the grid, as wide as `width`
/// at the default font size scaled to `font_size`, and narrower where that leaves less than the
/// sheet's margin at each side of the grid.
fn assert_in_middle_of_grid(
    selector: &'static str,
    width: f32,
    font_size: f32,
    cx: &mut VisualTestContext,
) {
    let (grid_left, grid_right) = left_and_right(bounds("grid", cx));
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
fn the_settings_sheet_and_choose_theme_in_its_place_keep_the_sheets_margin_from_the_grid(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("box-places-sheet", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-,", &mut cx);
        assert_in_middle_of_grid("settings-sheet", 580., font_size, &mut cx);

        type_line("theme for light", &mut cx);
        assert_in_middle_of_grid("list-box", 580., font_size, &mut cx);
        press("escape escape", &mut cx);
    }
}

#[gpui::test]
fn the_palette_and_the_boxes_drawn_like_it_sit_in_the_middle_of_the_grid(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-lists", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        for keys in ["cmd-shift-p", "cmd-p", "cmd-shift-f"] {
            press(keys, &mut cx);
            assert_in_middle_of_grid("list-box", 580., font_size, &mut cx);
            press("escape", &mut cx);
        }
        cx.dispatch_action(crate::actions::ChooseTheme);
        assert_in_middle_of_grid("list-box", 580., font_size, &mut cx);
        press("escape", &mut cx);

        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_in_middle_of_grid("welcome-box", 420., font_size, &mut cx);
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
fn every_box_over_the_grid_and_the_settings_sheet_start_the_sheets_margin_under_the_toolbar(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("box-places-top", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-,", &mut cx);
        assert_sheet_margin_under_toolbar("settings-sheet", font_size, &mut cx);
        type_line("theme for light", &mut cx);
        assert_sheet_margin_under_toolbar("list-box", font_size, &mut cx);
        press("escape escape", &mut cx);

        for keys in ["cmd-shift-p", "cmd-p", "cmd-shift-f"] {
            press(keys, &mut cx);
            assert_sheet_margin_under_toolbar("list-box", font_size, &mut cx);
            press("escape", &mut cx);
        }
        cx.dispatch_action(crate::actions::ChooseTheme);
        assert_sheet_margin_under_toolbar("list-box", font_size, &mut cx);
        press("escape", &mut cx);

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

/// Where the text of the row of `selector` starts.
fn row_text_left(selector: &'static str, cx: &mut VisualTestContext) -> Pixels {
    bounds(selector, cx).left() + px(ROW_PADDING)
}

#[gpui::test]
fn the_query_and_the_explanation_start_where_the_rows_text_starts(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-text", cx);
    press("cmd-shift-p", &mut cx);
    assert_eq!(
        bounds("query-field", &mut cx).left(),
        row_text_left("palette-row-0", &mut cx)
    );
    press("escape cmd-,", &mut cx);
    let row = row_text_left("setting-font.family", &mut cx);
    assert_eq!(bounds("query-field", &mut cx).left(), row);
    assert_eq!(bounds("settings-explanation", &mut cx).left(), row);
}

#[gpui::test]
fn a_settings_rows_text_starts_as_far_inside_its_row_as_a_sidebar_entrys_text(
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
    let row = bounds("setting-font.family", &mut cx).left();
    let row_text = bounds("setting-label-font.family", &mut cx).left();
    assert_eq!(row_text - row, entry_text - entry);
}

#[gpui::test]
fn the_pill_in_a_query_line_ends_its_box_where_the_rows_text_ends(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-pill", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-,", &mut cx);
        assert_eq!(
            bounds("settings-close", &mut cx).right(),
            bounds("setting-value-font.family", &mut cx).right(),
            "the settings sheet at size {font_size}"
        );
        type_line("theme for light", &mut cx);
        assert_eq!(
            bounds("theme-picker-back", &mut cx).right(),
            bounds("theme-note-0", &mut cx).right(),
            "choose theme at size {font_size}"
        );
        press("escape escape", &mut cx);
    }
}

#[gpui::test]
fn a_query_line_is_as_high_without_a_pill_as_with_one(cx: &mut TestAppContext) {
    let mut cx = wide_window("box-places-query-line", cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        let palette = bounds("query-line", &mut cx).size.height;
        press("escape", &mut cx);
        press("cmd-,", &mut cx);
        let settings = bounds("query-line", &mut cx).size.height;
        press("escape", &mut cx);
        assert_eq!(palette, settings, "at size {font_size}");
    }
}
