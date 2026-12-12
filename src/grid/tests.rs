//! Tests of the grid: splits, holes, restores, resizes, swaps, neighbours and new sizes, and a
//! test that runs thousands of random operations. The builders here are `pub(crate)` for the
//! tests of the other modules that place terminals on a grid.

use std::collections::BTreeSet;

use super::*;
use crate::testing::Random;

/// The first terminal of a test.
pub(crate) const A: TerminalId = TerminalId(1);
/// The second terminal of a test.
pub(crate) const B: TerminalId = TerminalId(2);
/// The third terminal of a test.
pub(crate) const C: TerminalId = TerminalId(3);
/// The fourth terminal of a test.
pub(crate) const D: TerminalId = TerminalId(4);
/// The fifth terminal of a test.
pub(crate) const E: TerminalId = TerminalId(5);

/// A rectangle of cells from its left column, top row, width and height.
pub(crate) fn rect(x: u16, y: u16, width: u16, height: u16) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn each_side_of_a_rectangle_lies_on_the_cell_boundary_it_faces() {
    let r = rect(2, 3, 4, 5);
    assert_eq!(r.edge(Direction::Left), 2);
    assert_eq!(r.edge(Direction::Right), 6);
    assert_eq!(r.edge(Direction::Up), 3);
    assert_eq!(r.edge(Direction::Down), 8);
}

#[test]
fn the_first_terminal_covers_the_whole_grid() {
    let mut grid = Grid::new(GridSize::new(24, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 12)));
}

#[test]
fn a_new_terminal_splits_a_wide_focused_terminal_into_left_and_right_halves() {
    let mut grid = Grid::new(GridSize::new(24, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    grid = grid.add(B, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 12)));
    assert_eq!(grid.rect(B), Some(rect(12, 0, 12, 12)));
}

#[test]
fn a_new_terminal_splits_a_tall_focused_terminal_into_top_and_bottom_halves() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 8, 12)), (B, rect(8, 0, 16, 12))],
    )
    .unwrap();
    grid = grid.add(C, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 8, 6)));
    assert_eq!(grid.rect(C), Some(rect(0, 6, 8, 6)));
}

#[test]
fn an_odd_size_gives_the_extra_cell_to_the_focused_terminal() {
    let mut grid = Grid::new(GridSize::new(25, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    grid = grid.add(B, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 13, 12)));
    assert_eq!(grid.rect(B), Some(rect(13, 0, 12, 12)));
}

#[test]
fn a_new_terminal_is_refused_when_a_half_would_be_narrower_than_4_cells() {
    let start = [
        (A, rect(0, 0, 6, 4)),
        (B, rect(6, 0, 18, 12)),
        (D, rect(0, 4, 6, 8)),
    ];
    let grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    // A is 6 by 4, so it splits along its width into halves 3 cells wide.
    assert_eq!(
        grid.add(C, Some(A), CellShape::SQUARE),
        Err(Refusal::BelowSmallestSize)
    );
    assert_eq!(grid.rect(A), Some(rect(0, 0, 6, 4)));
    assert_eq!(grid.rect(C), None);
}

#[test]
fn a_terminal_2_cells_high_can_still_split_along_its_width() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 24, 2)), (B, rect(0, 2, 24, 10))],
    )
    .unwrap();
    grid = grid.add(C, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 2)));
    assert_eq!(grid.rect(C), Some(rect(12, 0, 12, 2)));
}

#[test]
fn a_square_terminal_splits_into_left_and_right_halves() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 12, 12)), (B, rect(12, 0, 12, 12))],
    )
    .unwrap();
    grid = grid.add(C, Some(B), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(B), Some(rect(12, 0, 6, 12)));
    assert_eq!(grid.rect(C), Some(rect(18, 0, 6, 12)));
}

#[test]
fn the_longer_side_is_measured_on_screen() {
    let grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 12, 12)), (B, rect(12, 0, 12, 12))],
    )
    .unwrap();
    // 12 by 12 cells of the default window are about 415 pixels wide and 650 high.
    let tall = grid.cell_shape(830., 650.);
    let split = grid.add(C, Some(B), tall).unwrap();
    assert_eq!(split.rect(B), Some(rect(12, 0, 12, 6)));
    assert_eq!(split.rect(C), Some(rect(12, 6, 12, 6)));
    // On a grid of 2000 by 600 pixels, 12 by 12 cells are 1000 pixels wide and 600 high.
    let wide = grid.cell_shape(2000., 600.);
    let split = grid.add(C, Some(B), wide).unwrap();
    assert_eq!(split.rect(B), Some(rect(12, 0, 6, 12)));
    assert_eq!(split.rect(C), Some(rect(18, 0, 6, 12)));
}

