//! The wheel in the command palette and the file search, from `docs/design.md`, sections
//! "Command palette" and "Find a file". The palette shows the scope Commands, whose rows are
//! today's palette's.

use gpui::{Modifiers, Point, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, point};

use super::markdown::{open_rendered, scrolled};
use super::mouse::{display_offset, print_numbers};
use super::*;
use crate::list::{Scroll, VISIBLE_ROWS};
use crate::look::{self, PALETTE_ROW_HEIGHT};
use crate::palette::Target;

/// The palette's rows that show, and the position of its selected entry.
fn palette_rows(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> (Range<usize>, usize) {
    window
        .read_with(cx, |this, cx| {
            let palette = this.palette().unwrap().read(cx).palette();
            (palette.shown(), palette.selected_index())
        })
        .unwrap()
}

/// The rows that show when `first` is the first of them and the list is long enough.
fn rows_from(first: usize) -> Range<usize> {
    first..first + VISIBLE_ROWS
}

/// The debug selector of the palette's row at `index`.
fn palette_row(index: usize) -> &'static str {
    Box::leak(format!("palette-row-{index}").into())
}

/// Turns the wheel over the element that `selector` names by `delta`, which is positive
/// toward the top, as GPUI gives it.
fn wheel(selector: &'static str, delta: ScrollDelta, cx: &mut VisualTestContext) {
    let over = bounds(selector, cx).center();
    wheel_at(over, delta, cx);
}

/// Turns the wheel at `position` by `delta`, as `wheel` does.
fn wheel_at(position: Point<Pixels>, delta: ScrollDelta, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position,
        delta,
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
    cx.run_until_parked();
}

/// Turns a mouse wheel over the palette by `rows` lines, down for a positive number.
fn wheel_palette(rows: f32, window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    let (shown, _) = palette_rows(window, cx);
    wheel(
        palette_row(shown.start),
        ScrollDelta::Lines(point(0., -rows)),
        cx,
    );
}

/// The keys that open the palette on the scope Commands.
const COMMANDS: &str = "cmd-shift-p tab tab";

fn open_palette(cx: &mut TestAppContext) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-wheel"), cx);
    cx.simulate_keystrokes(&crate::test_keys(COMMANDS));
    assert!(palette_is_open(&window, &mut cx));
    (window, cx)
}

#[gpui::test]
fn the_wheel_scrolls_the_palette_and_stops_at_both_ends(cx: &mut TestAppContext) {
    let (window, mut cx) = open_palette(cx);
    let count = window
        .read_with(&cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().matches().len()
        })
        .unwrap();
    assert!(count > VISIBLE_ROWS + 3);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(0), 0));

    wheel_palette(3., &window, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(3), 0));
    assert!(cx.debug_bounds("palette-row-14").is_some());
    assert!(cx.debug_bounds("palette-row-0").is_none());

    wheel_palette(1000., &window, &mut cx);
    assert_eq!(
        palette_rows(&window, &mut cx),
        (rows_from(count - VISIBLE_ROWS), 0)
    );
    wheel_palette(-1000., &window, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(0), 0));
}

#[gpui::test]
fn an_arrow_key_after_a_scroll_moves_the_selection_from_its_entry_and_shows_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_palette(cx);
    wheel_palette(5., &window, &mut cx);
    cx.simulate_keystrokes("down");
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(1), 1));
}

#[gpui::test]
fn a_query_after_a_scroll_shows_the_best_match_at_the_top_selected(cx: &mut TestAppContext) {
    let (window, mut cx) = open_palette(cx);
    wheel_palette(5., &window, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(5), 0));
    cx.simulate_input("focus");
    cx.run_until_parked();
    assert_eq!(palette_rows(&window, &mut cx), (0..4, 0));
}

#[gpui::test]
fn a_slow_swipe_of_a_trackpad_scrolls_the_palette(cx: &mut TestAppContext) {
    let (window, mut cx) = open_palette(cx);
    let row = window
        .read_with(&cx, |_, cx| look::scaled(PALETTE_ROW_HEIGHT, cx))
        .unwrap();
    let half_a_row = ScrollDelta::Pixels(point(px(0.), px(-row / 2.)));
    wheel("palette-row-0", half_a_row, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(0), 0));
    wheel("palette-row-0", half_a_row, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(1), 0));
}

