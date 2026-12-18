//! Where the boxes over the window lie in the window, from `docs/design.md`, sections "Look" and
//! "Settings": the sheet's margin under the toolbar. `over_window.rs` checks that they sit on the
//! window's middle. The command palette and Themes lie over the Toolbar, and `palette_box.rs`
//! and `choose_theme.rs` check their place.

use gpui::TestAppContext;

use super::*;
use crate::look::SHEET_MARGIN;

/// The font sizes that each test checks: the default and a larger one.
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
fn the_welcome_and_the_confirmation_start_the_sheets_margin_under_the_toolbar(
    cx: &mut TestAppContext,
) {
    let mut cx = wide_window("box-places-top", cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        assert_sheet_margin_under_toolbar("welcome-box", font_size, &mut cx);
        press("escape cmd-shift-p", &mut cx);
        type_line("about", &mut cx);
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
