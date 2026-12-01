//! These tests distribute the terminals of a 24 by 12 grid evenly.

use crate::grid::tests::{A, B, C, D, E, rect};
use crate::grid::{Grid, GridSize, Rect, TerminalId};

/// A 24 by 12 grid with the terminals of `start`, distributed evenly.
fn distributed(start: Vec<(TerminalId, Rect)>) -> Grid {
    Grid::with_terminals(GridSize::new(24, 12).unwrap(), start)
        .unwrap()
        .distribute_evenly()
}

#[test]
fn distributing_evenly_gives_terminals_in_a_row_equal_widths() {
    let grid = distributed(vec![
        (A, rect(0, 0, 4, 12)),
        (B, rect(4, 0, 12, 12)),
        (C, rect(16, 0, 8, 12)),
    ]);
    assert_eq!(grid.rect(A), Some(rect(0, 0, 8, 12)));
    assert_eq!(grid.rect(B), Some(rect(8, 0, 8, 12)));
    assert_eq!(grid.rect(C), Some(rect(16, 0, 8, 12)));
}

#[test]
fn distributing_evenly_gives_terminals_in_a_column_equal_heights() {
    let grid = distributed(vec![(A, rect(0, 0, 24, 3)), (B, rect(0, 3, 24, 9))]);
    assert_eq!(grid.rect(A), Some(rect(0, 0, 24, 6)));
    assert_eq!(grid.rect(B), Some(rect(0, 6, 24, 6)));
}

#[test]
fn distributing_evenly_keeps_every_terminal_where_it_is() {
    let grid = distributed(vec![
        (C, rect(0, 0, 4, 12)),
        (A, rect(4, 0, 12, 12)),
        (B, rect(16, 0, 8, 12)),
    ]);
    assert_eq!(grid.rect(C), Some(rect(0, 0, 8, 12)));
    assert_eq!(grid.rect(A), Some(rect(8, 0, 8, 12)));
    assert_eq!(grid.rect(B), Some(rect(16, 0, 8, 12)));
}

#[test]
fn an_uneven_distribution_makes_the_first_terminals_one_cell_larger() {
    let start = vec![
        (A, rect(0, 0, 4, 12)),
        (B, rect(4, 0, 4, 12)),
        (C, rect(8, 0, 4, 12)),
        (D, rect(12, 0, 4, 12)),
        (E, rect(16, 0, 8, 12)),
    ];
    let grid = distributed(start);
    let widths: Vec<u16> = [A, B, C, D, E]
        .iter()
        .map(|id| grid.rect(*id).unwrap().width)
        .collect();
    assert_eq!(widths, [5, 5, 5, 5, 4]);
    assert_eq!(grid.rect(E), Some(rect(20, 0, 4, 12)));
}

#[test]
fn a_terminal_that_spans_two_columns_gets_twice_the_width() {
    // A is one column on the left. On the right, B lies above C and D.
    let grid = distributed(vec![
        (A, rect(0, 0, 4, 12)),
        (B, rect(4, 0, 20, 4)),
        (C, rect(4, 4, 6, 8)),
        (D, rect(10, 4, 14, 8)),
    ]);
    assert_eq!(grid.rect(A), Some(rect(0, 0, 8, 12)));
    assert_eq!(grid.rect(B), Some(rect(8, 0, 16, 6)));
    assert_eq!(grid.rect(C), Some(rect(8, 6, 8, 6)));
    assert_eq!(grid.rect(D), Some(rect(16, 6, 8, 6)));
}

#[test]
fn rows_with_different_splits_are_evened_out_on_their_own() {
    let grid = distributed(vec![
        (A, rect(0, 0, 8, 6)),
        (B, rect(8, 0, 16, 6)),
        (C, rect(0, 6, 16, 6)),
        (D, rect(16, 6, 8, 6)),
    ]);
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 6)));
    assert_eq!(grid.rect(B), Some(rect(12, 0, 12, 6)));
    assert_eq!(grid.rect(C), Some(rect(0, 6, 12, 6)));
    assert_eq!(grid.rect(D), Some(rect(12, 6, 12, 6)));
}