#[test]
fn a_new_terminal_needs_a_focused_terminal_in_the_grid_unless_the_grid_is_empty() {
    let mut grid = Grid::new(GridSize::new(24, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    assert_eq!(
        grid.add(B, None, CellShape::SQUARE),
        Err(Refusal::UnknownTerminal)
    );
    assert_eq!(
        grid.add(B, Some(C), CellShape::SQUARE),
        Err(Refusal::UnknownTerminal)
    );
    assert_eq!(
        grid.add(A, Some(A), CellShape::SQUARE),
        Err(Refusal::DuplicateTerminal)
    );
}

#[test]
fn a_grid_with_terminals_refuses_an_invalid_arrangement() {
    let refused = |terminals: Vec<(TerminalId, Rect)>| {
        Grid::with_terminals(GridSize::new(24, 12).unwrap(), terminals).err()
    };
    assert_eq!(
        refused(vec![(A, rect(20, 0, 5, 12))]),
        Some(Refusal::OutsideGrid)
    );
    assert_eq!(
        refused(vec![(A, rect(65533, 0, 4, 12))]),
        Some(Refusal::OutsideGrid)
    );
    assert_eq!(
        refused(vec![(A, rect(0, 65534, 24, 2))]),
        Some(Refusal::OutsideGrid)
    );
    assert_eq!(
        refused(vec![(A, rect(0, 0, 3, 12))]),
        Some(Refusal::BelowSmallestSize)
    );
    assert_eq!(
        refused(vec![(A, rect(0, 0, 24, 1))]),
        Some(Refusal::BelowSmallestSize)
    );
    assert_eq!(
        refused(vec![(A, rect(0, 0, 12, 12)), (B, rect(11, 0, 13, 12))]),
        Some(Refusal::Overlap)
    );
    assert_eq!(
        refused(vec![(A, rect(0, 0, 12, 12)), (A, rect(12, 0, 12, 12))]),
        Some(Refusal::DuplicateTerminal)
    );
    assert_eq!(GridSize::new(3, 12), None);
}

#[test]
fn a_grid_size_runs_from_one_terminal_of_the_smallest_size_to_200_cells_a_side() {
    assert_eq!(GridSize::new(3, 12), None);
    assert_eq!(GridSize::new(24, 1), None);
    assert_eq!(GridSize::new(201, 12), None);
    assert_eq!(GridSize::new(24, 201), None);
    assert!(GridSize::new(4, 2).is_some());
    assert!(GridSize::new(200, 200).is_some());
}

#[test]
fn removing_a_terminal_returns_its_rectangle_and_its_neighbour_grows_into_the_cells() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 12, 12)), (B, rect(12, 0, 12, 12))],
    )
    .unwrap();
    let removed;
    (grid, removed) = grid.remove(B).unwrap();
    assert_eq!(removed, rect(12, 0, 12, 12));
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 12)));
    assert_eq!(grid.rect(B), None);
    assert_eq!(grid.remove(B), None);
}

#[test]
fn two_neighbours_of_a_hole_share_it() {
    let start = [
        (A, rect(0, 0, 8, 12)),
        (B, rect(8, 0, 8, 12)),
        (C, rect(16, 0, 8, 12)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.remove(B).unwrap().0;
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 12)));
    assert_eq!(grid.rect(C), Some(rect(12, 0, 12, 12)));
}

#[test]
fn the_smallest_neighbour_of_a_hole_grows_first() {
    let start = [
        (A, rect(0, 0, 4, 12)),
        (B, rect(4, 0, 8, 12)),
        (C, rect(12, 0, 12, 12)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.remove(B).unwrap().0;
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 12)));
    assert_eq!(grid.rect(C), Some(rect(12, 0, 12, 12)));
}

