//! Zooming the focused terminal with its key, and the changes that end the zoom.

use alacritty_terminal::grid::Dimensions;
use gpui::TestAppContext;

use super::*;

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys(keys));
    cx.run_until_parked();
}

fn zoomed(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<TerminalId> {
    window
        .read_with(cx, |this, _| this.arrangement().zoomed())
        .unwrap()
}

/// The columns and rows of text that terminal `id` has.
fn text_size(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> (usize, usize) {
    read_term(window, id, cx, |term| (term.columns(), term.screen_lines()))
}

#[gpui::test]
fn cmd_shift_enter_fills_the_grid_with_the_focused_terminal_and_brings_the_grid_back(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("zoom"), cx);
    let first = focused(&window, &mut cx);
    press("cmd-d", &mut cx);
    let second = focused(&window, &mut cx);
    let before = rects(&window, &mut cx);
    let half = text_size(&window, second, &mut cx);
    let first_size = text_size(&window, first, &mut cx);

    press("cmd-shift-enter", &mut cx);
    assert_eq!(zoomed(&window, &mut cx), Some(second));
    assert_eq!(rects(&window, &mut cx), before);
    let whole = text_size(&window, second, &mut cx);
    assert!(whole.0 > half.0, "{whole:?} is wider than {half:?}");
    assert_eq!(text_size(&window, first, &mut cx), first_size);
    assert!(has_keyboard(&window, second, &mut cx));

    type_line("stty size", &mut cx);
    let expected = format!("{} {}", whole.1, whole.0);
    wait_for("the shell reports the zoomed size", &mut cx, |cx| {
        screen_text(&window, second, cx).contains(&expected)
    });

    press("cmd-shift-enter", &mut cx);
    assert_eq!(zoomed(&window, &mut cx), None);
    assert_eq!(rects(&window, &mut cx), before);
    assert_eq!(text_size(&window, second, &mut cx), half);
}

#[gpui::test]
fn a_new_terminal_while_zoomed_ends_the_zoom_and_splits_the_zoomed_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("zoom-split"), cx);
    press("cmd-d", &mut cx);
    let second = focused(&window, &mut cx);
    let second_rect = rects(&window, &mut cx)
        .into_iter()
        .find(|(id, _)| *id == second)
        .unwrap()
        .1;

    press("cmd-shift-enter cmd-t", &mut cx);
    assert_eq!(zoomed(&window, &mut cx), None);
    let after = rects(&window, &mut cx);
    assert_eq!(after.len(), 3);
    let third = focused(&window, &mut cx);
    let halves: Vec<Rect> = after
        .into_iter()
        .filter(|(id, _)| *id == second || *id == third)
        .map(|(_, rect)| rect)
        .collect();
    assert_eq!(
        halves
            .iter()
            .map(|rect| rect.width * rect.height)
            .sum::<u16>(),
        second_rect.width * second_rect.height
    );
}

#[gpui::test]
fn the_palette_over_a_zoomed_terminal_keeps_the_zoom(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("zoom-palette"), cx);
    press("cmd-d cmd-shift-enter", &mut cx);
    let zoomed_id = zoomed(&window, &mut cx);
    assert!(zoomed_id.is_some());
    press("cmd-shift-p escape", &mut cx);
    assert_eq!(zoomed(&window, &mut cx), zoomed_id);
}

#[gpui::test]
fn a_terminal_behind_the_zoom_whose_shell_exits_keeps_the_zoom(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("zoom-exit"), cx);
    let first = focused(&window, &mut cx);
    press("cmd-d cmd-shift-enter", &mut cx);
    let second = focused(&window, &mut cx);

    exit_shell(&window, first, &mut cx);
    wait_for("the terminal behind the zoom closes", &mut cx, |cx| {
        rects(&window, cx).len() == 1
    });
    assert_eq!(zoomed(&window, &mut cx), Some(second));
    assert!(has_keyboard(&window, second, &mut cx));
}

#[gpui::test]
fn focus_left_from_a_zoomed_terminal_focuses_its_neighbour_and_ends_the_zoom(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("zoom-focus-left"), cx);
    let first = focused(&window, &mut cx);
    press("cmd-d cmd-shift-enter cmd-alt-left", &mut cx);
    assert_eq!(zoomed(&window, &mut cx), None);
    assert_eq!(focused(&window, &mut cx), first);
    assert!(!sidebar_has_keyboard(&window, &mut cx));
}