#[test]
fn distributing_a_pinwheel_evens_out_its_columns_and_rows() {
    let start = vec![
        (A, rect(0, 0, 18, 3)),
        (B, rect(18, 0, 6, 9)),
        (C, rect(6, 9, 18, 3)),
        (D, rect(0, 3, 6, 9)),
        (E, rect(6, 3, 12, 6)),
    ];
    let grid = distributed(start);
    assert_eq!(grid.rect(A), Some(rect(0, 0, 16, 4)));
    assert_eq!(grid.rect(B), Some(rect(16, 0, 8, 8)));
    assert_eq!(grid.rect(C), Some(rect(8, 8, 16, 4)));
    assert_eq!(grid.rect(D), Some(rect(0, 4, 8, 8)));
    assert_eq!(grid.rect(E), Some(rect(8, 4, 8, 4)));
}

#[test]
fn distributing_closes_the_hole_that_four_terminals_surround() {
    let start = vec![
        (A, rect(0, 0, 18, 3)),
        (B, rect(18, 0, 6, 9)),
        (C, rect(6, 9, 18, 3)),
        (D, rect(0, 3, 6, 9)),
    ];
    let grid = distributed(start);
    // A pinwheel of four terminals has two terminals side by side in every row and column.
    assert_eq!(grid.rect(A), Some(rect(0, 0, 12, 6)));
    assert_eq!(grid.rect(B), Some(rect(12, 0, 12, 6)));
    assert_eq!(grid.rect(C), Some(rect(12, 6, 12, 6)));
    assert_eq!(grid.rect(D), Some(rect(0, 6, 12, 6)));
}

#[test]
fn distributing_never_makes_a_terminal_smaller_than_the_smallest_size() {
    // An arrangement from the randomized test, after many resizes. Its edges lie at 8
    // different columns, but a chain of touching terminals from left to right is at most 5
    // long, and from top to bottom at most 3 long.
    let start = vec![
        (A, rect(8, 0, 6, 4)),
        (B, rect(16, 8, 8, 4)),
        (C, rect(14, 0, 5, 4)),
        (D, rect(0, 0, 4, 6)),
        (E, rect(9, 4, 7, 6)),
        (TerminalId(6), rect(4, 10, 12, 2)),
        (TerminalId(7), rect(0, 6, 9, 4)),
        (TerminalId(8), rect(0, 10, 4, 2)),
        (TerminalId(9), rect(19, 0, 5, 8)),
        (TerminalId(10), rect(4, 0, 4, 6)),
    ];
    let grid = distributed(start);
    for (id, rect) in grid.terminals() {
        assert!(rect.width >= 4 && rect.height >= 2, "{id:?} is {rect:?}");
    }
    assert_eq!(grid.rect(D), Some(rect(0, 0, 5, 4)));
    assert_eq!(grid.rect(TerminalId(10)), Some(rect(5, 0, 5, 4)));
    assert_eq!(grid.rect(TerminalId(9)), Some(rect(20, 0, 4, 4)));
    assert_eq!(grid.rect(TerminalId(7)), Some(rect(0, 4, 10, 4)));
    assert_eq!(grid.rect(B), Some(rect(15, 4, 9, 8)));
}

#[test]
fn distributing_an_even_grid_changes_nothing() {
    let start = vec![
        (A, rect(0, 0, 12, 6)),
        (B, rect(12, 0, 12, 6)),
        (C, rect(0, 6, 24, 6)),
    ];
    let grid = distributed(start.clone());
    for (id, rect) in start {
        assert_eq!(grid.rect(id), Some(rect));
    }
    let empty = Grid::new(GridSize::new(24, 12).unwrap()).distribute_evenly();
    assert_eq!(empty.terminals().count(), 0);
}