#[test]
fn terminals_grow_up_and_down_into_a_hole() {
    let start = [
        (A, rect(0, 0, 24, 6)),
        (B, rect(0, 6, 12, 6)),
        (C, rect(12, 6, 12, 6)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.remove(A).unwrap().0;
    assert_eq!(grid.rect(B), Some(rect(0, 0, 12, 12)));
    assert_eq!(grid.rect(C), Some(rect(12, 0, 12, 12)));
}

/// Four terminals in a pinwheel around E, the centre one.
fn pinwheel() -> Grid {
    let start = [
        (A, rect(0, 0, 16, 4)),
        (B, rect(16, 0, 8, 8)),
        (C, rect(8, 8, 16, 4)),
        (D, rect(0, 4, 8, 8)),
        (E, rect(8, 4, 8, 4)),
    ];
    Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap()
}

#[test]
fn a_hole_that_four_terminals_surround_stays_open() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    assert_eq!(grid.rect(A), Some(rect(0, 0, 16, 4)));
    assert_eq!(grid.rect(B), Some(rect(16, 0, 8, 8)));
    assert_eq!(grid.rect(C), Some(rect(8, 8, 16, 4)));
    assert_eq!(grid.rect(D), Some(rect(0, 4, 8, 8)));
}

#[test]
fn the_next_new_terminal_takes_the_hole() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    grid = grid.add(TerminalId(6), Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(TerminalId(6)), Some(rect(8, 4, 8, 4)));
    assert_eq!(grid.rect(A), Some(rect(0, 0, 16, 4)));
}

#[test]
fn splitting_one_above_the_other_splits_the_focused_terminal_and_leaves_the_hole() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    grid = grid
        .split(TerminalId(6), Some(A), Split::OneAboveTheOther)
        .unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 16, 2)));
    assert_eq!(grid.rect(TerminalId(6)), Some(rect(0, 2, 16, 2)));
    assert!(grid.is_free(rect(8, 4, 8, 4), None));
}

#[test]
fn splitting_side_by_side_splits_the_focused_terminal_even_with_a_hole() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    grid = grid
        .split(TerminalId(6), Some(A), Split::SideBySide)
        .unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 8, 4)));
    // The right half sits on top of the hole, so it grows down into it.
    assert_eq!(grid.rect(TerminalId(6)), Some(rect(8, 0, 8, 8)));
}

#[test]
fn restoring_a_terminal_cuts_its_old_rectangle_out_of_the_terminals_that_grew_into_it() {
    let start = [
        (A, rect(0, 0, 8, 12)),
        (B, rect(8, 0, 8, 12)),
        (C, rect(16, 0, 8, 12)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    let (removed, old) = grid.remove(B).unwrap();
    grid = removed.restore(B, old, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 8, 12)));
    assert_eq!(grid.rect(B), Some(rect(8, 0, 8, 12)));
    assert_eq!(grid.rect(C), Some(rect(16, 0, 8, 12)));
}

#[test]
fn restoring_cuts_from_above_and_below() {
    let start = [
        (A, rect(0, 0, 24, 4)),
        (B, rect(0, 4, 24, 4)),
        (C, rect(0, 8, 24, 4)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    let (removed, old) = grid.remove(B).unwrap();
    grid = removed.restore(B, old, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 4)));
    assert_eq!(grid.rect(B), Some(rect(0, 4, 24, 4)));
    assert_eq!(grid.rect(C), Some(rect(0, 8, 24, 4)));
}

#[test]
fn restoring_a_terminal_into_a_hole_takes_the_hole() {
    let mut grid = pinwheel();
    let (removed, old) = grid.remove(E).unwrap();
    grid = removed.restore(E, old, Some(A), CellShape::SQUARE).unwrap();
    assert_eq!(grid.rect(E), Some(rect(8, 4, 8, 4)));
}

#[test]
fn restoring_splits_the_focused_terminal_when_the_cut_would_split_another_terminal_in_two() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 24, 6)), (B, rect(0, 6, 24, 6))],
    )
    .unwrap();
    grid = grid
        .restore(C, rect(8, 0, 8, 12), Some(A), CellShape::SQUARE)
        .unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 6)));
    assert_eq!(grid.rect(C), Some(rect(12, 0, 12, 6)));
    assert_eq!(grid.rect(B), Some(rect(0, 6, 24, 6)));
}

#[test]
fn restoring_splits_the_focused_terminal_when_the_cut_would_leave_a_terminal_too_small() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 10, 12)), (B, rect(10, 0, 14, 12))],
    )
    .unwrap();
    grid = grid
        .restore(C, rect(0, 0, 8, 12), Some(B), CellShape::SQUARE)
        .unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 10, 12)));
    assert_eq!(grid.rect(B), Some(rect(10, 0, 7, 12)));
    assert_eq!(grid.rect(C), Some(rect(17, 0, 7, 12)));
}

