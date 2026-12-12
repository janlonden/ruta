//! The size of a terminal in characters and in pixels, which the window, the protocol and the
//! shell host's parsed terminal share, and the area of a terminal's text on the grid. This
//! module is in the pure core.

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::Dimensions;

use crate::grid::{Grid, Rect};
use crate::pointer::Area;

/// The size of a terminal in characters, and of one character cell in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Size {
    /// The columns of text.
    pub(crate) columns: u16,
    /// The lines of text.
    pub(crate) lines: u16,
    /// The width of a character cell in pixels.
    pub(crate) cell_width: u16,
    /// The height of a character cell in pixels.
    pub(crate) cell_height: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines as usize
    }

    fn screen_lines(&self) -> usize {
        self.lines as usize
    }

    fn columns(&self) -> usize {
        self.columns as usize
    }
}

impl From<Size> for WindowSize {
    fn from(size: Size) -> Self {
        WindowSize {
            num_lines: size.lines,
            num_cols: size.columns,
            cell_width: size.cell_width,
            cell_height: size.cell_height,
        }
    }
}

/// What lies between a terminal's share of the grid and its text, in pixels, as the window
/// lays a terminal out (`docs/design.md`, Look).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextInsets {
    /// The space around the terminal on each side.
    pub(crate) gap: f32,
    /// The height of the row above the text with the terminal's mark and title.
    pub(crate) title_row: f32,
    /// The space left and right of the text.
    pub(crate) padding: f32,
    /// The space under the text.
    pub(crate) padding_bottom: f32,
}

impl TextInsets {
    /// The width and the height of the text of a terminal at `rect` on `grid`, when the window
    /// draws the grid in `grid_area`.
    #[must_use]
    pub(crate) fn text_area(self, rect: Rect, grid: &Grid, grid_area: Area) -> Area {
        let width = grid_area.width * f32::from(rect.width) / f32::from(grid.columns());
        let height = grid_area.height * f32::from(rect.height) / f32::from(grid.rows());
        Area {
            width: width - 2. * self.gap - 2. * self.padding,
            height: height - 2. * self.gap - self.title_row - self.padding_bottom,
        }
    }
}

#[cfg(test)]
mod tests;
