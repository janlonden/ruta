//! Tests of the shapes of joining characters.

use super::*;

/// Character cells of 8 by 16 pixels from the window's corner, at one device pixel per pixel.
const PEN: Pen = Pen {
    left: 0.,
    top: 0.,
    cell: CellSize {
        width: 8.,
        height: 16.,
    },
    line: 1.,
    scale: 1.,
};

/// The cells of SF Mono at 12 pixels on a 2x screen, from an origin off the pixel grid.
const SF_MONO: Pen = Pen {
    left: 13.3,
    top: 41.7,
    cell: CellSize {
        width: 7.418_0,
        height: 18.,
    },
    line: 1.,
    scale: 2.,
};

/// The shapes of `character` in the cell at `column` and `row`, or `None` when it is not a
/// joining character.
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
    }
}

fn block_elements() -> impl Iterator<Item = char> {
    '\u{2580}'..='\u{259f}'
}

#[test]
fn the_upper_half_block_fills_the_top_half_of_the_cell() {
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
fn the_right_and_upper_blocks_take_their_part_of_the_cell() {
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
fn a_shade_covers_the_whole_cell_at_its_opacity() {
    let cell = Rect {
        left: 0.,
        top: 0.,
        right: 8.,
        bottom: 16.,
    };
    assert_eq!(shapes('░'), [Shape::Shade(cell, Shade::Light)]);
    assert_eq!(shapes('▒'), [Shape::Shade(cell, Shade::Medium)]);
    assert_eq!(shapes('▓'), [Shape::Shade(cell, Shade::Dark)]);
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
fn full_blocks_in_neighbouring_cells_meet_with_no_gap_or_overlap() {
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
