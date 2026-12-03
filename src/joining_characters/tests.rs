//! Tests of the shapes of joining characters.

use super::*;

/// Character cells of 8 by 16 pixels from the window's corner, at one device pixel per pixel.
const PEN: Pen = Pen {
    left: 0.,
    top: 0.,
    character_cell: CharacterCellSize {
        width: 8.,
        height: 16.,
    },
    line: 1.,
    scale: 1.,
};

/// The character cells of SF Mono at 12 pixels on a 2x screen, from an origin off the pixel grid.
const SF_MONO: Pen = Pen {
    left: 13.3,
    top: 41.7,
    character_cell: CharacterCellSize {
        width: 7.418_0,
        height: 18.,
    },
    line: 1.,
    scale: 2.,
};

/// The shapes of `character` in the character cell at `column` and `row`, or `None` when it is not
/// a joining character.
fn shapes_at(character: char, column: usize, row: usize, pen: &Pen) -> Option<Vec<Shape>> {
    let mut shapes = Vec::new();
    draw(character, column, row, pen, |shape| shapes.push(shape)).then_some(shapes)
}

fn shapes(character: char) -> Vec<Shape> {
    shapes_at(character, 0, 0, &PEN).expect("a joining character")
}

fn fill(left: f32, top: f32, right: f32, bottom: f32) -> Shape {
    Shape::Fill(Rect {
        left,
        top,
        right,
        bottom,
    })
}

fn rect(shape: &Shape) -> Rect {
    match shape {
        Shape::Fill(rect) | Shape::Shade(rect, _) => *rect,
        Shape::Polygon(_) => panic!("{shape:?} is not a rectangle"),
    }
}

fn block_elements() -> impl Iterator<Item = char> {
    '\u{2580}'..='\u{259f}'
}

#[test]
fn the_upper_half_block_fills_the_top_half_of_the_character_cell() {
    assert_eq!(shapes('▀'), [fill(0., 0., 8., 8.)]);
}

#[test]
fn the_lower_blocks_grow_from_the_bottom_in_eighths() {
    assert_eq!(shapes('▁'), [fill(0., 14., 8., 16.)]);
    assert_eq!(shapes('▄'), [fill(0., 8., 8., 16.)]);
    assert_eq!(shapes('▇'), [fill(0., 2., 8., 16.)]);
    assert_eq!(shapes('█'), [fill(0., 0., 8., 16.)]);
}

#[test]
fn the_left_blocks_grow_from_the_left_in_eighths() {
    assert_eq!(shapes('▉'), [fill(0., 0., 7., 16.)]);
    assert_eq!(shapes('▌'), [fill(0., 0., 4., 16.)]);
    assert_eq!(shapes('▏'), [fill(0., 0., 1., 16.)]);
}

#[test]
fn the_right_and_upper_blocks_take_their_part_of_the_character_cell() {
    assert_eq!(shapes('▐'), [fill(4., 0., 8., 16.)]);
    assert_eq!(shapes('▔'), [fill(0., 0., 8., 2.)]);
    assert_eq!(shapes('▕'), [fill(7., 0., 8., 16.)]);
}

#[test]
fn a_quadrant_character_fills_each_of_its_quadrants() {
    let upper_left = || fill(0., 0., 4., 8.);
    let upper_right = || fill(4., 0., 8., 8.);
    let lower_left = || fill(0., 8., 4., 16.);
    let lower_right = || fill(4., 8., 8., 16.);
    assert_eq!(shapes('▘'), [upper_left()]);
    assert_eq!(shapes('▝'), [upper_right()]);
    assert_eq!(shapes('▖'), [lower_left()]);
    assert_eq!(shapes('▗'), [lower_right()]);
    assert_eq!(shapes('▛'), [upper_left(), upper_right(), lower_left()]);
    assert_eq!(shapes('▜'), [upper_left(), upper_right(), lower_right()]);
    assert_eq!(shapes('▙'), [upper_left(), lower_left(), lower_right()]);
    assert_eq!(shapes('▟'), [upper_right(), lower_left(), lower_right()]);
    assert_eq!(shapes('▚'), [upper_left(), lower_right()]);
    assert_eq!(shapes('▞'), [upper_right(), lower_left()]);
}

#[test]
fn a_shade_covers_the_whole_character_cell_at_its_opacity() {
    let character_cell = Rect {
        left: 0.,
        top: 0.,
        right: 8.,
        bottom: 16.,
    };
    assert_eq!(shapes('░'), [Shape::Shade(character_cell, Shade::Light)]);
    assert_eq!(shapes('▒'), [Shape::Shade(character_cell, Shade::Medium)]);
    assert_eq!(shapes('▓'), [Shape::Shade(character_cell, Shade::Dark)]);
    assert!(Shade::Light.opacity() < Shade::Medium.opacity());
    assert!(Shade::Medium.opacity() < Shade::Dark.opacity());
}

