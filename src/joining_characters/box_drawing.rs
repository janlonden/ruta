//! The box-drawing characters, from U+2500 to U+257F: lines from the middle of the character
//! cell to its edges, dashed lines, arcs and diagonals. Every position across a line is a whole
//! number of half light lines from the character cell's middle, so lines of neighbouring
//! character cells line up and corners close. This module is in the pure core.

use super::{CharacterCellPen, Point, Polygon, Rect, Shape};

/// The weight of one arm of a box-drawing character, a line from the character cell's middle to an
/// edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Weight {
    Light,
    Heavy,
    Double,
}

impl Weight {
    /// How far the arm reaches to each side of its middle, in half light lines.
    fn outer(self) -> i32 {
        match self {
            Weight::Light => 1,
            Weight::Heavy => 2,
            Weight::Double => 3,
        }
    }
}

/// The edge of the character cell that an arm runs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Up,
    Right,
    Down,
    Left,
}

impl Direction {
    const ALL: [Direction; 4] = [
        Direction::Up,
        Direction::Right,
        Direction::Down,
        Direction::Left,
    ];

    fn opposite(self) -> Direction {
        match self {
            Direction::Up => Direction::Down,
            Direction::Right => Direction::Left,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
        }
    }

    /// The two directions across this one: left before right, and up before down.
    fn sides(self) -> [Direction; 2] {
        match self {
            Direction::Up | Direction::Down => [Direction::Left, Direction::Right],
            Direction::Right | Direction::Left => [Direction::Up, Direction::Down],
        }
    }
}

/// The arms of one character, in the order of `Direction::ALL`.
type Arms = [Option<Weight>; 4];

fn arm(arms: Arms, direction: Direction) -> Option<Weight> {
    arms[direction as usize]
}

/// The arms of each character from U+2500 to U+257F, one letter for each arm in the order up,
/// right, down, left: `l` light, `h` heavy, `d` double and `.` none. The dashed lines, the
/// arcs and the diagonals have an empty entry, because `draw` handles them first.
const ARMS: [&str; 128] = [
    ".l.l", ".h.h", "l.l.", "h.h.", "", "", "", "", "", "", "", "", ".ll.", ".hl.", ".lh.", ".hh.",
    "..ll", "..lh", "..hl", "..hh", "ll..", "lh..", "hl..", "hh..", "l..l", "l..h", "h..l", "h..h",
    "lll.", "lhl.", "hll.", "llh.", "hlh.", "hhl.", "lhh.", "hhh.", "l.ll", "l.lh", "h.ll", "l.hl",
    "h.hl", "h.lh", "l.hh", "h.hh", ".lll", ".llh", ".hll", ".hlh", ".lhl", ".lhh", ".hhl", ".hhh",
    "ll.l", "ll.h", "lh.l", "lh.h", "hl.l", "hl.h", "hh.l", "hh.h", "llll", "lllh", "lhll", "lhlh",
    "hlll", "llhl", "hlhl", "hllh", "hhll", "llhh", "lhhl", "hhlh", "lhhh", "hlhh", "hhhl", "hhhh",
    "", "", "", "", ".d.d", "d.d.", ".dl.", ".ld.", ".dd.", "..ld", "..dl", "..dd", "ld..", "dl..",
    "dd..", "l..d", "d..l", "d..d", "ldl.", "dld.", "ddd.", "l.ld", "d.dl", "d.dd", ".dld", ".ldl",
    ".ddd", "ld.d", "dl.l", "dd.d", "ldld", "dldl", "dddd", "", "", "", "", "", "", "", "...l",
    "l...", ".l..", "..l.", "...h", "h...", ".h..", "..h.", ".h.l", "l.h.", ".l.h", "h.l.",
];

/// The segments of an arc, enough that the outline looks round at large font sizes.
const ARC_SEGMENTS: usize = 16;