#[test]
fn restoring_splits_the_focused_terminal_when_the_old_rectangle_does_not_fit_the_grid() {
    let mut grid = Grid::new(GridSize::new(12, 6).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    grid = grid
        .restore(B, rect(12, 0, 12, 12), Some(A), CellShape::SQUARE)
        .unwrap();
    assert_eq!(grid.rect(B), Some(rect(6, 0, 6, 6)));
}

#[test]
fn restoring_a_terminal_that_is_in_the_grid_is_refused() {
    let mut grid = Grid::new(GridSize::new(24, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    assert_eq!(
        grid.restore(A, rect(0, 0, 12, 12), Some(A), CellShape::SQUARE),
        Err(Refusal::DuplicateTerminal)
    );
}

fn two_side_by_side() -> Grid {
    Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 12, 12)), (B, rect(12, 0, 12, 12))],
    )
    .unwrap()
}

#[test]
fn resizing_right_and_left_moves_the_right_edge_one_cell() {
    let mut grid = two_side_by_side();
    grid = grid.resize(A, Direction::Right).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 13, 12)));
    assert_eq!(grid.rect(B), Some(rect(13, 0, 11, 12)));
    grid = grid.resize(A, Direction::Left).unwrap();
    grid = grid.resize(A, Direction::Left).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 11, 12)));
    assert_eq!(grid.rect(B), Some(rect(11, 0, 13, 12)));
}

#[test]
fn resizing_down_and_up_moves_the_bottom_edge_one_cell() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 24, 6)), (B, rect(0, 6, 24, 6))],
    )
    .unwrap();
    grid = grid.resize(A, Direction::Down).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 7)));
    assert_eq!(grid.rect(B), Some(rect(0, 7, 24, 5)));
    grid = grid.resize(A, Direction::Up).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 6)));
}

#[test]
fn a_terminal_at_the_right_border_resizes_its_left_edge_the_way_the_arrow_points() {
    let mut grid = two_side_by_side();
    grid = grid.resize(B, Direction::Left).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 11, 12)));
    assert_eq!(grid.rect(B), Some(rect(11, 0, 13, 12)));
    grid = grid.resize(B, Direction::Right).unwrap();
    grid = grid.resize(B, Direction::Right).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 13, 12)));
    assert_eq!(grid.rect(B), Some(rect(13, 0, 11, 12)));
}

#[test]
fn a_terminal_at_the_bottom_border_resizes_its_top_edge_the_way_the_arrow_points() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 24, 6)), (B, rect(0, 6, 24, 6))],
    )
    .unwrap();
    grid = grid.resize(B, Direction::Up).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 5)));
    assert_eq!(grid.rect(B), Some(rect(0, 5, 24, 7)));
    grid = grid.resize(B, Direction::Down).unwrap();
    grid = grid.resize(B, Direction::Down).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 7)));
    assert_eq!(grid.rect(B), Some(rect(0, 7, 24, 5)));
}

#[test]
fn a_terminal_that_covers_the_grid_cannot_be_resized() {
    let mut grid = Grid::new(GridSize::new(24, 12).unwrap());
    grid = grid.add(A, None, CellShape::SQUARE).unwrap();
    assert_eq!(grid.resize(A, Direction::Right), Err(Refusal::OutsideGrid));
    assert_eq!(grid.resize(A, Direction::Up), Err(Refusal::OutsideGrid));
}

#[test]
fn the_moved_edge_extends_over_every_terminal_that_must_move_for_all_to_stay_rectangles() {
    let start = [
        (A, rect(0, 0, 12, 6)),
        (C, rect(0, 6, 12, 6)),
        (B, rect(12, 0, 12, 12)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.resize(A, Direction::Right).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 13, 6)));
    assert_eq!(grid.rect(C), Some(rect(0, 6, 13, 6)));
    assert_eq!(grid.rect(B), Some(rect(13, 0, 11, 12)));
}

