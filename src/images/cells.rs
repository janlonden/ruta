//! The mark that each character cell of a placement carries: a hyperlink of its own scheme
//! that names the placement and the cell's column and row in it. alacritty's cells hold no
//! other data, and a hyperlink moves with its cell when the terminal scrolls, reflows or swaps
//! screens, leaves the scrollback with its line, and is part of the state of a shell host's
//! terminal (`docs/facts.md`, `alacritty_terminal`). This module is in the pure core.

use std::collections::BTreeSet;
use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid, GridCell};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, Handler, NamedColor};

use super::store::PlacementKey;

/// The id of every mark's hyperlink, which no program's link has.
const ID: &str = "ruta-image";
/// The start of a mark's URI, which the placement's key and the cell's column and row follow,
/// split by colons.
const SCHEME: &str = "ruta-image:";

/// The foreground that a blank character cell of a placement takes. alacritty counts a space
/// with the theme's colors as empty whatever link it carries, and a resize drops the empty
/// cells at the end of a line, which would cut the image (`docs/facts.md`). A space draws
/// nothing in any color, and the state of a shell host's terminal carries this one as SGR.
const MARKED_BLANK: Color = Color::Indexed(0);

/// Where a character cell lies in a placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    pub(crate) placement: PlacementKey,
    pub(crate) column: u32,
    pub(crate) row: u32,
}

impl Mark {
    fn to_hyperlink(self) -> Hyperlink {
        Hyperlink::new(
            Some(ID),
            format!("{SCHEME}{}:{}:{}", self.placement.0, self.column, self.row),
        )
    }

    /// The mark that `hyperlink` is, or `None` for a program's link.
    pub(crate) fn of(hyperlink: &Hyperlink) -> Option<Mark> {
        if hyperlink.id() != ID {
            return None;
        }
        let mut numbers = hyperlink
            .uri()
            .strip_prefix(SCHEME)?
            .split(':')
            .map(|number| number.parse::<u32>().ok());
        let mark = Mark {
            placement: PlacementKey(numbers.next()??),
            column: numbers.next()??,
            row: numbers.next()??,
        };
        numbers.next().is_none().then_some(mark)
    }

    /// The mark that `cell` carries.
    pub(crate) fn of_cell(cell: &Cell) -> Option<Mark> {
        Mark::of(&cell.hyperlink()?)
    }
}

/// What a placement does with the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    /// It moves past the placement.
    Moves,
    /// It stays where it was before the command (`C=1`): at the placement's first cell, or
    /// waiting at the right edge of the full line that the placement wrapped past.
    Stays,
    /// It moves to the line below the placement, in the placement's first column, as sixel
    /// scrolling mode moves it.
    Below,
    /// It moves past the placement as past text: at the right edge it waits there for the next
    /// character, which goes on the next line, as iTerm2 leaves it after an inline file.
    MovesAsText,
}

/// Whether `hyperlink` is a mark of a placement and not a program's link.
pub(crate) fn is_mark(hyperlink: &Hyperlink) -> bool {
    hyperlink.id() == ID && hyperlink.uri().starts_with(SCHEME)
}

/// The foreground of the marked `cell` without the one that `mark` gave it when it was blank.
pub(crate) fn foreground_without_mark(cell: &Cell) -> Color {
    if cell.c == ' ' && cell.fg == MARKED_BLANK {
        Color::Named(NamedColor::Foreground)
    } else {
        cell.fg
    }
}

/// Moves a cursor that waits at the right edge for the next character to the start of the next
/// line, as that character would, so an image of any protocol starts there and not in the last
/// column of a full line (`docs/design.md`, Terminal features). It wraps as alacritty wraps a
/// character, whose own wrap is private: only with line wrap (DECAWM) on, and with the full
/// line marked as wrapped, so a resize reflows the image with that line. Returns the line that
/// the full line sits on after the move, or `None` when the cursor didn't move.
pub(crate) fn wrap_waiting_cursor<L: EventListener>(term: &mut Term<L>) -> Option<Line> {
    if !term.grid().cursor.input_needs_wrap || !term.mode().contains(TermMode::LINE_WRAP) {
        return None;
    }
    let full = term.grid().cursor.point.line;
    term.grid_mut().cursor_cell().flags.insert(Flags::WRAPLINE);
    term.linefeed();
    term.carriage_return();
    // At the bottom of the scrolling region the line feed scrolls the full line up one and
    // leaves a new line in its place, which lacks the flag. alacritty keeps the region private.
    // Below the region the line feed does nothing. On a screen of one line the full line goes to
    // the scrollback, where the cursor can't follow.
    let grid = term.grid();
    let scrolled = grid.cursor.point.line == full
        && !grid[full][grid.last_column()]
            .flags
            .contains(Flags::WRAPLINE);
    Some(if scrolled {
        (full - 1i32).max(Line(0))
    } else {
        full
    })
}

