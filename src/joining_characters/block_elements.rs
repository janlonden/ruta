//! The block elements, from U+2580 to U+259F, which divide the character cell in eighths. This
//! module is in the pure core.

use super::{CharacterCellPen, Rect, Shade, Shape};

/// The quadrants of each quadrant character from U+2596 to U+259F, one bit for each in the
/// order upper left, upper right, lower left, lower right.
const QUADRANTS: [u8; 10] = [
    0b0100, 0b1000, 0b0001, 0b1101, 0b1001, 0b0111, 0b1011, 0b0010, 0b0110, 0b1110,
];

/// The left, top, right and bottom of each quadrant, in eighths of the character cell.
const QUADRANT_EIGHTHS: [[u32; 4]; 4] = [[0, 0, 4, 4], [4, 0, 8, 4], [0, 4, 4, 8], [4, 4, 8, 8]];

/// Draws a block element, and returns false for any other character.
pub(super) fn draw(
    character: char,
    character_cell: &CharacterCellPen,
    mut emit: impl FnMut(Shape),
) -> bool {
    let code = character as u32;
    let mut fill = |left, top, right, bottom| {
        emit(Shape::Fill(eighths(
            character_cell,
            [left, top, right, bottom],
        )));
    };
    match code {
        0x2580 => fill(0, 0, 8, 4),
        0x2581..=0x2588 => fill(0, 0x2588 - code, 8, 8),
        0x2589..=0x258f => fill(0, 0, 8 - (code - 0x2588), 8),
        0x2590 => fill(4, 0, 8, 8),
        0x2591..=0x2593 => {
            let shade = match code {
                0x2591 => Shade::Light,
                0x2592 => Shade::Medium,
                _ => Shade::Dark,
            };
            emit(Shape::Shade(eighths(character_cell, [0, 0, 8, 8]), shade));
        }
        0x2594 => fill(0, 0, 8, 1),
        0x2595 => fill(7, 0, 8, 8),
        0x2596..=0x259f => {
            let quadrants = QUADRANTS[(code - 0x2596) as usize];
            for (bit, [left, top, right, bottom]) in QUADRANT_EIGHTHS.into_iter().enumerate() {
                if quadrants & (1 << bit) != 0 {
                    fill(left, top, right, bottom);
                }
            }
        }
        _ => return false,
    }
    true
}

/// The rectangle whose left, top, right and bottom edges are `edges` eighths of the character cell.
fn eighths(character_cell: &CharacterCellPen, edges: [u32; 4]) -> Rect {
    let [left, top, right, bottom] = edges.map(|edge| edge as f32 / 8.);
    character_cell.fractions(left, top, right, bottom)
}