#[test]
fn the_moved_edge_leaves_terminals_alone_that_need_not_move() {
    let start = [
        (A, rect(0, 0, 12, 6)),
        (B, rect(12, 0, 12, 6)),
        (C, rect(0, 6, 8, 6)),
        (D, rect(8, 6, 16, 6)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.resize(A, Direction::Right).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 13, 6)));
    assert_eq!(grid.rect(B), Some(rect(13, 0, 11, 6)));
    assert_eq!(grid.rect(C), Some(rect(0, 6, 8, 6)));
    assert_eq!(grid.rect(D), Some(rect(8, 6, 16, 6)));
}

#[test]
fn a_resize_below_the_smallest_size_is_refused() {
    let grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 4, 12)), (B, rect(4, 0, 20, 12))],
    )
    .unwrap();
    assert_eq!(
        grid.resize(A, Direction::Left),
        Err(Refusal::BelowSmallestSize)
    );
    assert_eq!(grid.rect(A), Some(rect(0, 0, 4, 12)));
    assert_eq!(grid.rect(B), Some(rect(4, 0, 20, 12)));
    let grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [(A, rect(0, 0, 24, 2)), (B, rect(0, 2, 24, 10))],
    )
    .unwrap();
    assert_eq!(
        grid.resize(A, Direction::Up),
        Err(Refusal::BelowSmallestSize)
    );
}

#[test]
fn moving_an_edge_by_several_cells_moves_it_on_both_sides() {
    let mut grid = two_side_by_side();
    grid = grid.move_edge(B, Direction::Left, -3).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 9, 12)));
    assert_eq!(grid.rect(B), Some(rect(9, 0, 15, 12)));
    grid = grid.move_edge(A, Direction::Right, 5).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 14, 12)));
    assert_eq!(grid.rect(B), Some(rect(14, 0, 10, 12)));
}

#[test]
fn an_edge_on_the_border_of_the_grid_cannot_move() {
    let grid = two_side_by_side();
    assert_eq!(
        grid.move_edge(A, Direction::Left, 1),
        Err(Refusal::OutsideGrid)
    );
    assert_eq!(
        grid.move_edge(B, Direction::Right, -1),
        Err(Refusal::OutsideGrid)
    );
    assert_eq!(
        grid.move_edge(A, Direction::Up, 1),
        Err(Refusal::OutsideGrid)
    );
    assert_eq!(
        grid.move_edge(C, Direction::Up, 1),
        Err(Refusal::UnknownTerminal)
    );
}

#[test]
fn swapping_two_terminals_exchanges_their_rectangles() {
    let start = [
        (A, rect(0, 0, 8, 12)),
        (B, rect(8, 0, 16, 6)),
        (C, rect(8, 6, 16, 6)),
    ];
    let mut grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    grid = grid.swap(A, C).unwrap();
    assert_eq!(grid.rect(A), Some(rect(8, 6, 16, 6)));
    assert_eq!(grid.rect(C), Some(rect(0, 0, 8, 12)));
    assert_eq!(grid.rect(B), Some(rect(8, 0, 16, 6)));
    assert_eq!(grid.swap(A, D), Err(Refusal::UnknownTerminal));
}

#[test]
fn the_neighbour_is_the_nearest_terminal_in_that_direction() {
    let start = [
        (A, rect(0, 0, 8, 12)),
        (B, rect(8, 0, 8, 12)),
        (C, rect(16, 0, 8, 12)),
    ];
    let grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    assert_eq!(grid.neighbour(A, Direction::Right), Some(B));
    assert_eq!(grid.neighbour(C, Direction::Left), Some(B));
    assert_eq!(grid.neighbour(A, Direction::Left), None);
    assert_eq!(grid.neighbour(A, Direction::Up), None);
    assert_eq!(grid.neighbour(A, Direction::Down), None);
    assert_eq!(grid.neighbour(D, Direction::Down), None);
}

#[test]
fn the_neighbour_of_a_tall_terminal_is_the_one_aligned_with_its_top() {
    let start = [
        (A, rect(0, 0, 12, 12)),
        (C, rect(12, 6, 12, 6)),
        (B, rect(12, 0, 12, 6)),
    ];
    let grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), start).unwrap();
    assert_eq!(grid.neighbour(A, Direction::Right), Some(B));
    assert_eq!(grid.neighbour(C, Direction::Left), Some(A));
    assert_eq!(grid.neighbour(B, Direction::Down), Some(C));
    assert_eq!(grid.neighbour(C, Direction::Up), Some(B));
}

#[test]
fn the_neighbour_across_a_hole_is_found() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    assert_eq!(grid.neighbour(A, Direction::Down), Some(D));
    assert_eq!(grid.neighbour(D, Direction::Right), Some(C));
}

