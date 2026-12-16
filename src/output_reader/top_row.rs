//! The top row of a screen with empty rows at its bottom, which a resize keeps on the screen.
//! alacritty's reflow keeps the cursor on its row instead, so a narrower terminal moves its
//! first rows into the scrollback and a wider or taller one shows rows of the scrollback above
//! them. This module is in the pure core.

use std::mem;

use alacritty_terminal::grid::{Dimensions, Grid, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};

/// A place in the lines of a terminal, counted up from the last row in use, because the reflow
/// keeps the order of the lines and wraps each one again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// How many lines start between the place's row and the last row in use, which is included.
    starts_below: usize,
    /// How many character cells of the place's line lie before it.
    cells_before: usize,
}

/// What a resize keeps in place on a screen with empty rows at its bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Kept {
    top: Place,
    cursor: Place,
    /// The first row that the view shows, when it is scrolled back.
    view: Option<Place>,
}

/// What a resize of `grid` keeps, when its screen has empty rows at its bottom, under the
/// cursor. A full screen has none, and keeps its last rows through a resize, as in alacritty.
pub(super) fn before(grid: &Grid<Cell>) -> Option<Kept> {
    if empty_rows(grid) == 0 {
        return None;
    }
    let offset = grid.display_offset() as i32;
    let start_of = |line| place(grid, Point::new(Line(line), Column(0)));
    Some(Kept {
        top: start_of(0),
        cursor: place(grid, grid.cursor.point),
        view: (offset > 0).then(|| start_of(-offset)),
    })
}

/// Moves the screen of `grid` after a resize so that its top row is the one of `kept` again, as
/// far as the empty rows at the bottom and the rows of the scrollback allow. Returns how many
/// rows the screen's text moved up, below 0 for down.
// A step of a resize is a hot path, so the grid changes in place.
pub(super) fn keep(grid: &mut Grid<Cell>, kept: Kept) -> i32 {
    let top = point(grid, kept.top).line.0;
    let cursor = point(grid, kept.cursor);
    let view = kept.view.map(|view| point(grid, view).line);
    let up = if top < 0 {
        let rows = (-top as usize)
            .min(empty_rows(grid))
            .min(grid.history_size());
        screen_down(grid, rows);
        -(rows as i32)
    } else {
        let rows = top.min(grid.cursor.point.line.0);
        screen_up(grid, rows as usize);
        rows
    };
    // alacritty stops the cursor at the screen's first row when the wraps of the lines under it
    // push its own line into the scrollback.
    if cursor.line < 0 && cursor.line - up >= 0 {
        grid.cursor.point = Point::new(cursor.line - up, cursor.column);
        grid.cursor.input_needs_wrap = false;
    }
    if let Some(view) = view {
        let offset = (up - view.0).max(0);
        grid.scroll_display(Scroll::Delta(offset - grid.display_offset() as i32));
    }
    up
}

/// How many rows at the bottom of the screen, under the cursor's row, hold nothing.
fn empty_rows(grid: &Grid<Cell>) -> usize {
    let cursor = grid.cursor.point.line;
    (cursor.0 + 1..grid.screen_lines() as i32)
        .rev()
        .take_while(|&line| grid[Line(line)].is_clear())
        .count()
}

/// The last row with text, or the cursor's row when that is lower.
fn last_row_in_use(grid: &Grid<Cell>) -> Line {
    grid.bottommost_line() - empty_rows(grid)
}

/// The place of `point` in the lines of `grid`.
fn place(grid: &Grid<Cell>, point: Point) -> Place {
    let rows_before = (point.line - line_start(grid, point.line)).0 as usize;
    Place {
        starts_below: (point.line.0 + 1..=last_row_in_use(grid).0)
            .filter(|&line| starts_line(grid, Line(line)))
            .count(),
        cells_before: rows_before * grid.columns() + point.column.0,
    }
}

/// Where `place` is in `grid`, which may have other columns than the grid it was taken from.
fn point(grid: &Grid<Cell>, place: Place) -> Point {
    let last = last_row_in_use(grid);
    let start = (0..place.starts_below).fold(line_start(grid, last), |start, _| {
        if start <= grid.topmost_line() {
            start
        } else {
            line_start(grid, start - 1)
        }
    });
    let row = start + (place.cells_before / grid.columns());
    Point::new(row, Column(place.cells_before % grid.columns()))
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
/// empty rows at the bottom go.
fn screen_down(grid: &mut Grid<Cell>, rows: usize) {
    if rows == 0 {
        return;
    }
    // alacritty has no call that takes rows back from the scrollback. A taller grid takes them
    // at the top and moves the cursor down with them, and a shorter grid whose cursor still
    // fits drops rows at the bottom (`docs/facts.md`, alacritty_terminal).
    let (lines, columns) = (grid.screen_lines(), grid.columns());
    grid.resize(true, lines + rows, columns);
    grid.resize(true, lines, columns);
}

/// Moves the screen up by `rows`: the top ones go into the scrollback, the cursor moves up with
/// its row, and as many empty rows come in at the bottom.
fn screen_up(grid: &mut Grid<Cell>, rows: usize) {
    if rows == 0 {
        return;
    }
    let screen = Line(0)..Line(grid.screen_lines() as i32);
    // The rows that come in are empty, not in the colors of the cursor's template.
    let template = mem::take(&mut grid.cursor.template);
    grid.scroll_up(&screen, rows);
    grid.cursor.template = template;
    grid.cursor.point.line = (grid.cursor.point.line - rows).max(Line(0));
    grid.saved_cursor.point.line = (grid.saved_cursor.point.line - rows).max(Line(0));
}