/// Draws a box-drawing character, and returns false for any other character.
pub(super) fn draw(
    character: char,
    character_cell: &CharacterCellPen,
    mut emit: impl FnMut(Shape),
) -> bool {
    let code = character as u32;
    if !(0x2500..=0x257f).contains(&code) {
        return false;
    }
    match code {
        // The dashed lines: triple, then quadruple, each as light and heavy, across and down.
        0x2504..=0x250b => {
            let index = code - 0x2504;
            let count = if index < 4 { 3 } else { 4 };
            draw_dashes(character_cell, dashed_line(index % 4), count, &mut emit);
        }
        0x254c..=0x254f => draw_dashes(character_cell, dashed_line(code - 0x254c), 2, &mut emit),
        0x256d => draw_arc(character_cell, Direction::Right, Direction::Down, &mut emit),
        0x256e => draw_arc(character_cell, Direction::Left, Direction::Down, &mut emit),
        0x256f => draw_arc(character_cell, Direction::Left, Direction::Up, &mut emit),
        0x2570 => draw_arc(character_cell, Direction::Right, Direction::Up, &mut emit),
        0x2571 => emit(Shape::Polygon(Polygon::Hexagon(rising_diagonal(
            character_cell,
        )))),
        0x2572 => emit(Shape::Polygon(Polygon::Hexagon(falling_diagonal(
            character_cell,
        )))),
        0x2573 => {
            emit(Shape::Polygon(Polygon::Hexagon(rising_diagonal(
                character_cell,
            ))));
            emit(Shape::Polygon(Polygon::Hexagon(falling_diagonal(
                character_cell,
            ))));
        }
        _ => draw_arms(
            character_cell,
            parse(ARMS[(code - 0x2500) as usize]),
            &mut emit,
        ),
    }
    true
}

fn parse(letters: &str) -> Arms {
    let mut arms = [None; 4];
    for (arm, letter) in arms.iter_mut().zip(letters.bytes()) {
        *arm = match letter {
            b'l' => Some(Weight::Light),
            b'h' => Some(Weight::Heavy),
            b'd' => Some(Weight::Double),
            _ => None,
        };
    }
    arms
}

fn draw_arms(character_cell: &CharacterCellPen, arms: Arms, emit: &mut impl FnMut(Shape)) {
    for direction in Direction::ALL {
        let Some(weight) = arm(arms, direction) else {
            continue;
        };
        let [first_side, second_side] = direction.sides().map(|side| arm(arms, side));
        match weight {
            Weight::Light | Weight::Heavy => {
                let outer = weight.outer();
                let start = single_start(arms, direction);
                emit(Shape::Fill(arm_rect(
                    character_cell,
                    direction,
                    start,
                    (-outer, outer),
                )));
            }
            Weight::Double => {
                // Each of the two lines turns or stops on its own. The first is on the left or
                // upper side.
                let first = double_start(first_side, second_side);
                let second = double_start(second_side, first_side);
                emit(Shape::Fill(arm_rect(
                    character_cell,
                    direction,
                    first,
                    (-3, -1),
                )));
                emit(Shape::Fill(arm_rect(
                    character_cell,
                    direction,
                    second,
                    (1, 3),
                )));
            }
        }
    }
}

/// How far past the middle, toward its edge, a light or heavy arm starts, in half light lines.
/// It covers the arms across it, so that a corner is square, except that it stops at the near
/// line of a double arm across it when nothing continues on the other side.
fn single_start(arms: Arms, direction: Direction) -> i32 {
    let across = direction.sides().map(|side| arm(arms, side));
    if arm(arms, direction.opposite()).is_none() && across.contains(&Some(Weight::Double)) {
        return 1;
    }
    -across
        .into_iter()
        .flatten()
        .map(Weight::outer)
        .max()
        .unwrap_or(0)
}

/// How far past the middle one line of a double arm starts, in half light lines. `near` is the
/// arm on that line's side and `far` the arm on the other side. The line stops at the inner
/// line of a double arm on its side, crosses a single arm on its side, and reaches the outer
/// edge of an arm on the other side, which makes the outer line of a corner.
fn double_start(near: Option<Weight>, far: Option<Weight>) -> i32 {
    match (near, far) {
        (Some(Weight::Double), _) => 1,
        (Some(weight), _) | (None, Some(weight)) => -weight.outer(),
        (None, None) => 0,
    }
}

