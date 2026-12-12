//! Zooming the focused terminal, and the changes that end the zoom.

use super::*;

/// An arrangement with two terminals side by side, the second focused.
fn two_terminals() -> (Arrangement, TerminalId, TerminalId) {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    (arrangement, first, second)
}

#[test]
fn zooming_zooms_the_focused_terminal_and_zooming_again_ends_it() {
    let (arrangement, _, second) = two_terminals();
    assert_eq!(arrangement.zoomed(), None);

    let zoomed = arrangement.toggle_zoom().unwrap();
    assert_eq!(zoomed.zoomed(), Some(second));
    assert_eq!(zoomed.grid(), arrangement.grid());
    assert_eq!(zoomed.focused(), Some(second));

    let unzoomed = zoomed.toggle_zoom().unwrap();
    assert_eq!(unzoomed, arrangement);
}

#[test]
fn the_window_shows_only_the_zoomed_terminal_over_the_whole_grid() {
    let (arrangement, first, second) = two_terminals();
    let shown = |arrangement: &Arrangement| arrangement.shown().collect::<Vec<_>>();
    assert_eq!(
        shown(&arrangement),
        vec![(first, rect(0, 0, 12, 12)), (second, rect(12, 0, 12, 12))]
    );
    assert_eq!(
        shown(&arrangement.toggle_zoom().unwrap()),
        vec![(second, rect(0, 0, 24, 12))]
    );
}

#[test]
fn every_other_change_of_the_arrangement_ends_the_zoom() {
    let (arrangement, first, second) = two_terminals();
    let (with_minimized, third) = arrangement.open(CellShape::SQUARE).unwrap();
    let with_minimized = with_minimized.minimize(third, None).unwrap();
    let zoomed = with_minimized.toggle_zoom().unwrap();
    assert_eq!(zoomed.zoomed(), Some(second));

    let changes: Vec<(&str, Arrangement)> = vec![
        ("a focus move", zoomed.focus(first).unwrap()),
        (
            "a focus towards a neighbour",
            zoomed.focus_towards(Direction::Left).unwrap(),
        ),
        ("a new terminal", zoomed.open(CellShape::SQUARE).unwrap().0),
        ("a split", zoomed.split(Split::SideBySide).unwrap().0),
        ("a close", zoomed.close(first).unwrap()),
        (
            "a close of a minimized terminal",
            zoomed.close(third).unwrap(),
        ),
        ("a minimize", zoomed.minimize(first, None).unwrap()),
        (
            "a restore",
            zoomed.restore(third, CellShape::SQUARE).unwrap(),
        ),
        ("a swap", zoomed.swap_towards(Direction::Left).unwrap()),
        ("a resize", zoomed.resize(Direction::Left).unwrap()),
        ("distribute evenly", zoomed.distribute_evenly()),
    ];
    for (change, arrangement) in changes {
        assert_eq!(arrangement.zoomed(), None, "{change} ends the zoom");
    }
}

#[test]
fn focusing_the_zoomed_terminal_again_keeps_the_zoom() {
    let (arrangement, _, second) = two_terminals();
    let zoomed = arrangement.toggle_zoom().unwrap();
    assert_eq!(zoomed.focus(second).unwrap().zoomed(), Some(second));
}

#[test]
fn a_new_grid_size_from_the_config_file_keeps_the_zoom() {
    let (arrangement, _, second) = two_terminals();
    let zoomed = arrangement.toggle_zoom().unwrap();
    let resized = zoomed
        .set_grid_size(GridSize::new(30, 15).unwrap())
        .unwrap();
    assert_eq!(resized.zoomed(), Some(second));
}

#[test]
fn an_arrangement_without_a_focused_terminal_has_nothing_to_zoom() {
    assert_eq!(arrangement().toggle_zoom(), None);
}

#[test]
fn a_shell_exit_behind_the_zoom_keeps_it_and_an_exit_of_the_zoomed_terminal_ends_it() {
    let (arrangement, first, second) = two_terminals();
    let (with_minimized, third) = arrangement.open(CellShape::SQUARE).unwrap();
    let zoomed = with_minimized
        .minimize(third, None)
        .unwrap()
        .toggle_zoom()
        .unwrap();

    let after_behind = zoomed.exit(first).unwrap();
    assert_eq!(after_behind.zoomed(), Some(second));
    assert_eq!(on_grid(&after_behind), vec![second]);

    let after_minimized = zoomed.exit(third).unwrap();
    assert_eq!(after_minimized.zoomed(), Some(second));

    let after_zoomed = zoomed.exit(second).unwrap();
    assert_eq!(after_zoomed.zoomed(), None);
}

#[test]
fn no_edge_or_title_can_be_dragged_while_a_terminal_is_zoomed() {
    let (arrangement, _, _) = two_terminals();
    assert!(arrangement.can_drag());
    assert!(!arrangement.toggle_zoom().unwrap().can_drag());
}
