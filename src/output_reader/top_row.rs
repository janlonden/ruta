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

/// A place in the lines of a terminal, counted up from the last row in use and back from the
/// end of the text in its line. The reflow keeps the order of the lines and of the text in
/// each, and drops only the oldest rows, when the scrollback is full.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// How many lines start between the place's row and the last row in use, which is included.
    starts_below: usize,
    /// How many character cells lie from the place to the end of its line's text, without the
    /// spacers that fill a row whose last column has no room for a wide character. Below 0 for
    /// a place in the blanks after the text.
    cells_to_end: isize,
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
    /// The cell before the cursor and what it held, when it is a blank that the reflow would
    /// drop.
    blank_before_cursor: Option<(Place, char)>,
    saved_cursor: SavedCursor,
    /// The first row that the view shows, when it is scrolled back.
    view: Option<Place>,
}

/// Resizes the shown screen of `term` to `size` with `reflow`, alacritty's resize, and keeps
/// its top row when it has empty rows at its bottom, under the cursor. A full screen has none,
/// and keeps its last rows, as in alacritty.
// A step of a resize is a hot path, so the terminal changes in place. The lines and the columns
// change one after the other, because a shorter screen can drop rows with text under the cursor,
// and the places of a reflow are counted from the last row in use. alacritty changes the lines
// first. A wider screen needs fewer rows for its text, so one with empty rows that gets
// shorter too changes its columns first, before fewer lines make it scroll.
pub(super) fn resize<L: EventListener>(
    term: &mut Term<L>,
    size: Size,
    reflow: impl Fn(&mut Term<L>, Size),
) {
    let is_shorter_and_wider =
        size.screen_lines() < term.screen_lines() && size.columns() > term.columns();
    if is_shorter_and_wider && empty_rows(term.grid()) > 0 {
        resize_columns(term, size, &reflow);
        resize_lines(term, size, &reflow);
    } else {
        resize_lines(term, size, &reflow);
        resize_columns(term, size, &reflow);
    }
}

/// Gives the screen of `term` the lines of `size`.
fn resize_lines<L: EventListener>(
    term: &mut Term<L>,
    size: Size,
    reflow: impl Fn(&mut Term<L>, Size),
) {
    let columns = term.columns() as u16;
    let (history, offset) = (term.history_size(), term.grid().display_offset());
    let has_room = empty_rows(term.grid()) > 0;
    reflow(term, Size { columns, ..size });
    if has_room && term.history_size() < history {
        let rows = history - term.history_size();
        screen_up(term.grid_mut(), rows);
        scroll_to(term.grid_mut(), offset);
        rotate_selection(term, rows as i32);
    }
}

/// Gives the screen of `term` the columns of `size`.
fn resize_columns<L: EventListener>(
    term: &mut Term<L>,
    size: Size,
    reflow: impl Fn(&mut Term<L>, Size),
) {
    if term.columns() == size.columns() {
        return;
    }
    let lines = term.screen_lines() as u16;
    let kept = prepare(term.grid_mut());
    reflow(term, Size { lines, ..size });
    if let Some(kept) = kept {
        let up = keep(term.grid_mut(), kept);
        rotate_selection(term, up);
    }
}

/// The marks that make alacritty join the row under a row to its line in a reflow: a wrap, and
/// the spacer of a wide character that wraps.
const JOINS: Flags = Flags::WRAPLINE.union(Flags::LEADING_WIDE_CHAR_SPACER);