/// The rectangle of an arm toward `direction` that starts `start` half light lines past the
/// middle and runs to the edge, between `across.0` and `across.1` half light lines from the
/// middle across it.
fn arm_rect(
    character_cell: &CharacterCellPen,
    direction: Direction,
    start: i32,
    across: (i32, i32),
) -> Rect {
    let (from, to) = across;
    match direction {
        Direction::Up => Rect {
            left: character_cell.middle_x(from),
            top: character_cell.y(0.),
            right: character_cell.middle_x(to),
            bottom: character_cell.middle_y(-start),
        },
        Direction::Down => Rect {
            left: character_cell.middle_x(from),
            top: character_cell.middle_y(start),
            right: character_cell.middle_x(to),
            bottom: character_cell.y(1.),
        },
        Direction::Right => Rect {
            left: character_cell.middle_x(start),
            top: character_cell.middle_y(from),
            right: character_cell.x(1.),
            bottom: character_cell.middle_y(to),
        },
        Direction::Left => Rect {
            left: character_cell.x(0.),
            top: character_cell.middle_y(from),
            right: character_cell.middle_x(-start),
            bottom: character_cell.middle_y(to),
        },
    }
}

/// Which way a dashed line runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Across,
    Down,
}

/// The way and the weight of each group of dashed lines, which Unicode orders light across,
/// heavy across, light down and heavy down.
fn dashed_line(index: u32) -> (Axis, Weight) {
    match index {
        0 => (Axis::Across, Weight::Light),
        1 => (Axis::Across, Weight::Heavy),
        2 => (Axis::Down, Weight::Light),
        _ => (Axis::Down, Weight::Heavy),
    }
}

/// Draws `count` dashes spread evenly over the character cell, each half of its share, with half a
/// gap at each edge so that dashed lines keep their rhythm across character cells.
fn draw_dashes(
    character_cell: &CharacterCellPen,
    (axis, weight): (Axis, Weight),
    count: u32,
    emit: &mut impl FnMut(Shape),
) {
    let outer = weight.outer();
    for index in 0..count {
        let from = (index as f32 + 0.25) / count as f32;
        let to = (index as f32 + 0.75) / count as f32;
        let rect = match axis {
            Axis::Across => Rect {
                left: character_cell.x(from),
                top: character_cell.middle_y(-outer),
                right: character_cell.x(to),
                bottom: character_cell.middle_y(outer),
            },
            Axis::Down => Rect {
                left: character_cell.middle_x(-outer),
                top: character_cell.y(from),
                right: character_cell.middle_x(outer),
                bottom: character_cell.y(to),
            },
        };
        emit(Shape::Fill(rect));
    }
}

/// Draws a light arc from the edge toward `across` to the edge toward `down`. A quarter circle
/// joins the middles of the two light lines, as wide as the nearer edge allows, and straight
/// lines carry on to the edges.
fn draw_arc(
    character_cell: &CharacterCellPen,
    across: Direction,
    down: Direction,
    emit: &mut impl FnMut(Shape),
) {
    let middle_x = f32::midpoint(character_cell.middle_x(-1), character_cell.middle_x(1));
    let middle_y = f32::midpoint(character_cell.middle_y(-1), character_cell.middle_y(1));
    let half_line = (character_cell.middle_x(1) - character_cell.middle_x(-1)) / 2.;
    let (sign_x, edge_x) = if across == Direction::Right {
        (1., character_cell.x(1.))
    } else {
        (-1., character_cell.x(0.))
    };
    let (sign_y, edge_y) = if down == Direction::Down {
        (1., character_cell.y(1.))
    } else {
        (-1., character_cell.y(0.))
    };
    let radius = (edge_x - middle_x).abs().min((edge_y - middle_y).abs());
    let center = Point {
        x: middle_x + sign_x * radius,
        y: middle_y + sign_y * radius,
    };

    if (edge_x - center.x).abs() > f32::EPSILON {
        emit(Shape::Fill(Rect {
            left: center.x.min(edge_x),
            top: character_cell.middle_y(-1),
            right: center.x.max(edge_x),
            bottom: character_cell.middle_y(1),
        }));
    }
    if (edge_y - center.y).abs() > f32::EPSILON {
        emit(Shape::Fill(Rect {
            left: character_cell.middle_x(-1),
            top: center.y.min(edge_y),
            right: character_cell.middle_x(1),
            bottom: center.y.max(edge_y),
        }));
    }

    // From the point above or below the center, where the line across meets the circle,
    // a quarter turn toward the point beside the center, where the line down meets it.
    let start = (-sign_y).atan2(0.);
    let clockwise = (across == Direction::Left) == (down == Direction::Down);
    let turn = if clockwise { 1. } else { -1. } * std::f32::consts::FRAC_PI_2;
    emit(Shape::Polygon(Polygon::Arc(Arc {
        center,
        radius,
        half_line,
        start,
        turn,
    })));
}

