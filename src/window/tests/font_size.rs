//! The font size of running windows, changed with the three commands and with the config
//! file.

use alacritty_terminal::grid::Dimensions;
use gpui::TestAppContext;

use super::*;
use crate::command::Command;

fn font_size(cx: &mut VisualTestContext) -> f32 {
    cx.update(|_, cx| look::font_size(cx))
}

fn change(cx: &mut VisualTestContext) -> i32 {
    cx.update(|_, cx| settings::font_size_change(cx))
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys(keys));
    cx.run_until_parked();
}

/// The columns and rows of text that a window's focused terminal has.
fn text_size(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> (usize, usize) {
    let id = window
        .read_with(cx, |this, _| this.arrangement().focused().unwrap())
        .unwrap();
    read_term(window, id, cx, |term| (term.columns(), term.screen_lines()))
}

#[gpui::test]
fn the_keys_increase_decrease_and_reset_the_font_size_by_1_pixel(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("keys"), cx);
    assert_eq!(font_size(&mut cx), 12.);
    press("cmd-=", &mut cx);
    press("cmd-=", &mut cx);
    assert_eq!(font_size(&mut cx), 14.);
    press("cmd--", &mut cx);
    assert_eq!(font_size(&mut cx), 13.);
    press("cmd-0", &mut cx);
    assert_eq!(font_size(&mut cx), 12.);
    assert_eq!(change(&mut cx), 0);
}

#[gpui::test]
fn the_font_size_stops_at_72_and_at_6(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("limits"), cx);
    change_config("[font]\nsize = 70", &mut cx);
    for _ in 0..5 {
        press("cmd-=", &mut cx);
    }
    assert_eq!(font_size(&mut cx), 72.);
    assert_eq!(change(&mut cx), 2);
    change_config("[font]\nsize = 8", &mut cx);
    press("cmd-0", &mut cx);
    for _ in 0..5 {
        press("cmd--", &mut cx);
    }
    assert_eq!(font_size(&mut cx), 6.);
    assert_eq!(change(&mut cx), -2);
}

#[gpui::test]
fn the_view_menu_items_and_the_palette_run_the_commands(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("menu-and-palette"), cx);
    // The menu bar's items dispatch the action of the command, as the palette does.
    cx.update(|window, cx| {
        window.dispatch_action(crate::actions::action(Command::IncreaseFontSize), cx);
    });
    assert_eq!(font_size(&mut cx), 13.);
    press("cmd-shift-p", &mut cx);
    cx.simulate_input("decrease font");
    press("enter", &mut cx);
    assert_eq!(font_size(&mut cx), 12.);
    assert!(!palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn an_edit_of_the_font_size_setting_moves_the_font_size_and_keeps_the_change(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = open(&testing::folder("edit"), cx);
    press("cmd-=", &mut cx);
    press("cmd-=", &mut cx);
    press("cmd-=", &mut cx);
    assert_eq!(font_size(&mut cx), 15.);
    change_config("[font]\nsize = 20", &mut cx);
    assert_eq!(font_size(&mut cx), 23.);
    assert_eq!(change(&mut cx), 3);
    change_config("", &mut cx);
    assert_eq!(font_size(&mut cx), 15.);
    // A file with a problem keeps the last good settings and the change.
    change_config("[font]\nsize = 500", &mut cx);
    assert_eq!(change(&mut cx), 3);
}

#[gpui::test]
fn the_change_applies_to_every_window(cx: &mut TestAppContext) {
    let (first, mut first_cx) = open(&testing::folder("two-windows-a"), cx);
    let (second, mut second_cx) = open(&testing::folder("two-windows-b"), cx);
    let before = (
        text_size(&first, &mut first_cx),
        text_size(&second, &mut second_cx),
    );
    press("cmd-=", &mut second_cx);
    press("cmd-=", &mut second_cx);
    first_cx.run_until_parked();
    let after = (
        text_size(&first, &mut first_cx),
        text_size(&second, &mut second_cx),
    );
    assert!(after.0.0 < before.0.0, "{before:?} {after:?}");
    assert!(after.1.0 < before.1.0, "{before:?} {after:?}");
    assert_eq!(font_size(&mut first_cx), 14.);
}

#[gpui::test]
fn a_larger_font_gives_a_terminal_fewer_columns_and_rows_and_its_shell_the_new_size(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("stty"), cx);
    let id = focused(&window, &mut cx);
    let rect_before = window
        .read_with(&cx, |this, _| this.arrangement().grid().terminals().next())
        .unwrap();
    let (columns, rows) = text_size(&window, &mut cx);

    for _ in 0..6 {
        press("cmd-=", &mut cx);
    }
    let (new_columns, new_rows) = text_size(&window, &mut cx);
    assert!(new_columns < columns && new_rows < rows);
    let rect_after = window
        .read_with(&cx, |this, _| this.arrangement().grid().terminals().next())
        .unwrap();
    assert_eq!(rect_before, rect_after);

    type_line("stty size", &mut cx);
    let expected = format!("{new_rows} {new_columns}");
    wait_for("the shell reports the new size", &mut cx, |cx| {
        screen_text(&window, id, cx).contains(&expected)
    });
}

#[gpui::test]
fn at_72_pixels_the_toolbar_and_the_title_row_hold_their_text(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("clipping"), cx);
    // The sidebar is 1560 wide at 72 pixels, and the toolbar hides the "Commands" label in a
    // window without room for it.
    cx.simulate_resize(size(px(3000.), px(1500.)));
    change_config("[font]\nsize = 72", &mut cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let toolbar = cx.update(|_, cx| look::toolbar_height(cx));
    assert_eq!(toolbar, 240.);
    let label = cx.debug_bounds("commands-label").unwrap();
    assert!(
        f32::from(label.bottom()) <= toolbar && f32::from(label.top()) >= 0.,
        "{label:?} in a toolbar {toolbar} high"
    );
    let header = cx.update(|_, cx| look::scaled(look::HEADER_HEIGHT, cx));
    assert_eq!(header, 180.);
}

#[gpui::test]
fn the_toolbar_stays_40_pixels_or_more_at_a_small_font(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("small"), cx);
    change_config("[font]\nsize = 6", &mut cx);
    assert_eq!(cx.update(|_, cx| look::toolbar_height(cx)), 40.);
    assert_eq!(
        cx.update(|_, cx| look::scaled(look::HEADER_HEIGHT, cx)),
        15.
    );
}