#[test]
fn a_new_grid_size_scales_every_rectangle() {
    let mut grid = two_side_by_side();
    grid = grid.set_size(GridSize::new(12, 6).unwrap()).unwrap();
    assert_eq!((grid.columns(), grid.rows()), (12, 6));
    assert_eq!(grid.rect(A), Some(rect(0, 0, 6, 6)));
    assert_eq!(grid.rect(B), Some(rect(6, 0, 6, 6)));

    grid = grid.set_size(GridSize::new(36, 18).unwrap()).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 18, 18)));
    assert_eq!(grid.rect(B), Some(rect(18, 0, 18, 18)));
}

#[test]
fn a_smaller_grid_keeps_every_terminal_at_least_4_by_2() {
    // Scaled in proportion, B would be 10 * 5 / 24 = 2 cells wide and 12 * 3 / 12 = 1 cell
    // high.
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [
            (A, rect(0, 0, 19, 9)),
            (B, rect(19, 0, 5, 9)),
            (C, rect(0, 9, 24, 3)),
        ],
    )
    .unwrap();
    grid = grid.set_size(GridSize::new(10, 5).unwrap()).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 6, 3)));
    assert_eq!(grid.rect(B), Some(rect(6, 0, 4, 3)));
    assert_eq!(grid.rect(C), Some(rect(0, 3, 10, 2)));
}

#[test]
fn a_grid_size_that_the_terminals_do_not_fit_is_refused() {
    let mut grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [
            (A, rect(0, 0, 8, 12)),
            (B, rect(8, 0, 8, 12)),
            (C, rect(16, 0, 8, 12)),
        ],
    )
    .unwrap();
    let before: Vec<(TerminalId, Rect)> = grid.terminals().collect();
    assert_eq!(
        grid.set_size(GridSize::new(11, 12).unwrap()),
        Err(Refusal::BelowSmallestSize)
    );
    assert_eq!(GridSize::new(3, 12), None);
    assert_eq!((grid.columns(), grid.rows()), (24, 12));
    assert_eq!(grid.terminals().collect::<Vec<_>>(), before);

    grid = grid.set_size(GridSize::new(12, 2).unwrap()).unwrap();
    assert_eq!(grid.rect(C), Some(rect(8, 0, 4, 2)));
}

#[test]
fn a_new_grid_size_keeps_the_hole_that_four_terminals_surround() {
    let mut grid = pinwheel();
    grid = grid.remove(E).unwrap().0;
    grid = grid.set_size(GridSize::new(48, 24).unwrap()).unwrap();
    assert_eq!(grid.rect(A), Some(rect(0, 0, 32, 8)));
    assert_eq!(grid.rect(B), Some(rect(32, 0, 16, 16)));
    assert_eq!(grid.rect(C), Some(rect(16, 16, 32, 8)));
    assert_eq!(grid.rect(D), Some(rect(0, 8, 16, 16)));
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// Fails the test unless the grid follows the rules of `docs/design.md`, section "Grid and
/// terminals", and holds exactly the terminals `expected`. `context` names the step for the
/// failure message.
pub(crate) fn check_rules(grid: &Grid, expected: &BTreeSet<TerminalId>, context: &str) {
    let terminals: Vec<(TerminalId, Rect)> = grid.terminals().collect();
    let ids: BTreeSet<TerminalId> = terminals.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        &ids, expected,
        "a terminal was lost or added after {context}"
    );
    for (i, (id, rect)) in terminals.iter().enumerate() {
        assert!(
            rect.right() <= grid.columns() && rect.bottom() <= grid.rows(),
            "{id:?} {rect:?} is outside the grid after {context}"
        );
        assert!(
            rect.width >= 4 && rect.height >= 2,
            "{id:?} {rect:?} is below the smallest size after {context}"
        );
        for (other_id, other) in &terminals[i + 1..] {
            assert!(
                !overlaps(*rect, *other),
                "{id:?} {rect:?} overlaps {other_id:?} {other:?} after {context}"
            );
        }
        let grown = [
            Some(Rect {
                width: rect.width + 1,
                ..*rect
            }),
            rect.x.checked_sub(1).map(|x| Rect {
                x,
                width: rect.width + 1,
                ..*rect
            }),
            Some(Rect {
                height: rect.height + 1,
                ..*rect
            }),
            rect.y.checked_sub(1).map(|y| Rect {
                y,
                height: rect.height + 1,
                ..*rect
            }),
        ];
        for grown in grown.into_iter().flatten() {
            let fits = grown.right() <= grid.columns()
                && grown.bottom() <= grid.rows()
                && terminals
                    .iter()
                    .all(|(other_id, other)| other_id == id || !overlaps(grown, *other));
            assert!(
                !fits,
                "{id:?} {rect:?} could still grow into empty cells after {context}"
            );
        }
    }
}