/// Removes the marks before the last column on the screen of `grid`, which an earlier resize can
/// leave there. alacritty would join two lines that are apart, and counts an empty row with one
/// as a row with text.
fn remove_stale_joins(grid: &mut Grid<Cell>) {
    let last_column = grid.last_column();
    for line in (0..grid.screen_lines() as i32).map(Line) {
        for cell in &mut grid[line][..last_column] {
            cell.flags.remove(JOINS);
        }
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
    remove_stale_joins(grid);
    let empty_rows = empty_rows(grid);
    if empty_rows == 0 {
        return None;
    }
    let bottom = grid.bottommost_line();
    let last = bottom - empty_rows;
    // The row under the last one in use is empty, so its line ends there.
    let last_column = grid.last_column();
    grid[last][last_column].flags.remove(JOINS);
    // The reflow drops the blanks at the end of a line. A character in the last one before the
    // cursor makes it wrap them, as alacritty does for a cursor that isn't parked.
    let blank = cell_before_cursor(grid).filter(|&cell| grid[cell].is_empty());
    let blank = blank.map(|cell| (cell, mem::replace(&mut grid[cell].c, STAND_IN)));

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
    let kept = Kept {
        empty_rows,
        top: start_of(0),
        cursor: cursor_place(grid, last, grid.cursor.point, grid.cursor.input_needs_wrap),
        blank_before_cursor: blank.map(|(cell, held)| (place(grid, last, cell), held)),
        saved_cursor,
        view: (offset > 0).then(|| start_of(-offset)),
    };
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
    let (saved, saved_waits) = match kept.saved_cursor {
        SavedCursor::InUse(place) => point(grid, last, place),
        // The reflow has kept its column on the screen.
        SavedCursor::Below(rows) => (
            Point::new(last + rows, grid.saved_cursor.point.column),
            grid.saved_cursor.input_needs_wrap,
        ),
    };
    // The places count the stand-in as text, so it goes last.
    if let Some((cell, held)) = kept.blank_before_cursor {
        let (cell, _) = point(grid, last, cell);
        grid[cell].c = held;
    }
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
    let cells_between = |from: Line, to: Line| -> isize {
        let cells: usize = (from.0..to.0).map(|row| cells_in(grid, Line(row))).sum();
        cells as isize
    };
    let cells_in_row = text_columns(grid, point.line)
        .take_while(|&column| column < point.column)
        .count() as isize;
    let end = text_end(grid, line_end(grid, last, point.line));
    // The blanks after the text can fill rows of their own, so the point can be on a later row.
    // One of the two ranges is empty.
    let rows_between = cells_between(point.line, end.row) - cells_between(end.row, point.line);
    let cells_to_end = end.cells as isize + rows_between - cells_in_row;
    Place {
        starts_below: (point.line.0 + 1..=last.0)
            .filter(|&line| starts_line(grid, Line(line)))
            .count(),
        cells_to_end,
    }
}

/// The place of a cursor at `point`, which is after the cell there when it `waits` at the right
/// edge.
fn cursor_place(grid: &Grid<Cell>, last: Line, point: Point, waits: bool) -> Place {
    let place = place(grid, last, point);
    Place {
        cells_to_end: place.cells_to_end - isize::from(waits),
        ..place
    }
}

/// The cell before the cursor of `grid` in its line.
fn cell_before_cursor(grid: &Grid<Cell>) -> Option<Point> {
    let Point { line, column } = grid.cursor.point;
    if grid.cursor.input_needs_wrap {
        Some(grid.cursor.point)
    } else if column > 0 {
        Some(Point::new(line, column - 1))
    } else {
        (!starts_line(grid, line)).then(|| Point::new(line - 1_i32, grid.last_column()))
    }
}

/// Where `place` is in `grid`, whose last row in use is `last` and which may have other columns
/// than the grid that `place` was taken from, and whether a cursor there waits at the right
/// edge, after text that fills the row. A place in blanks that the reflow dropped is at the
/// edge, and one in text that it dropped is at the start of what is left of the line.
fn point(grid: &Grid<Cell>, last: Line, place: Place) -> (Point, bool) {
    let line_end = (0..place.starts_below).fold(last, |end, _| {
        (line_start(grid, end) - 1_i32).max(grid.topmost_line())
    });
    let end = text_end(grid, line_end);
    let (mut row, mut cells) = (end.row, end.cells as isize - place.cells_to_end);
    while cells < 0 && !starts_line(grid, row) {
        row -= 1;
        cells += cells_in(grid, row) as isize;
    }
    while row < line_end && cells >= cells_in(grid, row) as isize {
        cells -= cells_in(grid, row) as isize;
        row += 1;
    }
    match text_columns(grid, row).nth(cells.max(0) as usize) {
        Some(column) => (Point::new(row, column), false),
        None => (Point::new(row, grid.last_column()), place.cells_to_end >= 0),
    }
}

/// Where the text of a line ends.
struct TextEnd {
    row: Line,
    /// How many character cells of the row the text takes.
    cells: usize,
}

/// The end of the text in the line of `grid` whose last row is `line_end`, without the blanks
/// after it. Both it and a place are near the line's end, so a line as long as the scrollback
/// takes no walk through all of it.
fn text_end(grid: &Grid<Cell>, line_end: Line) -> TextEnd {
    let mut row = line_end;
    loop {
        let cells = text_columns(grid, row)
            .enumerate()
            .filter(|&(_, column)| holds_text(&grid[row][column]))
            .last()
            .map_or(0, |(index, _)| index + 1);
        if cells > 0 || starts_line(grid, row) {
            return TextEnd { row, cells };
        }
        row -= 1;
    }
}

/// The last row of the line that holds `line`, at most `last`.
fn line_end(grid: &Grid<Cell>, last: Line, line: Line) -> Line {
    (line.0..last.0)
        .map(Line)
        .find(|&row| starts_line(grid, row + 1))
        .unwrap_or(last)
}

/// How many character cells the row `line` has without its spacer.
fn cells_in(grid: &Grid<Cell>, line: Line) -> usize {
    text_columns(grid, line).count()
}

/// Whether `cell` is more than a blank. The mark of a wrap doesn't count, because it moves in a
/// reflow.
fn holds_text(cell: &Cell) -> bool {
    if !cell.flags.contains(Flags::WRAPLINE) {
        return !cell.is_empty();
    }
    let mut unmarked = cell.clone();
    unmarked.flags.remove(Flags::WRAPLINE);
    !unmarked.is_empty()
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