#[gpui::test]
fn a_click_on_a_row_that_the_wheel_brought_into_view_runs_its_entry(cx: &mut TestAppContext) {
    let (window, mut cx) = open_palette(cx);
    let index = window
        .read_with(&cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .matches()
                .iter()
                .position(|entry| entry.target == Target::Command(Command::ToggleSidebar))
                .unwrap()
        })
        .unwrap();
    assert!(index >= VISIBLE_ROWS);
    wheel_palette(index as f32, &window, &mut cx);
    let (shown, selected) = palette_rows(&window, &mut cx);
    assert!(shown.contains(&index));
    assert_eq!(selected, 0);

    click(palette_row(index), 1, &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert!(
        window
            .read_with(&cx, |this, cx| this.sidebar_state(cx).shown)
            .unwrap()
    );
}

#[gpui::test]
fn the_wheel_over_the_palette_does_not_scroll_the_terminal_under_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-wheel-terminal"), cx);
    let id = focused(&window, &mut cx);
    print_numbers(&window, id, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys(COMMANDS));
    wheel_palette(5., &window, &mut cx);
    let over = bounds(palette_row(5), &mut cx).center();
    let up = ScrollDelta::Lines(point(0., 3.));
    wheel_at(over, up, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(2), 0));
    assert_eq!(display_offset(&window, id, &mut cx), 0);

    // Without the palette, the same turn of the wheel scrolls the terminal back.
    cx.simulate_keystrokes("escape");
    assert!(!palette_is_open(&window, &mut cx));
    wheel_at(over, up, &mut cx);
    assert_eq!(display_offset(&window, id, &mut cx), 3);
}

#[gpui::test]
fn the_wheel_over_the_palette_does_not_scroll_the_preview_under_it(cx: &mut TestAppContext) {
    let text = "A paragraph.\n\n".repeat(300);
    let repo = testing::repo("palette-wheel-preview", &[("long.md", &text)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["long.md"], &mut cx);
    cx.simulate_keystrokes(&crate::test_keys(COMMANDS));
    // A row under the top of the preview's text, which starts under its header.
    let over = bounds(palette_row(5), &mut cx).center();
    let down = ScrollDelta::Lines(point(0., -3.));
    wheel_at(over, down, &mut cx);
    assert_eq!(palette_rows(&window, &mut cx), (rows_from(3), 0));
    assert_eq!(scrolled(&window, &mut cx).offset, 0.);

    // Without the palette, the same turn of the wheel scrolls the preview.
    cx.simulate_keystrokes("escape");
    assert!(!palette_is_open(&window, &mut cx));
    wheel_at(over, down, &mut cx);
    assert!(scrolled(&window, &mut cx).offset > 0.);
}

#[gpui::test]
fn the_wheel_scrolls_the_file_search(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..20).map(|n| format!("f{n:02}.txt")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x\n")).collect();
    let repo = testing::repo("file-search-wheel", &files);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    let rows = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                let search = this.file_search().unwrap().read(cx).search();
                (
                    search.matches().len(),
                    search.shown(),
                    search.selected_index(),
                )
            })
            .unwrap()
    };
    wait_for("the search lists the files", &mut cx, |cx| rows(cx).0 == 20);
    assert_eq!(rows(&mut cx), (20, rows_from(0), Some(0)));

    wheel(
        "file-search-row-0",
        ScrollDelta::Lines(point(0., -3.)),
        &mut cx,
    );
    assert_eq!(rows(&mut cx), (20, rows_from(3), Some(0)));
    wheel(
        "file-search-row-3",
        ScrollDelta::Lines(point(0., -100.)),
        &mut cx,
    );
    let last_rows = rows_from(20 - VISIBLE_ROWS);
    assert_eq!(rows(&mut cx), (20, last_rows.clone(), Some(0)));
    cx.simulate_keystrokes("up");
    assert_eq!(rows(&mut cx), (20, last_rows, Some(19)));
}
