//! The mark that each character cell of a placement carries: a hyperlink of its own scheme
//! that names the placement and the cell's column and row in it. alacritty's cells hold no
//! other data, and a hyperlink moves with its cell when the terminal scrolls, reflows or swaps
//! screens, leaves the scrollback with its line, and is part of the state of a shell host's
//! terminal (`docs/facts.md`, `alacritty_terminal`). This module is in the pure core.

use std::collections::BTreeSet;
use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Hyperlink};
use alacritty_terminal::vte::ansi::Handler;

use super::store::PlacementKey;

/// The id of every mark's hyperlink, which no program's link has.
const ID: &str = "ruta-image";
/// The start of a mark's URI, which the placement's key and the cell's column and row follow,
/// split by colons.
const SCHEME: &str = "ruta-image:";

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
    /// It stays where it is (`C=1`).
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
    let start = term.grid().cursor.point;
    let top = if cursor == Cursor::Stays {
        start.line
    } else {
        for _ in 1..rows {
            term.linefeed();
        }
        term.grid().cursor.point.line - (rows.saturating_sub(1) as i32)
    };
    let grid = term.grid_mut();
    let lines =
        top.0.max(grid.topmost_line().0)..(top.0 + rows as i32).min(grid.screen_lines() as i32);
    let last_column = (start.column.0 + columns as usize).min(grid.columns());
    for line in lines {
        let row = (line - top.0) as u32;
        for column in start.column.0..last_column {
            let mark = Mark {
                placement,
                column: (column - start.column.0) as u32,
                row,
            };
            grid[Line(line)][Column(column)].set_hyperlink(Some(mark.to_hyperlink()));
        }
    }
    let column = match cursor {
        Cursor::Stays => return,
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
