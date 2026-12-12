//! Maps between pixels and the character cells of one terminal, and decides which lines of the
//! screen a command moves. This module is in the pure core, so pixels here are GPUI's logical
//! pixels as plain numbers.

pub(crate) use alacritty_terminal::index::{Column, Line, Point, Side};
pub(crate) use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;

use crate::terminal_size::Size;

/// The size of one character cell, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CharacterCellSize {
    /// The width of a character cell in pixels.
    pub(crate) width: f32,
    /// The height of a character cell in pixels, which is the height of a line.
    pub(crate) height: f32,
}

impl CharacterCellSize {
    /// The columns and lines that fit in an area of this many pixels.
    pub(crate) fn terminal_size(self, width: f32, height: f32) -> (u16, u16) {
        let columns = (width / self.width).floor().max(2.) as u16;
        let lines = (height / self.height).floor().max(1.) as u16;
        (columns, lines)
    }

    /// The size of a terminal of `columns` by `lines` in these character cells, as the PTY and
    /// the shell host take it. The window starts a shell at this size and the paint resizes it
    /// to it, so both must build it alike, or the first paint resizes a new shell's PTY.
    pub(crate) fn pty_size(self, columns: u16, lines: u16) -> Size {
        Size {
            columns,
            lines,
            cell_width: self.width as u16,
            cell_height: self.height as u16,
        }
    }

    /// The terminal point under a position relative to the terminal's top left corner, and
    /// the half of the character cell it is in. `size` is the terminal's columns and lines, and
    /// `display_offset` the number of lines the view is scrolled back.
    pub(crate) fn point_at(
        self,
        x: f32,
        y: f32,
        size: (u16, u16),
        display_offset: usize,
    ) -> (Point, Side) {
        let (columns, lines) = (f32::from(size.0), f32::from(size.1));
        let x = x.clamp(0., columns * self.width - 0.01);
        let y = y.clamp(0., lines * self.height - 0.01);
        let column = (x / self.width).floor();
        let half = if x - column * self.width < self.width / 2. {
            Side::Left
        } else {
            Side::Right
        };
        let line = (y / self.height).floor() as i32 - display_offset as i32;
        (Point::new(Line(line), Column(column as usize)), half)
    }
}

/// One click selects characters, a double click a word, and a triple click lines.
fn selection_type(click_count: usize) -> SelectionType {
    match click_count {
        0 | 1 => SelectionType::Simple,
        2 => SelectionType::Semantic,
        _ => SelectionType::Lines,
    }
}

/// What a left press in the text does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionPress {
    /// Shift extends the selection there is to the press.
    Extend,
    /// A single click clears the selection, and a drag from the press starts a new one.
    Anchor,
    /// A double click selects a word, and a triple click lines.
    Start(SelectionType),
}

/// How many lines above the cursor clearing the scrollback drops from the screen, so that the
/// cursor's line, which holds the shell's prompt, moves to the top. A program on the alternate
/// screen, such as vim, owns the screen, so nothing moves there.
pub(crate) fn lines_above_cursor(cursor: Line, mode: TermMode) -> usize {
    if mode.contains(TermMode::ALT_SCREEN) {
        return 0;
    }
    usize::try_from(cursor.0).unwrap_or(0)
}

/// The selection of "select all": every line from `topmost`, the first line of the
/// scrollback, to `bottommost`, the last line of the screen, as a triple click selects one.
#[must_use]
pub(crate) fn all_lines(topmost: Line, bottommost: Line) -> Selection {
    let mut selection = Selection::new(
        SelectionType::Lines,
        Point::new(topmost, Column(0)),
        Side::Left,
    );
    selection.update(Point::new(bottommost, Column(0)), Side::Right);
    selection
}

/// What a left press with `clicks` clicks does to `selection`, the one the text has.
pub(crate) fn selection_press(
    selection: Option<&Selection>,
    shift: bool,
    clicks: usize,
) -> SelectionPress {
    match (selection, clicks) {
        (Some(_), _) if shift => SelectionPress::Extend,
        (Some(_) | None, 0 | 1) => SelectionPress::Anchor,
        (Some(_) | None, _) => SelectionPress::Start(selection_type(clicks)),
    }
}

#[cfg(test)]
mod tests;
