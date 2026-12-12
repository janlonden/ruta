//! Tests of the text area of a terminal on the grid.

use super::*;
use crate::grid::GridSize;

const INSETS: TextInsets = TextInsets {
    gap: 3.,
    title_row: 30.,
    padding: 12.,
    padding_bottom: 10.,
};

/// A grid of 24 by 24 cells drawn 960 by 600 pixels, so a cell is 40 by 25 pixels.
fn grid() -> (Grid, Area) {
    let size = GridSize::new(24, 24).expect("24 by 24 is a grid size");
    let area = Area {
        width: 960.,
        height: 600.,
    };
    (Grid::new(size), area)
}

#[test]
fn the_text_of_a_terminal_lies_inside_the_gap_the_title_row_and_the_padding() {
    let (grid, area) = grid();
    let rect = Rect {
        x: 12,
        y: 0,
        width: 12,
        height: 24,
    };
    assert_eq!(
        INSETS.text_area(rect, &grid, area),
        Area {
            width: 480. - 6. - 24.,
            height: 600. - 6. - 30. - 10.,
        }
    );
}

#[test]
fn the_text_area_takes_the_share_of_the_grid_that_the_rectangle_covers() {
    let (grid, area) = grid();
    let rect = Rect {
        x: 0,
        y: 6,
        width: 6,
        height: 12,
    };
    assert_eq!(
        INSETS.text_area(rect, &grid, area),
        Area {
            width: 240. - 6. - 24.,
            height: 300. - 6. - 30. - 10.,
        }
    );
}
