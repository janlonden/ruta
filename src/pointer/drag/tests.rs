//! Tests of what a move and a release do during an edge or title drag.

use super::*;
use crate::grid::{Direction, GridSize};
use crate::pointer::tests::three_terminals;

/// The terminals of `three_terminals` as an arrangement, on 480 by 240 pixels at (100, 50) in
/// the window, so each cell is 20 pixels square.
fn three() -> Arrangement {
    Arrangement::with_terminals(
        GridSize::new(24, 12).unwrap(),
        three_terminals(),
        Some(TerminalId(1)),
    )
    .unwrap()
}

const AREA: Area = Area {
    width: 480.,
    height: 240.,
};

const ORIGIN: Position = Position { x: 100., y: 50. };

fn at(x: f32, y: f32) -> Position {
    Position { x, y }
}

#[test]
fn dragging_an_edge_moves_it_to_the_nearest_cell_boundary() {
    let drag = Drag::Edge(Edge {
        id: TerminalId(1),
        side: Direction::Right,
    });
    let Moved::Arrangement(moved) = drag.moved(&three(), AREA, ORIGIN, at(100. + 289., 60.)) else {
        panic!("the edge didn't move");
    };
    assert_eq!(moved.grid().rect(TerminalId(1)).unwrap().width, 14);
}

#[test]
fn dragging_an_edge_to_where_it_is_changes_nothing() {
    let drag = Drag::Edge(Edge {
        id: TerminalId(1),
        side: Direction::Right,
    });
    let moved = drag.moved(&three(), AREA, ORIGIN, at(100. + 242., 60.));
    assert_eq!(moved, Moved::Nothing);
}

#[test]
fn a_title_press_becomes_a_drag_only_after_the_pointer_moves_a_few_pixels() {
    let drag = Drag::title(TerminalId(1), at(150., 60.));
    let moved = drag.moved(&three(), AREA, ORIGIN, at(152., 61.));
    assert_eq!(moved, Moved::Nothing);
    let Moved::Drag(drag) = drag.moved(&three(), AREA, ORIGIN, at(155., 60.)) else {
        panic!("the title didn't start to move");
    };
    assert_eq!(drag.swap_target(), None);
}

#[test]
fn a_dragged_title_targets_the_other_terminal_under_the_pointer() {
    let drag = Drag::title(TerminalId(1), at(150., 60.));
    let Moved::Drag(drag) = drag.moved(&three(), AREA, ORIGIN, at(100. + 400., 50. + 200.)) else {
        panic!("the title didn't move");
    };
    assert_eq!(drag.swap_target(), Some(TerminalId(3)));
    let Moved::Drag(drag) = drag.moved(&three(), AREA, ORIGIN, at(110., 60.)) else {
        panic!("the title didn't move");
    };
    assert_eq!(
        drag.swap_target(),
        None,
        "the dragged terminal itself is no target"
    );
}

#[test]
fn a_moving_title_keeps_moving_below_the_threshold() {
    let drag = Drag::title(TerminalId(1), at(150., 60.));
    let Moved::Drag(drag) = drag.moved(&three(), AREA, ORIGIN, at(100. + 400., 60.)) else {
        panic!("the title didn't move");
    };
    let moved = drag.moved(&three(), AREA, ORIGIN, at(151., 60.));
    assert!(matches!(moved, Moved::Drag(_)));
}

#[test]
fn dropping_a_title_on_another_terminal_swaps_the_two() {
    let drag = Drag::title(TerminalId(1), at(150., 60.));
    let Moved::Drag(drag) = drag.moved(&three(), AREA, ORIGIN, at(100. + 400., 60.)) else {
        panic!("the title didn't move");
    };
    let swapped = drag.dropped(&three()).unwrap();
    assert_eq!(
        swapped.grid().rect(TerminalId(2)),
        three().grid().rect(TerminalId(1))
    );
}

#[test]
fn dropping_a_title_that_never_moved_or_an_edge_changes_nothing() {
    let title = Drag::title(TerminalId(1), at(150., 60.));
    assert_eq!(title.dropped(&three()), None);
    let edge = Drag::Edge(Edge {
        id: TerminalId(1),
        side: Direction::Right,
    });
    assert_eq!(edge.dropped(&three()), None);
}