/// Marks the character cells of a placement of `columns` by `rows` at the cursor, and moves the
/// cursor as `cursor` says: to the column after it on its last row, as Kitty does, or to the
/// line below it. Either scrolls the screen when the placement reaches past the bottom. Cells past the right
/// edge, and past the bottom when the cursor stays, are cut off.
pub(crate) fn mark<L: EventListener>(
    term: &mut Term<L>,
    placement: PlacementKey,
    columns: u32,
    rows: u32,
    cursor: Cursor,
) {
    let full_line = wrap_waiting_cursor(term);
    let start = term.grid().cursor.point;
    // A program can ask for any number of rows, so the lines count in `i64`.
    let rows = i64::from(rows);
    let top = if cursor == Cursor::Stays {
        i64::from(start.line.0)
    } else {
        feed_lines(term, rows - 1);
        i64::from(term.grid().cursor.point.line.0) - (rows - 1).max(0)
    };
    let grid = term.grid_mut();
    let lines =
        top.max(i64::from(grid.topmost_line().0))..(top + rows).min(grid.screen_lines() as i64);
    let last_column = (start.column.0 + columns as usize).min(grid.columns());
    for line in lines {
        let row = (line - top) as u32;
        for column in start.column.0..last_column {
            let mark = Mark {
                placement,
                column: (column - start.column.0) as u32,
                row,
            };
            let cell = &mut grid[Line(line as i32)][Column(column)];
            cell.set_hyperlink(Some(mark.to_hyperlink()));
            if cell.is_empty() {
                cell.fg = MARKED_BLANK;
            }
        }
    }
    let column = match cursor {
        // Kitty doesn't wrap before a placement with `C=1`, so its cursor still waits at the
        // edge of the full line (`docs/design.md`, Terminal features).
        Cursor::Stays => {
            if let Some(line) = full_line {
                let last_column = term.grid().last_column();
                let cursor = &mut term.grid_mut().cursor;
                cursor.point = Point::new(line, last_column);
                cursor.input_needs_wrap = true;
            }
            return;
        }
        Cursor::Moves | Cursor::MovesAsText => start.column.0 + columns as usize,
        Cursor::Below => {
            term.linefeed();
            start.column.0
        }
    };
    let last_column = term.grid().last_column();
    if column > last_column.0 && cursor == Cursor::MovesAsText {
        let cursor = &mut term.grid_mut().cursor;
        cursor.point.column = last_column;
        cursor.input_needs_wrap = true;
    } else if column >= term.grid().columns() {
        term.linefeed();
        term.carriage_return();
    } else {
        let cursor = &mut term.grid_mut().cursor;
        cursor.point.column = Column(column);
        cursor.input_needs_wrap = false;
    }
}

/// Feeds `count` lines to `term`, as a placement of `count + 1` rows moves the cursor down.
/// Once every line that the terminal held has scrolled away and the scrollback grows no more,
/// a further line feed scrolls only empty lines, so the feeds stop there and a placement of any
/// number of rows takes as long as one of the terminal's lines.
fn feed_lines<L: EventListener>(term: &mut Term<L>, count: i64) {
    for fed in 1..=count {
        let history = term.grid().history_size();
        term.linefeed();
        let grid = term.grid();
        let held = (grid.total_lines() + grid.screen_lines()) as i64;
        if fed >= held && grid.history_size() == history {
            return;
        }
    }
}

/// The placements that the character cells of `grid` carry, in the scrollback and on the
/// screen.
pub(crate) fn placements_in(grid: &Grid<Cell>) -> BTreeSet<PlacementKey> {
    placements_at(
        grid,
        grid.topmost_line().0..grid.screen_lines() as i32,
        0..grid.columns(),
    )
}

/// The placements that the character cells of `lines` and `columns` of `grid` carry.
pub(crate) fn placements_at(
    grid: &Grid<Cell>,
    lines: Range<i32>,
    columns: Range<usize>,
) -> BTreeSet<PlacementKey> {
    lines
        .flat_map(|line| {
            let row = &grid[Line(line)];
            columns
                .clone()
                .filter(|&column| row[Column(column)].extra.is_some())
                .filter_map(move |column| Mark::of_cell(&row[Column(column)]))
        })
        .map(|mark| mark.placement)
        .collect()
}
