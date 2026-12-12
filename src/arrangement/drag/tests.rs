//! Tests of the edge and title drags on an arrangement.

use crate::arrangement::Arrangement;
use crate::grid::tests::rect;
use crate::grid::{CellShape, Direction, GridSize, TerminalId};

/// Two terminals side by side, each 12 columns wide.
fn two() -> (Arrangement, TerminalId, TerminalId) {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, left) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.open(CellShape::SQUARE).unwrap();
    (arrangement, left, right)
}

#[test]
fn an_edge_moves_to_the_line_it_is_dragged_to() {
    let (arrangement, left, right) = two();
    let arrangement = arrangement
        .move_edge_to(left, Direction::Right, 16)
        .unwrap();
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 16, 12)));
    assert_eq!(arrangement.grid().rect(right), Some(rect(16, 0, 8, 12)));

    let arrangement = arrangement.move_edge_to(right, Direction::Left, 9).unwrap();
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 9, 12)));
    assert_eq!(arrangement.grid().rect(right), Some(rect(9, 0, 15, 12)));
}

#[test]
fn an_edge_dragged_past_the_smallest_size_stops_at_it() {
    let (arrangement, left, right) = two();
    let arrangement = arrangement
        .move_edge_to(left, Direction::Right, 23)
        .unwrap();
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 20, 12)));
    assert_eq!(arrangement.grid().rect(right), Some(rect(20, 0, 4, 12)));

    assert_eq!(arrangement.move_edge_to(left, Direction::Right, 24), None);
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 20, 12)));
}

#[test]
fn an_edge_drag_step_keeps_the_titles_without_copying_them() {
    let (arrangement, left, right) = two();
    let arrangement = arrangement.started(left, "zsh", None).unwrap();
    let arrangement = arrangement.started(right, "fish", Some("logs")).unwrap();
    // The first step moves the edge in one go, and the second goes one cell at a time
    // because the right terminal would shrink below its smallest size.
    let moved = arrangement
        .move_edge_to(left, Direction::Right, 16)
        .unwrap();
    let stopped = moved.move_edge_to(left, Direction::Right, 23).unwrap();
    for after in [&moved, &stopped] {
        assert!(after.shares_statuses_with(&arrangement));
        assert_eq!(after.status(left), arrangement.status(left));
        assert_eq!(after.status(right), arrangement.status(right));
    }
}

#[test]
fn an_edge_dragged_to_its_own_line_does_not_move() {
    let (arrangement, left, _) = two();
    assert_eq!(arrangement.move_edge_to(left, Direction::Right, 12), None);
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 12, 12)));
}

#[test]
fn the_border_of_the_grid_does_not_move() {
    let (arrangement, left, _) = two();
    assert_eq!(arrangement.move_edge_to(left, Direction::Left, 3), None);
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 12, 12)));
}

#[test]
fn swap_exchanges_two_rectangles_and_keeps_the_focus() {
    let (arrangement, left, right) = two();
    let arrangement = arrangement.move_edge_to(left, Direction::Right, 8).unwrap();
    let arrangement = arrangement.swap(left, right).unwrap();
    assert_eq!(arrangement.grid().rect(left), Some(rect(8, 0, 16, 12)));
    assert_eq!(arrangement.grid().rect(right), Some(rect(0, 0, 8, 12)));
    assert_eq!(arrangement.focused(), Some(right));
}

#[test]
fn swap_with_a_minimized_terminal_is_refused() {
    let (arrangement, left, right) = two();
    let arrangement = arrangement.minimize(right, None).unwrap();
    assert!(arrangement.swap(left, right).is_err());
    assert_eq!(arrangement.grid().rect(left), Some(rect(0, 0, 24, 12)));
}
