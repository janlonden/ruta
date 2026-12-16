//! The top row of a screen with empty rows at its bottom, which a resize keeps on the screen.
//! alacritty's reflow keeps the cursor on its row instead, so a narrower terminal moves its
//! first rows into the scrollback and a wider or taller one shows rows of the scrollback above
//! them. This module is in the pure core.

use std::mem;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid, GridCell, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};

use crate::terminal_size::Size;

/// A place in the lines of a terminal, counted up from the last row in use, because the reflow
/// keeps the order of the lines and wraps each one again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// How many lines start between the place's row and the last row in use, which is included.
    starts_below: usize,
    /// How many character cells of the place's line lie before it, without the spacers that
    /// fill a row whose last column has no room for a wide character.
    cells_before: usize,
}

impl Place {
    /// The place of the cell before this one in its line.
    fn cell_before(self) -> Option<Place> {
        Some(Place {
            cells_before: self.cells_before.checked_sub(1)?,
            ..self
        })
    }
}

/// Where the cursor is that a program saved, as with `ESC 7`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SavedCursor {
    InUse(Place),
    /// This many rows under the last row in use, which holds no text and keeps its distance.
    Below(usize),
}

/// What a reflow keeps in place on a screen with empty rows at its bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kept {
    /// How many empty rows lie under the last row in use.
    empty_rows: usize,
    top: Place,
    cursor: Place,
    /// What the cell before the cursor held, when it is a blank that the reflow would drop.
    blank_before_cursor: Option<char>,
    saved_cursor: SavedCursor,
    /// The first row that the view shows, when it is scrolled back.
    view: Option<Place>,
}

/// Resizes the shown screen of `term` to `size` with `reflow`, alacritty's resize, and keeps
/// its top row when it has empty rows at its bottom, under the cursor. A full screen has none,
/// and keeps its last rows, as in alacritty.
// A step of a resize is a hot path, so the terminal changes in place. The lines change before
// the columns, as in alacritty, because a shorter screen can drop rows with text under the
// cursor, and the places of a reflow are counted from the last row in use.
pub(super) fn resize<L: EventListener>(
    term: &mut Term<L>,
    size: Size,
    reflow: impl Fn(&mut Term<L>, Size),
) {
    let lines_only = Size {
        columns: term.columns() as u16,
        ..size
    };
    let (history, offset) = (term.history_size(), term.grid().display_offset());
    let has_room = empty_rows(term.grid()) > 0;
    reflow(term, lines_only);
    if has_room && term.history_size() < history {
        let rows = history - term.history_size();
        screen_up(term.grid_mut(), rows);
        scroll_to(term.grid_mut(), offset);
        rotate_selection(term, rows as i32);
    }

    if term.columns() == size.columns() {
        return;
    }
    let kept = prepare(term.grid_mut());
    reflow(term, size);
    if let Some(kept) = kept {
        let up = keep(term.grid_mut(), kept);
        rotate_selection(term, up);
    }
}

/// The character that stands in for a blank during a reflow. No frame shows it.
const STAND_IN: char = '.';

/// Prepares `grid` for a reflow and returns what the reflow keeps, when its screen has empty rows
/// at its bottom. It ends the line of the last row in use there, and parks the cursor on the
/// screen's last row, which is empty.
// alacritty's reflow keeps the cursor's row in place, stops it at the screen's first row and
// leaves an empty row in a line that it takes the cursor out of (`docs/facts.md`,
// alacritty_terminal). On the last row the cursor changes nothing above it.
fn prepare(grid: &mut Grid<Cell>) -> Option<Kept> {
    let empty_rows = empty_rows(grid);
    if empty_rows == 0 {
        return None;
    }
    let bottom = grid.bottommost_line();
    let last = bottom - empty_rows;
    // alacritty joins the row after a wrap, or after the spacer of a wide character that wraps,
    // to the line, and the row here is an empty one. An earlier resize can leave such a mark
    // before the last column. The places count the cells without the marks.
    for cell in &mut grid[last] {
        cell.flags
            .remove(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER);
    }
    let offset = grid.display_offset() as i32;
    let start_of = |line| place(grid, last, Point::new(Line(line), Column(0)));
    let saved = &grid.saved_cursor;
    let saved_cursor = if saved.point.line > last {
        SavedCursor::Below((saved.point.line - last).0 as usize)
    } else {
        SavedCursor::InUse(cursor_place(
            grid,
            last,
            saved.point,
            saved.input_needs_wrap,
        ))
    };
    let mut kept = Kept {
        empty_rows,
        top: start_of(0),
        cursor: cursor_place(grid, last, grid.cursor.point, grid.cursor.input_needs_wrap),
        blank_before_cursor: None,
        saved_cursor,
        view: (offset > 0).then(|| start_of(-offset)),
    };
    // The reflow drops the blanks at the end of a line. A character in the last one before the
    // cursor makes it wrap them, as alacritty does for a cursor that isn't parked.
    if let Some(before) = kept.cursor.cell_before() {
        let (before, _) = point(grid, last, before);
        let cell = &mut grid[before];
        if cell.is_empty() {
            kept.blank_before_cursor = Some(mem::replace(&mut cell.c, STAND_IN));
        }
    }
    grid.cursor.point = Point::new(bottom, Column(0));
    grid.cursor.input_needs_wrap = false;
    Some(kept)
}