#[test]
fn every_block_element_is_a_joining_character() {
    for character in block_elements() {
        let shapes = shapes_at(character, 0, 0, &PEN);
        assert!(
            shapes.is_some_and(|shapes| !shapes.is_empty()),
            "U+{:04X}",
            character as u32
        );
    }
}

#[test]
fn text_and_braille_come_from_the_font() {
    for character in ['a', ' ', '-', '|', '⠿', '😀'] {
        assert_eq!(shapes_at(character, 0, 0, &PEN), None, "{character}");
    }
}

#[test]
fn every_edge_lands_on_a_whole_device_pixel() {
    for character in block_elements() {
        for shape in shapes_at(character, 5, 3, &SF_MONO).unwrap() {
            let rect = rect(&shape);
            for edge in [rect.left, rect.top, rect.right, rect.bottom] {
                let device = edge * SF_MONO.scale;
                assert!(
                    (device - device.round()).abs() < 1e-3,
                    "U+{:04X} has an edge at {edge}",
                    character as u32
                );
            }
        }
    }
}

#[test]
fn full_blocks_in_neighbouring_character_cells_meet_with_no_gap_or_overlap() {
    let full = |column, row| rect(&shapes_at('█', column, row, &SF_MONO).unwrap()[0]);
    for column in 0..40 {
        for row in 0..20 {
            assert_eq!(full(column, row).right, full(column + 1, row).left);
            assert_eq!(full(column, row).bottom, full(column, row + 1).top);
        }
    }
}

#[test]
fn every_block_element_stays_inside_its_full_block() {
    let (column, row) = (7, 2);
    let full = rect(&shapes_at('█', column, row, &SF_MONO).unwrap()[0]);
    for character in block_elements() {
        for shape in shapes_at(character, column, row, &SF_MONO).unwrap() {
            let rect = rect(&shape);
            assert!(
                rect.left >= full.left
                    && rect.top >= full.top
                    && rect.right <= full.right
                    && rect.bottom <= full.bottom
                    && rect.left < rect.right
                    && rect.top < rect.bottom,
                "U+{:04X} draws {rect:?} outside {full:?}",
                character as u32
            );
        }
    }
}

/// Square character cells of 9 pixels, so a light line has the same number of pixels on each
/// side of it.
const SQUARE: Pen = Pen {
    left: 0.,
    top: 0.,
    character_cell: CharacterCellSize {
        width: 9.,
        height: 9.,
    },
    line: 1.,
    scale: 1.,
};

fn box_drawing() -> impl Iterator<Item = char> {
    '\u{2500}'..='\u{257f}'
}

/// Whether a shape covers the point.
fn covers(shape: &Shape, x: f32, y: f32) -> bool {
    match shape {
        Shape::Fill(rect) | Shape::Shade(rect, _) => {
            rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom
        }
        Shape::Polygon(polygon) => {
            let points: Vec<Point> = polygon.points().collect();
            // A ray to the right crosses the outline an odd number of times from inside.
            let edges = points.iter().zip(points.iter().cycle().skip(1));
            edges
                .filter(|(a, b)| {
                    (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)
                })
                .count()
                % 2
                == 1
        }
    }
}

