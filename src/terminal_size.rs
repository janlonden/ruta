//! The size of a terminal in characters and in pixels, which the window, the protocol and the
//! shell host's parsed terminal share. This module is in the pure core.

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::Dimensions;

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
