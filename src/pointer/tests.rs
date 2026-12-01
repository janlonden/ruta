//! Tests of the map from a pointer position to an edge, a cell or a terminal.

use super::*;
use crate::grid::tests::rect;
use crate::grid::{GridSize, Rect};

/// Three terminals on a 24 by 12 grid. Terminal 1 covers the left half, 2 the top right
/// quarter and 3 the bottom right quarter.
pub(crate) fn three_terminals() -> [(TerminalId, Rect); 3] {
    [
        (TerminalId(1), rect(0, 0, 12, 12)),
        (TerminalId(2), rect(12, 0, 12, 6)),
        (TerminalId(3), rect(12, 6, 12, 6)),
    ]
}

/// The grid of `three_terminals` on 480 by 240 pixels, so each cell is 20 pixels square.
fn three() -> (Grid, Area) {
    let grid = Grid::with_terminals(GridSize::new(24, 12).unwrap(), three_terminals()).unwrap();
    let area = Area {
        width: 480.,
        height: 240.,
    };
    (grid, area)
}

#[test]
fn a_position_maps_to_the_terminal_whose_cells_are_under_it() {
    let (grid, area) = three();
    assert_eq!(terminal_at(&grid, area, 10., 230.), Some(TerminalId(1)));
    assert_eq!(terminal_at(&grid, area, 470., 10.), Some(TerminalId(2)));
    assert_eq!(terminal_at(&grid, area, 241., 121.), Some(TerminalId(3)));
}

#[test]
fn outside_the_area_there_is_no_cell_and_no_terminal() {
    let (grid, area) = three();
    assert_eq!(cell_at(&grid, area, -1., 10.), None);
    assert_eq!(cell_at(&grid, area, 480., 10.), None);
    assert_eq!(cell_at(&grid, area, 10., 240.), None);
    assert_eq!(terminal_at(&grid, area, 10., -0.5), None);
    assert_eq!(cell_at(&grid, area, 479.9, 239.9), Some((23, 11)));
}

#[test]
fn a_hole_has_a_cell_but_no_terminal() {
    // Four terminals around a hole at columns 8 to 15 and rows 4 to 7.
    let grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [
            (TerminalId(1), rect(0, 0, 16, 4)),
            (TerminalId(2), rect(16, 0, 8, 8)),
            (TerminalId(3), rect(8, 8, 16, 4)),
            (TerminalId(4), rect(0, 4, 8, 8)),
        ],
    )
    .unwrap();
    let area = Area {
        width: 480.,
        height: 240.,
    };
    assert_eq!(cell_at(&grid, area, 200., 100.), Some((10, 5)));
    assert_eq!(terminal_at(&grid, area, 200., 100.), None);
}

fn edge(id: u64, side: Direction) -> Edge {
    Edge {
        id: TerminalId(id),
        side,
    }
}

#[test]
fn a_position_within_reach_of_a_shared_edge_maps_to_that_edge() {
    let (grid, area) = three();
    assert_eq!(
        edge_at(&grid, area, 237., 60., 5.),
        Some(edge(1, Direction::Right))
    );
    assert_eq!(
        edge_at(&grid, area, 244., 200., 5.),
        Some(edge(1, Direction::Right))
    );
    assert_eq!(
        edge_at(&grid, area, 360., 116., 5.),
        Some(edge(2, Direction::Down))
    );
    assert_eq!(
        edge_at(&grid, area, 360., 124., 5.),
        Some(edge(2, Direction::Down))
    );
}

#[test]
fn a_dragged_edge_snaps_to_the_nearest_cell_boundary_along_its_axis() {
    let (grid, area) = three();
    assert_eq!(snapped_line(&grid, area, Direction::Right, 249., 0.), 12);
    assert_eq!(snapped_line(&grid, area, Direction::Right, 251., 0.), 13);
    assert_eq!(snapped_line(&grid, area, Direction::Left, 31., 200.), 2);
    assert_eq!(snapped_line(&grid, area, Direction::Down, 0., 69.), 3);
    assert_eq!(snapped_line(&grid, area, Direction::Up, 470., 71.), 4);
}

#[test]
fn a_drag_past_the_area_snaps_to_its_border() {
    let (grid, area) = three();
    assert_eq!(snapped_line(&grid, area, Direction::Right, -50., 0.), 0);
    assert_eq!(snapped_line(&grid, area, Direction::Right, 900., 0.), 24);
    assert_eq!(snapped_line(&grid, area, Direction::Down, 0., 300.), 12);
}

#[test]
fn a_position_out_of_reach_of_every_edge_maps_to_none() {
    let (grid, area) = three();
    assert_eq!(edge_at(&grid, area, 234., 60., 5.), None);
    assert_eq!(edge_at(&grid, area, 360., 126., 5.), None);
    assert_eq!(edge_at(&grid, area, 100., 100., 5.), None);
}

#[test]
fn the_border_of_the_grid_is_not_an_edge_that_moves() {
    let (grid, area) = three();
    assert_eq!(edge_at(&grid, area, 1., 60., 5.), None);
    assert_eq!(edge_at(&grid, area, 479., 60., 5.), None);
    assert_eq!(edge_at(&grid, area, 100., 1., 5.), None);
    assert_eq!(edge_at(&grid, area, 100., 239., 5.), None);
}

#[test]
fn where_two_edges_meet_the_nearer_one_wins() {
    let (grid, area) = three();
    assert_eq!(
        edge_at(&grid, area, 242., 121., 5.),
        Some(edge(2, Direction::Down))
    );
    assert_eq!(
        edge_at(&grid, area, 241., 122., 5.),
        Some(edge(1, Direction::Right))
    );
}

#[test]
fn an_edge_beside_a_hole_belongs_to_the_terminal_on_the_other_side() {
    let grid = Grid::with_terminals(
        GridSize::new(24, 12).unwrap(),
        [
            (TerminalId(1), rect(0, 0, 16, 4)),
            (TerminalId(2), rect(16, 0, 8, 8)),
            (TerminalId(3), rect(8, 8, 16, 4)),
            (TerminalId(4), rect(0, 4, 8, 8)),
        ],
    )
    .unwrap();
    let area = Area {
        width: 480.,
        height: 240.,
    };
    assert_eq!(
        edge_at(&grid, area, 318., 120., 5.),
        Some(edge(2, Direction::Left))
    );
    assert_eq!(
        edge_at(&grid, area, 240., 158., 5.),
        Some(edge(3, Direction::Up))
    );
}
