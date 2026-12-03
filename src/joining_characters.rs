//! The shapes of joining characters. Ruta draws these itself instead of taking them from the
//! font, so that they meet across lines and columns (`docs/design.md`, Look). This module is in
//! the pure core, so its pixels are GPUI's logical pixels as plain numbers.

mod block_elements;
mod box_drawing;
mod powerline;

use crate::character_cells::CharacterCellSize;

/// A point in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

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
    /// A closed outline in the full text color, for arcs, diagonals and arrows.
    Polygon(Polygon),
}

/// The closed outline of a joining character. It holds its points in place, or the numbers that
/// give them, because the paint draws the joining characters of every visible character cell on
/// every frame (`docs/rust-standards.md`, "Ownership and speed").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Polygon {
    /// A solid Powerline arrow.
    Triangle([Point; 3]),
    /// A thin Powerline arrow or a box-drawing diagonal.
    Hexagon([Point; 6]),
    /// A box-drawing arc.
    Arc(box_drawing::Arc),
}

impl Polygon {
    /// The corners of the outline in order around it.
    pub(crate) fn points(&self) -> impl Iterator<Item = Point> + '_ {
        let (corners, arc): (&[Point], _) = match self {
            Polygon::Triangle(corners) => (corners, None),
            Polygon::Hexagon(corners) => (corners, None),
            Polygon::Arc(arc) => (&[], Some(arc.points())),
        };
        corners.iter().copied().chain(arc.into_iter().flatten())
    }
}

/// Where the character cells of one terminal are and how joining characters are drawn in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pen {
    /// The left edge of the terminal's first character cell.
    pub(crate) left: f32,
    /// The top edge of the terminal's first character cell.
    pub(crate) top: f32,
    pub(crate) character_cell: CharacterCellSize,
    /// The thickness of a light box-drawing line.
    pub(crate) line: f32,
    /// The device pixels in one logical pixel. Every straight edge lands on a whole device
    /// pixel, so that the shapes of neighbouring character cells meet with no seam.
    pub(crate) scale: f32,
}

/// Passes the shapes of `character` in the character cell at `column` and `row` to `emit`.
/// Returns false, and emits nothing, when `character` is not a joining character.
pub(crate) fn draw(
    character: char,
    column: usize,
    row: usize,
    pen: &Pen,
    mut emit: impl FnMut(Shape),
) -> bool {
    let character_cell = CharacterCellPen { pen, column, row };
    block_elements::draw(character, &character_cell, &mut emit)
        || box_drawing::draw(character, &character_cell, &mut emit)
        || powerline::draw(character, &character_cell, emit)
}

/// One character cell of a terminal, which turns positions in it into logical pixels.
struct CharacterCellPen<'a> {
    pen: &'a Pen,
    column: usize,
    row: usize,
}

impl CharacterCellPen<'_> {
    /// The x of a position `fraction` of the way across the character cell, on a whole device
    /// pixel. A character cell's right edge is the next character cell's left edge to the bit,
    /// because both come from the same sum.
    fn x(&self, fraction: f32) -> f32 {
        self.snap(self.unsnapped_x(fraction))
    }

    /// The y of a position `fraction` of the way down the character cell, on a whole device pixel.
    fn y(&self, fraction: f32) -> f32 {
        self.snap(self.unsnapped_y(fraction))
    }

    fn unsnapped_x(&self, fraction: f32) -> f32 {
        let pen = self.pen;
        pen.left + pen.character_cell.width * (self.column as f32 + fraction)
    }

    fn unsnapped_y(&self, fraction: f32) -> f32 {
        let pen = self.pen;
        pen.top + pen.character_cell.height * (self.row as f32 + fraction)
    }

    /// The character cell's edges on whole device pixels.
    fn edges(&self) -> Rect {
        self.fractions(0., 0., 1., 1.)
    }

    /// The rectangle between two fractions of the character cell's width and two of its height.
    fn fractions(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect {
            left: self.x(left),
            top: self.y(top),
            right: self.x(right),
            bottom: self.y(bottom),
        }
    }

    /// Half the thickness of a light line. The line is a whole number of device pixels and at
    /// least one, so that every light line in the terminal is equally thick.
    fn half_line(&self) -> f32 {
        let scale = self.pen.scale;
        (self.pen.line * scale).round().max(1.) / scale / 2.
    }

    /// The thickness of a light line as it is drawn, between the snapped edges of a vertical
    /// line. A diagonal, an arc and a thin Powerline arrow take it, so that they are as thick as
    /// the straight lines they meet.
    fn light_line(&self) -> f32 {
        self.middle_x(1) - self.middle_x(-1)
    }

    /// The x that lies `halves` half light lines right of the character cell's middle, on a whole
    /// device pixel. Every vertical line goes through here, so the lines of one column line up.
    fn middle_x(&self, halves: i32) -> f32 {
        self.snap(self.unsnapped_x(0.5) + halves as f32 * self.half_line())
    }

    /// The y that lies `halves` half light lines below the character cell's middle, on a whole
    /// device pixel.
    fn middle_y(&self, halves: i32) -> f32 {
        self.snap(self.unsnapped_y(0.5) + halves as f32 * self.half_line())
    }

    /// `value` rounded to the nearest whole device pixel.
    fn snap(&self, value: f32) -> f32 {
        (value * self.pen.scale).round() / self.pen.scale
    }
}

#[cfg(test)]
mod tests;
