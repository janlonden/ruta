//! The Powerline separators, from U+E0B0 to U+E0B3: solid and thin arrows that point right
//! and left between the colored parts of a prompt. A solid arrow fills the cell from one edge
//! to a point in the middle of the other, so it is as high as the background beside it.

use super::{CellPen, Point, Shape};

/// Draws a Powerline separator, and returns false for any other character.
pub(super) fn draw(character: char, cell: &CellPen, mut emit: impl FnMut(Shape)) -> bool {
    let points = match character {
        '\u{e0b0}' => solid(cell),
        '\u{e0b1}' => thin(cell),
        '\u{e0b2}' => mirror(cell, solid(cell)),
        '\u{e0b3}' => mirror(cell, thin(cell)),
        _ => return false,
    };
    emit(Shape::Polygon(points));
    true
}

/// The cell's left, top, right and bottom edges on whole device pixels.
fn edges(cell: &CellPen) -> (f32, f32, f32, f32) {
    (cell.x(0.), cell.y(0.), cell.x(1.), cell.y(1.))
}

/// The arrow that points right, filled.
fn solid(cell: &CellPen) -> Vec<Point> {
    let (left, top, right, bottom) = edges(cell);
    let middle = f32::midpoint(top, bottom);
    [(left, top), (right, middle), (left, bottom)]
        .map(|(x, y)| Point { x, y })
        .to_vec()
}

/// The arrow that points right as a light line from the left corners to the point. The inner
/// edge runs at a light line's thickness from the outer one, and the line ends square at the
/// left edge.
fn thin(cell: &CellPen) -> Vec<Point> {
    let (left, top, right, bottom) = edges(cell);
    let middle = f32::midpoint(top, bottom);
    let (width, half_height) = (right - left, middle - top);
    let line = cell.middle_x(1) - cell.middle_x(-1);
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
    .to_vec()
}

/// The arrow turned to point left.
fn mirror(cell: &CellPen, points: Vec<Point>) -> Vec<Point> {
    let (left, _, right, _) = edges(cell);
    points
        .into_iter()
        .map(|point| Point {
            x: left + right - point.x,
            y: point.y,
        })
        .collect()
}