/// The outline of a light arc: a quarter of a ring as thick as a light line. It keeps the
/// numbers that give its points instead of the points, so that a shape needs no list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arc {
    center: Point,
    /// The radius of the middle of the line.
    radius: f32,
    half_line: f32,
    /// The angle where the arc starts, in radians.
    start: f32,
    /// The angle the arc turns through, a quarter turn either way.
    turn: f32,
}

impl Arc {
    /// The points along the outer edge from the start, then back along the inner edge.
    pub(super) fn points(self) -> impl Iterator<Item = Point> {
        let at = move |radius: f32, step: usize| {
            let angle = self.start + self.turn * step as f32 / ARC_SEGMENTS as f32;
            Point {
                x: self.center.x + radius * angle.cos(),
                y: self.center.y + radius * angle.sin(),
            }
        };
        let outer = (0..=ARC_SEGMENTS).map(move |step| at(self.radius + self.half_line, step));
        let inner = (0..=ARC_SEGMENTS)
            .rev()
            .map(move |step| at(self.radius - self.half_line, step));
        outer.chain(inner)
    }
}

/// The corners of the character cell on whole device pixels: left, top, right, bottom.
fn corners(character_cell: &CharacterCellPen) -> (f32, f32, f32, f32) {
    (
        character_cell.x(0.),
        character_cell.y(0.),
        character_cell.x(1.),
        character_cell.y(1.),
    )
}

/// How far a light diagonal from corner to corner reaches along the top and bottom edges and
/// along the left and right edges, from the corner it runs through.
fn diagonal_reach(character_cell: &CharacterCellPen) -> (f32, f32) {
    let (left, top, right, bottom) = corners(character_cell);
    let (width, height) = (right - left, bottom - top);
    let length = width.hypot(height);
    let half_line = (character_cell.middle_x(1) - character_cell.middle_x(-1)) / 2.;
    (half_line * length / height, half_line * length / width)
}

/// The light diagonal from the lower left corner to the upper right one, cut at the character
/// cell's edges.
fn rising_diagonal(character_cell: &CharacterCellPen) -> [Point; 6] {
    let (left, top, right, bottom) = corners(character_cell);
    let (along_x, along_y) = diagonal_reach(character_cell);
    [
        (right - along_x, top),
        (right, top),
        (right, top + along_y),
        (left + along_x, bottom),
        (left, bottom),
        (left, bottom - along_y),
    ]
    .map(|(x, y)| Point { x, y })
}

/// The light diagonal from the upper left corner to the lower right one, cut at the character
/// cell's edges.
fn falling_diagonal(character_cell: &CharacterCellPen) -> [Point; 6] {
    let (left, top, right, bottom) = corners(character_cell);
    let (along_x, along_y) = diagonal_reach(character_cell);
    [
        (left, top),
        (left + along_x, top),
        (right, bottom - along_y),
        (right, bottom),
        (right - along_x, bottom),
        (left, top + along_y),
    ]
    .map(|(x, y)| Point { x, y })
}