/// Moves the screen of `grid` after a reflow with a parked cursor so that its top row is the one
/// of `kept` again, as far as the empty rows at the bottom and the rows of the scrollback allow,
/// and puts the cursor back. Returns how many rows the screen's text moved up, below 0 for down.
fn keep(grid: &mut Grid<Cell>, kept: Kept) -> i32 {
    let last = grid.cursor.point.line - kept.empty_rows;
    let top = point(grid, last, kept.top).0.line;
    let view = kept.view.map(|view| point(grid, last, view).0.line);
    let (cursor, waits) = point(grid, last, kept.cursor);
    if let Some((blank, before)) = kept.blank_before_cursor.zip(kept.cursor.cell_before()) {
        let (before, _) = point(grid, last, before);
        grid[before].c = blank;
    }
    let (saved, saved_waits) = match kept.saved_cursor {
        SavedCursor::InUse(place) => point(grid, last, place),
        // The reflow has kept its column on the screen.
        SavedCursor::Below(rows) => (
            Point::new(last + rows, grid.saved_cursor.point.column),
            grid.saved_cursor.input_needs_wrap,
        ),
    };
    let cursor_after = |up: i32| Point::new((cursor.line - up).max(Line(0)), cursor.column);
    grid.cursor.point = cursor_after(0);
    let up = if top < 0 {
        let empty_rows = (grid.bottommost_line() - last).0 as usize;
        let rows = (-top.0 as usize).min(empty_rows).min(grid.history_size());
        screen_down(grid, rows);
        -(rows as i32)
    } else {
        screen_up(grid, top.0 as usize);
        top.0
    };
    grid.cursor.point = cursor_after(up);
    grid.cursor.input_needs_wrap = waits;
    let saved_row = (saved.line - up).max(Line(0)).min(grid.bottommost_line());
    grid.saved_cursor.point = Point::new(saved_row, saved.column);
    grid.saved_cursor.input_needs_wrap = saved_waits;
    if let Some(view) = view {
        scroll_to(grid, (up - view.0).max(0) as usize);
    }
    up
}

/// Scrolls the view of `grid` back by `offset` rows from the screen.
fn scroll_to(grid: &mut Grid<Cell>, offset: usize) {
    let delta = offset as i32 - grid.display_offset() as i32;
    grid.scroll_display(Scroll::Delta(delta));
}

/// Moves the selection with the rows of the screen, up for a positive `rows`, as alacritty
/// moves it when the screen scrolls.
fn rotate_selection<L: EventListener>(term: &mut Term<L>, rows: i32) {
    let screen = Line(0)..Line(term.screen_lines() as i32);
    let selection = term.selection.take();
    term.selection = selection.and_then(|selection| selection.rotate(&*term, &screen, rows));
}

/// How many rows at the bottom of the screen, under the cursor's row, hold nothing.
fn empty_rows(grid: &Grid<Cell>) -> usize {
    let cursor = grid.cursor.point.line;
    (cursor.0 + 1..grid.screen_lines() as i32)
        .rev()
        .take_while(|&line| grid[Line(line)].is_clear())
        .count()
}

/// The place of `point` in the lines of `grid`, whose last row in use is `last`.
fn place(grid: &Grid<Cell>, last: Line, point: Point) -> Place {
    let start = line_start(grid, point.line);
    let rows_before: usize = (start.0..point.line.0)
        .map(|line| text_columns(grid, Line(line)).count())
        .sum();
    let cells_in_row = text_columns(grid, point.line)
        .take_while(|&column| column < point.column)
        .count();
    Place {
        starts_below: (point.line.0 + 1..=last.0)
            .filter(|&line| starts_line(grid, Line(line)))
            .count(),
        cells_before: rows_before + cells_in_row,
    }
}

/// The place of a cursor at `point`, which is after the cell there when it `waits` at the right
/// edge.
fn cursor_place(grid: &Grid<Cell>, last: Line, point: Point, waits: bool) -> Place {
    let place = place(grid, last, point);
    Place {
        cells_before: place.cells_before + usize::from(waits),
        ..place
    }
}

/// Where `place` is in `grid`, whose last row in use is `last` and which may have other columns
/// than the grid that `place` was taken from, and whether it lies past the last column there, as
/// a cursor that waits at the right edge.
fn point(grid: &Grid<Cell>, last: Line, place: Place) -> (Point, bool) {
    let start = (0..place.starts_below).fold(line_start(grid, last), |start, _| {
        if start <= grid.topmost_line() {
            start
        } else {
            line_start(grid, start - 1)
        }
    });
    let (mut row, mut cells) = (start, place.cells_before);
    loop {
        if let Some(column) = text_columns(grid, row).nth(cells) {
            return (Point::new(row, column), false);
        }
        if row >= last || starts_line(grid, row + 1) {
            return (Point::new(row, grid.last_column()), true);
        }
        cells -= text_columns(grid, row).count();
        row += 1;
    }
}

/// The columns of the row `line` without the spacer that fills the last one when a wide
/// character has no room there.
fn text_columns(grid: &Grid<Cell>, line: Line) -> impl Iterator<Item = Column> {
    let row = &grid[line];
    (0..grid.columns())
        .map(Column)
        .filter(|&column| !row[column].flags.contains(Flags::LEADING_WIDE_CHAR_SPACER))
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
