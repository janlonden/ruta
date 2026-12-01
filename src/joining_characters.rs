//! The shapes of joining characters. Ruta draws these itself instead of taking them from the
//! font, so that they meet across lines and columns (`docs/design.md`, Look). This module is in
//! the pure core, so its pixels are GPUI's logical pixels as plain numbers.

use crate::cells::CellSize;

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
}

/// How much of the text color a shade character covers its character cell with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shade {
    /// `░`
    Light,
    /// `▒`
    Medium,
    /// `▓`
    Dark,
}

impl Shade {
    /// The opacity of the text color that fills the character cell.
    pub(crate) fn opacity(self) -> f32 {
        match self {
            Shade::Light => 0.25,
            Shade::Medium => 0.5,
            Shade::Dark => 0.75,
        }
    }
}

/// One shape of a joining character, filled with the text color of its character cell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shape {
    /// A rectangle in the full text color.
    Fill(Rect),
    /// A rectangle in the text color at the opacity of a shade.
    Shade(Rect, Shade),
}

/// Where the character cells of one terminal are and how joining characters are drawn in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pen {
    /// The top left corner of the terminal's first character cell.
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) cell: CellSize,
    /// The thickness of a light box-drawing line.
    pub(crate) line: f32,
    /// The device pixels in one logical pixel. Every edge lands on a whole device pixel, so
    /// that the shapes of neighbouring character cells meet with no seam.
    pub(crate) scale: f32,
}

/// Passes the shapes of `character` in the character cell at `column` and `row` to `emit`.
/// Returns false, and emits nothing, when `character` is not a joining character.
pub(crate) fn draw(
    character: char,
    column: usize,
    row: usize,
    pen: &Pen,
    emit: impl FnMut(Shape),
) -> bool {
    let cell = CellPen { pen, column, row };
    draw_block(character, &cell, emit)
}

/// The quadrants of each quadrant character from U+2596 to U+259F, one bit for each in the
/// order upper left, upper right, lower left, lower right.
const QUADRANTS: [u8; 10] = [
    0b0100, 0b1000, 0b0001, 0b1101, 0b1001, 0b0111, 0b1011, 0b0010, 0b0110, 0b1110,
];

/// The left, top, right and bottom of each quadrant, in eighths of the character cell.
const QUADRANT_EIGHTHS: [[u8; 4]; 4] = [[0, 0, 4, 4], [4, 0, 8, 4], [0, 4, 4, 8], [4, 4, 8, 8]];

/// Draws a block element, from U+2580 to U+259F. The block elements divide the character
/// cell in eighths.
fn draw_block(character: char, cell: &CellPen, mut emit: impl FnMut(Shape)) -> bool {
    let code = character as u32;
    let mut eighths = |left: u32, top: u32, right: u32, bottom: u32| {
        emit(Shape::Fill(cell.eighths(left, top, right, bottom)));
    };
    match code {
        0x2580 => eighths(0, 0, 8, 4),
        0x2581..=0x2588 => eighths(0, 0x2588 - code, 8, 8),
        0x2589..=0x258f => eighths(0, 0, 8 - (code - 0x2588), 8),
        0x2590 => eighths(4, 0, 8, 8),
        0x2591..=0x2593 => {
            let shade = match code {
                0x2591 => Shade::Light,
                0x2592 => Shade::Medium,
                _ => Shade::Dark,
            };
            emit(Shape::Shade(cell.eighths(0, 0, 8, 8), shade));
        }
        0x2594 => eighths(0, 0, 8, 1),
        0x2595 => eighths(7, 0, 8, 8),
        0x2596..=0x259f => {
            let quadrants = QUADRANTS[(code - 0x2596) as usize];
            for (bit, [left, top, right, bottom]) in QUADRANT_EIGHTHS.into_iter().enumerate() {
                if quadrants & (1 << bit) != 0 {
                    eighths(left.into(), top.into(), right.into(), bottom.into());
                }
            }
        }
        _ => return false,
    }
    true
}

/// One character cell of a terminal, which turns positions in the cell into logical pixels
/// on whole device pixels.
struct CellPen<'a> {
    pen: &'a Pen,
    column: usize,
    row: usize,
}

impl CellPen<'_> {
    /// The x of a position `fraction` of the way across the cell. A cell's right edge is the
    /// next cell's left edge to the bit, because both come from the same sum.
    fn x(&self, fraction: f32) -> f32 {
        let pen = self.pen;
        self.snap(pen.left + pen.cell.width * (self.column as f32 + fraction))
    }

    /// The y of a position `fraction` of the way down the cell.
    fn y(&self, fraction: f32) -> f32 {
        let pen = self.pen;
        self.snap(pen.top + pen.cell.height * (self.row as f32 + fraction))
    }

    /// The rectangle with edges in eighths of the cell.
    fn eighths(&self, left: u32, top: u32, right: u32, bottom: u32) -> Rect {
        let eighth = |value: u32| value as f32 / 8.;
        Rect {
            left: self.x(eighth(left)),
            top: self.y(eighth(top)),
            right: self.x(eighth(right)),
            bottom: self.y(eighth(bottom)),
        }
    }

    /// `value` rounded to the nearest whole device pixel.
    fn snap(&self, value: f32) -> f32 {
        (value * self.pen.scale).round() / self.pen.scale
    }
}

#[cfg(test)]
mod tests;
