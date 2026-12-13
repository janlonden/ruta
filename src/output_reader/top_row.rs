//! The top row of a screen with empty rows under the cursor, which a resize keeps on the
//! screen. alacritty's reflow keeps the cursor on its row instead, so a narrower terminal
//! moves its first rows into the scrollback and a wider or taller one shows rows of the
//! scrollback above them. This module is in the pure core.

use std::cmp::Ordering;
use std::mem;
use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::Line;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};

/// Where the screen's top row sits in the lines of a terminal before a resize, counted from the
/// cursor, because the reflow keeps the order of the lines and wraps each one again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TopRow {
    /// How many lines start between the top row and the cursor, the cursor's row included.
    starts_below: usize,
    /// How many character cells of the top row's line lie above the top row.
    cells_above: usize,
}

/// The top row of `term`'s screen, when the screen has empty rows under the cursor. A full
/// screen has none, and keeps its last rows through a resize, as in alacritty. A program on the
/// alternate screen draws it again after a resize, and alacritty doesn't reflow it.
pub(super) fn before<L: EventListener>(term: &Term<L>) -> Option<TopRow> {
    if term.mode().contains(TermMode::ALT_SCREEN) || empty_rows_under_cursor(term.grid()) == 0 {
        return None;
    }
    let grid = term.grid();
    let cursor = grid.cursor.point.line;
    let starts_below = (1..=cursor.0)
        .filter(|&line| starts_line(grid, Line(line)))
        .count();
    let rows_above = -line_start(grid, Line(0)).0 as usize;
    Some(TopRow {
        starts_below,
        cells_above: rows_above * grid.columns(),
    })
}

/// Moves `term`'s screen after a resize so that `top` is its top row again, as far as the
/// empty rows under the cursor and the rows of the scrollback allow.
// A step of a resize is a hot path, so the terminal changes in place.
pub(super) fn keep<L: EventListener>(term: &mut Term<L>, top: TopRow) {
    let grid = term.grid();
    let cursor = grid.cursor.point.line;
    let start = (0..top.starts_below).fold(line_start(grid, cursor), |start, _| {
        if start <= grid.topmost_line() {
            start
        } else {
            line_start(grid, start - 1)
        }
    });
    let rows_above = (top.cells_above / grid.columns()) as i32;
    let row = (start + rows_above).0;
    match row.cmp(&0) {
        Ordering::Less => {
            let rows = (-row as usize)
                .min(empty_rows_under_cursor(grid))
                .min(grid.history_size());
            screen_down(term, rows);
        }
        Ordering::Equal => {}
        Ordering::Greater => screen_up(term, row.min(cursor.0) as usize),
    }
}

/// How many rows at the bottom of the screen, under the cursor's row, hold nothing.
fn empty_rows_under_cursor(grid: &Grid<Cell>) -> usize {
    let cursor = grid.cursor.point.line;
    (cursor.0 + 1..grid.screen_lines() as i32)
        .rev()
        .take_while(|&line| grid[Line(line)].is_clear())
        .count()
}

/// Whether a line starts at `line`: the first line of the scrollback, or the row under one
/// that doesn't wrap.
fn starts_line(grid: &Grid<Cell>, line: Line) -> bool {
    line <= grid.topmost_line()
        || !grid[line - 1_i32][grid.last_column()]
            .flags
            .contains(Flags::WRAPLINE)
}

/// The row where the line that holds `line` starts.
fn line_start(grid: &Grid<Cell>, line: Line) -> Line {
    let topmost = grid.topmost_line();
    (topmost.0..=line.0)
        .rev()
        .map(Line)
        .find(|&row| starts_line(grid, row))
        .unwrap_or(topmost)
}

/// Moves the screen down by `rows`: they come back from the scrollback at the top, and as many
/// empty rows under the cursor go.
fn screen_down<L: EventListener>(term: &mut Term<L>, rows: usize) {
    if rows == 0 {
        return;
    }
    // alacritty has no call that takes rows back from the scrollback. A taller grid takes them
    // at the top and moves the cursor down with them, and a shorter grid whose cursor still
    // fits drops rows at the bottom (`docs/facts.md`, alacritty_terminal).
    let (lines, columns) = (term.screen_lines(), term.columns());
    rotate_selection(term, -(rows as i32));
    let grid = term.grid_mut();
    grid.resize(true, lines + rows, columns);
    grid.resize(true, lines, columns);
}

/// Moves the screen up by `rows`: the top ones go into the scrollback, the cursor moves up with
/// its row, and as many empty rows come in at the bottom.
fn screen_up<L: EventListener>(term: &mut Term<L>, rows: usize) {
    if rows == 0 {
        return;
    }
    let screen: Range<Line> = Line(0)..Line(term.screen_lines() as i32);
    rotate_selection(term, rows as i32);
    let grid = term.grid_mut();
    // The rows that come in are empty, not in the colors of the cursor's template.
    let template = mem::take(&mut grid.cursor.template);
    grid.scroll_up(&screen, rows);
    grid.cursor.template = template;
    grid.cursor.point.line = (grid.cursor.point.line - rows).max(Line(0));
    grid.saved_cursor.point.line = (grid.saved_cursor.point.line - rows).max(Line(0));
}

/// Moves the selection with the rows of the screen, up for a positive `delta`, as alacritty
/// moves it when the screen scrolls.
fn rotate_selection<L: EventListener>(term: &mut Term<L>, delta: i32) {
    let screen = Line(0)..Line(term.screen_lines() as i32);
    let selection = term.selection.take();
    term.selection = selection.and_then(|selection| selection.rotate(&*term, &screen, delta));
}
