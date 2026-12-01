//! Tests of where the focus keys, the preview and the sidebar move the keyboard.

use super::*;
use crate::grid::{GridSize, Split, TerminalId};
use crate::sidebar::View;

/// Two terminals side by side, with the right one focused.
fn side_by_side() -> (Arrangement, TerminalId, TerminalId) {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, left) = arrangement.open().unwrap();
    let (arrangement, right) = arrangement.split(Split::SideBySide).unwrap();
    (arrangement, left, right)
}

#[test]
fn a_focus_key_in_a_terminal_moves_the_focus_to_the_neighbour() {
    let (arrangement, left, _) = side_by_side();
    let FocusMove::Terminal(moved) =
        focus_towards(Keyboard::Grid, Direction::Left, &arrangement, true)
    else {
        panic!("the focus stayed");
    };
    assert_eq!(moved.focused(), Some(left));
}

#[test]
fn focus_left_on_the_left_edge_of_the_grid_moves_the_keyboard_to_the_shown_sidebar() {
    let (arrangement, left, _) = side_by_side();
    let arrangement = arrangement.focus(left).unwrap();
    let to = focus_towards(Keyboard::Grid, Direction::Left, &arrangement, true);
    assert_eq!(to, FocusMove::Sidebar);
}

#[test]
fn focus_left_on_the_left_edge_of_the_grid_does_nothing_while_the_sidebar_is_hidden() {
    let (arrangement, left, _) = side_by_side();
    let arrangement = arrangement.focus(left).unwrap();
    let to = focus_towards(Keyboard::Grid, Direction::Left, &arrangement, false);
    assert_eq!(to, FocusMove::Stay);
}

#[test]
fn another_focus_key_on_the_edge_of_the_grid_does_nothing() {
    let (arrangement, _, _) = side_by_side();
    let to = focus_towards(Keyboard::Grid, Direction::Up, &arrangement, true);
    assert_eq!(to, FocusMove::Stay);
}

#[test]
fn focus_right_in_the_sidebar_returns_the_keyboard_to_the_focused_terminal() {
    let (arrangement, _, _) = side_by_side();
    let to = focus_towards(Keyboard::Sidebar, Direction::Right, &arrangement, true);
    assert_eq!(to, FocusMove::FocusedTerminal);
}

#[test]
fn the_other_focus_keys_in_the_sidebar_and_every_focus_key_in_the_preview_do_nothing() {
    let (arrangement, _, _) = side_by_side();
    for direction in [Direction::Left, Direction::Up, Direction::Down] {
        let to = focus_towards(Keyboard::Sidebar, direction, &arrangement, true);
        assert_eq!(to, FocusMove::Stay, "{direction:?}");
    }
    for direction in [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ] {
        let to = focus_towards(Keyboard::Preview, direction, &arrangement, true);
        assert_eq!(to, FocusMove::Stay, "{direction:?}");
    }
}

#[test]
fn a_closed_preview_gives_the_keyboard_back_to_the_shown_sidebar_it_opened_from() {
    assert_eq!(after_preview(true, Opener::Sidebar), Keyboard::Sidebar);
}

#[test]
fn a_closed_preview_gives_the_keyboard_to_the_focused_terminal_otherwise() {
    assert_eq!(after_preview(false, Opener::Sidebar), Keyboard::Grid);
    assert_eq!(after_preview(true, Opener::FileSearch), Keyboard::Grid);
    assert_eq!(after_preview(false, Opener::FileSearch), Keyboard::Grid);
}

#[test]
fn hiding_the_sidebar_that_has_the_keyboard_gives_it_to_the_focused_terminal() {
    assert!(leaves_hidden_sidebar(Keyboard::Sidebar, false));
    assert!(!leaves_hidden_sidebar(Keyboard::Sidebar, true));
    assert!(!leaves_hidden_sidebar(Keyboard::Grid, false));
}

#[test]
fn a_view_of_the_sidebar_has_the_keyboard_only_while_the_sidebar_has_it_and_shows_that_view() {
    let has = |keyboard, current| view_has_keyboard(keyboard, current, View::ChangesList);
    assert!(has(Keyboard::Sidebar, View::ChangesList));
    assert!(!has(Keyboard::Sidebar, View::FileTree));
    assert!(!has(Keyboard::Grid, View::ChangesList));
    assert!(!has(Keyboard::Preview, View::ChangesList));
}

#[test]
fn a_box_over_the_grid_gives_the_keyboard_back_to_where_it_opened() {
    for was in [Keyboard::Grid, Keyboard::Sidebar, Keyboard::Preview] {
        assert_eq!(back_to(was, true, true), was);
    }
}

#[test]
fn a_box_gives_the_keyboard_to_the_terminal_when_its_part_closed_in_the_meantime() {
    assert_eq!(back_to(Keyboard::Sidebar, false, true), Keyboard::Grid);
    assert_eq!(back_to(Keyboard::Preview, true, false), Keyboard::Grid);
}

#[test]
fn a_box_and_the_preview_keep_the_keyboard_when_a_terminal_leaves() {
    let keeps = keeps_keyboard_when_terminal_leaves;
    assert!(keeps(Keyboard::Grid, true));
    assert!(keeps(Keyboard::Sidebar, true));
    assert!(keeps(Keyboard::Preview, false));
    assert!(!keeps(Keyboard::Grid, false));
    assert!(!keeps(Keyboard::Sidebar, false));
}