#[test]
fn thousands_of_random_operations_keep_terminals_inside_the_grid_apart_and_all_there() {
    let directions = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];
    let sizes = [(24, 12), (24, 12), (24, 12), (13, 7), (40, 20), (8, 4)];
    let steps = crate::testing::cases(150, 3000);
    for (seed, (columns, rows)) in sizes.into_iter().enumerate() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (seed as u64 + 1));
        let mut grid = Grid::new(GridSize::new(columns, rows).unwrap());
        let mut in_grid: BTreeSet<TerminalId> = BTreeSet::new();
        let mut minimized: Vec<(TerminalId, Rect)> = Vec::new();
        let mut next_id = 1;
        for step in 0..steps {
            let ids: Vec<TerminalId> = in_grid.iter().copied().collect();
            let before: Vec<(TerminalId, Rect)> = grid.terminals().collect();
            let size_before = (grid.columns(), grid.rows());
            let focused = random.pick(&ids);
            let operation = random.below(10);
            let result = match (operation, focused) {
                (0 | 1, _) => {
                    let id = TerminalId(next_id);
                    next_id += 1;
                    let result = grid.add(id, focused, CellShape::SQUARE);
                    if result.is_ok() {
                        in_grid.insert(id);
                    }
                    result
                }
                (2, Some(id)) => {
                    let (removed, old) = grid
                        .remove(id)
                        .expect("a terminal in the grid can be removed");
                    in_grid.remove(&id);
                    minimized.push((id, old));
                    Ok(removed)
                }
                (3, _) if !minimized.is_empty() => {
                    let (id, old) = minimized.remove(random.below(minimized.len()));
                    let result = grid.restore(id, old, focused, CellShape::SQUARE);
                    match result {
                        Ok(_) => {
                            in_grid.insert(id);
                        }
                        Err(_) => minimized.push((id, old)),
                    }
                    result
                }
                (4, Some(id)) => grid.resize(id, random.pick(&directions).unwrap()),
                (5, Some(id)) => grid.move_edge(
                    id,
                    random.pick(&directions).unwrap(),
                    random.below(7) as i32 - 3,
                ),
                (6, Some(a)) => grid.swap(a, random.pick(&ids).unwrap()),
                (7, Some(id)) => {
                    if let Some(other) = grid.neighbour(id, random.pick(&directions).unwrap()) {
                        assert!(in_grid.contains(&other) && other != id);
                    }
                    Ok(grid.clone())
                }
                (8, _) => Ok(grid.distribute_evenly()),
                // Mostly small steps around the starting size, as an edited config file
                // would make, and now and then any size.
                (9, _) => {
                    let (columns, rows) = if random.below(4) == 0 {
                        (random.below(44) as u16, random.below(24) as u16)
                    } else {
                        (
                            (columns as usize + random.below(9) - 4) as u16,
                            (rows as usize + random.below(5) - 2) as u16,
                        )
                    };
                    let result = GridSize::new(columns, rows)
                        .ok_or(Refusal::BelowSmallestSize)
                        .and_then(|size| grid.set_size(size));
                    if let Ok(resized) = &result {
                        assert_eq!((resized.columns(), resized.rows()), (columns, rows));
                    }
                    result
                }
                _ => Ok(grid.clone()),
            };
            let refusal = result.as_ref().err();
            let context =
                format!("operation {operation} at step {step} of grid {seed} ({refusal:?})");
            if let Ok(changed) = result {
                grid = changed;
            } else {
                let after: Vec<(TerminalId, Rect)> = grid.terminals().collect();
                assert_eq!(
                    before, after,
                    "a refused change altered the grid after {context}"
                );
                assert_eq!(
                    size_before,
                    (grid.columns(), grid.rows()),
                    "a refused change altered the grid size after {context}"
                );
            }
            check_rules(&grid, &in_grid, &context);
        }
    }
}
