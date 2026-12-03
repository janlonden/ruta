//! The Powerline separators, from U+E0B0 to U+E0B3: solid and thin arrows that point right and left
//! between the colored parts of a prompt. A solid arrow fills the character cell from one edge to a
//! point in the middle of the other, so it is as high as the background beside it. This module
//! is in the pure core.

use super::{CharacterCellPen, Point, Polygon, Rect, Shape};

/// Draws a Powerline separator, and returns false for any other character.
pub(super) fn draw(
    character: char,
    character_cell: &CharacterCellPen,
    mut emit: impl FnMut(Shape),
) -> bool {
    let polygon = match character {
        '\u{e0b0}' => Polygon::Triangle(solid(character_cell)),
        '\u{e0b1}' => Polygon::Hexagon(thin(character_cell)),
        '\u{e0b2}' => Polygon::Triangle(mirror(character_cell, solid(character_cell))),
        '\u{e0b3}' => Polygon::Hexagon(mirror(character_cell, thin(character_cell))),
        _ => return false,
    };
    emit(Shape::Polygon(polygon));
    true
}

/// The arrow that points right, filled.
fn solid(character_cell: &CharacterCellPen) -> [Point; 3] {
    let Rect {
        left,
        top,
        right,
        bottom,
    } = character_cell.edges();
    let middle = f32::midpoint(top, bottom);
    [(left, top), (right, middle), (left, bottom)].map(|(x, y)| Point { x, y })
}

/// The arrow that points right as a light line from the left corners to the point. The inner
/// edge runs at a light line's thickness from the outer one, and the line ends square at the
/// left edge.
fn thin(character_cell: &CharacterCellPen) -> [Point; 6] {
    let Rect {
        left,
        top,
        right,
        bottom,
    } = character_cell.edges();
    let middle = f32::midpoint(top, bottom);
    let (width, half_height) = (right - left, middle - top);
    let line = character_cell.light_line();
    // How far the inner edge lies below the outer one along the left edge, and how far its
    // point lies left of the outer point.
    let drop = line * width.hypot(half_height) / width;
    let inset = drop * width / half_height;
    [
        (left, top),
        (right, middle),
        (left, bottom),
        (left, bottom - drop),
        (right - inset, middle),
        (left, top + drop),
    ]
    .map(|(x, y)| Point { x, y })
}

/// The arrow turned to point left.
fn mirror<const N: usize>(character_cell: &CharacterCellPen, points: [Point; N]) -> [Point; N] {
    let Rect { left, right, .. } = character_cell.edges();
    points.map(|point| Point {
        x: left + right - point.x,
        y: point.y,
    })
}