/// The character drawn in a `SQUARE` character cell, one line of text for each row of pixels, with
/// `#` for a pixel whose middle a shape covers.
fn picture(character: char) -> Vec<String> {
    let shapes = shapes_at(character, 0, 0, &SQUARE).expect("a joining character");
    (0..9)
        .map(|y| {
            (0..9)
                .map(|x| {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    if shapes.iter().any(|shape| covers(shape, x, y)) {
                        '#'
                    } else {
                        '.'
                    }
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_light_line_runs_through_the_middle_from_edge_to_edge() {
    #[rustfmt::skip]
    assert_eq!(picture('─'), [
        ".........",
        ".........",
        ".........",
        ".........",
        "#########",
        ".........",
        ".........",
        ".........",
        ".........",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('│'), [
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
    ]);
}

#[test]
fn a_heavy_line_is_twice_as_thick_as_a_light_one() {
    #[rustfmt::skip]
    assert_eq!(picture('━'), [
        ".........",
        ".........",
        ".........",
        ".........",
        "#########",
        "#########",
        ".........",
        ".........",
        ".........",
    ]);
}

#[test]
fn lines_that_meet_in_the_middle_make_a_square_corner_or_a_cross() {
    #[rustfmt::skip]
    assert_eq!(picture('┌'), [
        ".........",
        ".........",
        ".........",
        ".........",
        "....#####",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('┼'), [
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "#########",
        "....#....",
        "....#....",
        "....#....",
        "....#....",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('┥'), [
        "....#....",
        "....#....",
        "....#....",
        "....#....",
        "#####....",
        "#####....",
        "....#....",
        "....#....",
        "....#....",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╴'), [
        ".........",
        ".........",
        ".........",
        ".........",
        "#####....",
        ".........",
        ".........",
        ".........",
        ".........",
    ]);
}

#[test]
fn a_double_line_is_two_light_lines_with_a_light_line_of_space_between() {
    #[rustfmt::skip]
    assert_eq!(picture('═'), [
        ".........",
        ".........",
        ".........",
        "#########",
        ".........",
        "#########",
        ".........",
        ".........",
        ".........",
    ]);
}

#[test]
fn double_lines_turn_and_cross_with_an_inner_and_an_outer_line() {
    #[rustfmt::skip]
    assert_eq!(picture('╔'), [
        ".........",
        ".........",
        ".........",
        "...######",
        "...#.....",
        "...#.####",
        "...#.#...",
        "...#.#...",
        "...#.#...",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╬'), [
        "...#.#...",
        "...#.#...",
        "...#.#...",
        "####.####",
        ".........",
        "####.####",
        "...#.#...",
        "...#.#...",
        "...#.#...",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╠'), [
        "...#.#...",
        "...#.#...",
        "...#.#...",
        "...#.####",
        "...#.....",
        "...#.####",
        "...#.#...",
        "...#.#...",
        "...#.#...",
    ]);
}

#[test]
fn a_single_line_stops_at_the_near_line_of_a_double_one_or_crosses_both() {
    #[rustfmt::skip]
    assert_eq!(picture('╤'), [
        ".........",
        ".........",
        ".........",
        "#########",
        ".........",
        "#########",
        "....#....",
        "....#....",
        "....#....",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╕'), [
        ".........",
        ".........",
        ".........",
        "#####....",
        ".........",
        "#####....",
        "....#....",
        "....#....",
        "....#....",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╪'), [
        "....#....",
        "....#....",
        "....#....",
        "#########",
        "....#....",
        "#########",
        "....#....",
        "....#....",
        "....#....",
    ]);
}

#[test]
fn a_dashed_line_has_its_dashes_spread_evenly_over_the_character_cell() {
    #[rustfmt::skip]
    assert_eq!(picture('┄'), [
        ".........",
        ".........",
        ".........",
        ".........",
        ".#..#..#.",
        ".........",
        ".........",
        ".........",
        ".........",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('╎'), [
        ".........",
        "....#....",
        "....#....",
        ".........",
        ".........",
        ".........",
        "....#....",
        "....#....",
        ".........",
    ]);
}

#[test]
fn an_arc_leaves_the_character_cell_on_the_light_lines_it_joins() {
    for (character, right, bottom, left, top) in [
        ('╭', true, true, false, false),
        ('╮', false, true, true, false),
        ('╯', false, false, true, true),
        ('╰', true, false, false, true),
    ] {
        let picture = picture(character);
        let column = |x: usize| -> String {
            picture
                .iter()
                .map(|row| row.as_bytes()[x] as char)
                .collect()
        };
        let line = |touches: bool| if touches { "....#...." } else { "........." };
        assert_eq!(column(8), line(right), "{character} at the right edge");
        assert_eq!(picture[8], line(bottom), "{character} at the bottom edge");
        assert_eq!(column(0), line(left), "{character} at the left edge");
        assert_eq!(picture[0], line(top), "{character} at the top edge");
        assert_eq!(
            picture[4].as_bytes()[4],
            b'.',
            "{character} rounds its corner"
        );
    }
}

#[test]
fn a_diagonal_runs_from_corner_to_corner() {
    #[rustfmt::skip]
    assert_eq!(picture('╲'), [
        "#........",
        ".#.......",
        "..#......",
        "...#.....",
        "....#....",
        ".....#...",
        "......#..",
        ".......#.",
        "........#",
    ]);
    assert_eq!(picture('╳')[4], "....#....");
    assert_eq!(picture('╳')[0], "#.......#");
}

#[test]
fn every_box_drawing_character_is_a_joining_character_inside_its_character_cell() {
    let (column, row) = (7, 2);
    let full = rect(&shapes_at('█', column, row, &SF_MONO).unwrap()[0]);
    for character in box_drawing() {
        let shapes = shapes_at(character, column, row, &SF_MONO)
            .unwrap_or_else(|| panic!("U+{:04X}", character as u32));
        assert!(!shapes.is_empty(), "U+{:04X}", character as u32);
        let corners = shapes.iter().flat_map(|shape| match shape {
            Shape::Fill(rect) | Shape::Shade(rect, _) => {
                vec![(rect.left, rect.top), (rect.right, rect.bottom)]
            }
            Shape::Polygon(polygon) => polygon.points().map(|point| (point.x, point.y)).collect(),
        });
        for (x, y) in corners {
            assert!(
                full.left - 1e-3 <= x
                    && x <= full.right + 1e-3
                    && full.top - 1e-3 <= y
                    && y <= full.bottom + 1e-3,
                "U+{:04X} reaches ({x}, {y}) outside {full:?}",
                character as u32
            );
        }
    }
}

#[test]
fn box_lines_land_on_whole_device_pixels_and_meet_their_neighbours() {
    let line = |character, column, row| -> Vec<Rect> {
        shapes_at(character, column, row, &SF_MONO)
            .unwrap()
            .iter()
            .map(rect)
            .collect()
    };
    for character in ['─', '━', '│', '┃', '┼', '╋', '═', '║', '╬'] {
        for rect in line(character, 3, 5) {
            for edge in [rect.left, rect.top, rect.right, rect.bottom] {
                let device = edge * SF_MONO.scale;
                assert!(
                    (device - device.round()).abs() < 1e-3,
                    "{character} at {edge}"
                );
            }
        }
    }
    let lowest = |rects: &[Rect]| rects.iter().map(|rect| rect.bottom).fold(0., f32::max);
    let highest = |rects: &[Rect]| rects.iter().map(|rect| rect.top).fold(f32::MAX, f32::min);
    assert_eq!(lowest(&line('│', 3, 5)), highest(&line('│', 3, 6)));
    assert_eq!(line('│', 3, 5)[0].left, line('│', 3, 6)[0].left);
}

#[test]
fn a_solid_powerline_arrow_fills_the_character_cell_from_one_edge_to_a_point_on_the_other() {
    #[rustfmt::skip]
    assert_eq!(picture('\u{e0b0}'), [
        "#........",
        "###......",
        "#####....",
        "#######..",
        "#########",
        "#######..",
        "#####....",
        "###......",
        "#........",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('\u{e0b2}'), [
        "........#",
        "......###",
        "....#####",
        "..#######",
        "#########",
        "..#######",
        "....#####",
        "......###",
        "........#",
    ]);
}

#[test]
fn a_thin_powerline_arrow_is_a_light_line_from_the_corners_to_the_point() {
    #[rustfmt::skip]
    assert_eq!(picture('\u{e0b1}'), [
        "#........",
        ".##......",
        "...##....",
        ".....##..",
        ".......##",
        ".....##..",
        "...##....",
        ".##......",
        "#........",
    ]);
    #[rustfmt::skip]
    assert_eq!(picture('\u{e0b3}'), [
        "........#",
        "......##.",
        "....##...",
        "..##.....",
        "##.......",
        "..##.....",
        "....##...",
        "......##.",
        "........#",
    ]);
}

#[test]
fn every_powerline_arrow_stays_inside_its_character_cell() {
    let (column, row) = (7, 2);
    let full = rect(&shapes_at('█', column, row, &SF_MONO).unwrap()[0]);
    for character in '\u{e0b0}'..='\u{e0b3}' {
        let shapes = shapes_at(character, column, row, &SF_MONO).expect("a joining character");
        for shape in shapes {
            let Shape::Polygon(polygon) = shape else {
                panic!("U+{:04X} draws {shape:?}", character as u32);
            };
            for point in polygon.points() {
                assert!(
                    full.left <= point.x
                        && point.x <= full.right
                        && full.top <= point.y
                        && point.y <= full.bottom,
                    "U+{:04X} reaches {point:?} outside {full:?}",
                    character as u32
                );
            }
        }
    }
    assert_eq!(shapes_at('\u{e0b4}', 0, 0, &PEN), None);
}

#[test]
fn a_shape_holds_its_points_in_place_so_drawing_one_allocates_nothing() {
    // The paint draws the joining characters of every visible character cell on every frame
    // (`docs/rust-standards.md`, "Ownership and speed"). A type that owns heap memory needs a
    // drop, so this fails for a shape with a `Vec` or a `Box` in it.
    assert!(!std::mem::needs_drop::<Shape>());
}
