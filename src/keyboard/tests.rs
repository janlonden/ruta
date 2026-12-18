//! Tests of where the focus keys and the sidebar move the keyboard.

use super::*;
use crate::grid::{CellShape, GridSize, Split, TerminalId};
use crate::preview::Place;
use crate::sidebar::View;

/// Two terminals side by side, with the right one focused.
fn side_by_side() -> (Arrangement, TerminalId, TerminalId) {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, left) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, right) = arrangement.split(Split::SideBySide).unwrap();
    (arrangement, left, right)
}

#[test]
fn a_focus_key_in_a_terminal_moves_the_focus_to_the_neighbour() {
    let (arrangement, left, _) = side_by_side();
    let FocusMove::Terminal(moved) =
        focus_towards(Keyboard::Grid, Direction::Left, &arrangement, true, None)
    else {
        panic!("the focus stayed");
    };
    assert_eq!(moved.focused(), Some(left));
}

#[test]
fn focus_left_on_the_left_edge_of_the_grid_moves_the_keyboard_to_the_shown_sidebar() {
    let (arrangement, left, _) = side_by_side();
    let arrangement = arrangement.focus(left).unwrap();
    let to = focus_towards(Keyboard::Grid, Direction::Left, &arrangement, true, None);
    assert_eq!(to, FocusMove::Sidebar);
}

#[test]
fn focus_left_on_the_left_edge_of_the_grid_does_nothing_while_the_sidebar_is_hidden() {
    let (arrangement, left, _) = side_by_side();
    let arrangement = arrangement.focus(left).unwrap();
    let to = focus_towards(Keyboard::Grid, Direction::Left, &arrangement, false, None);
    assert_eq!(to, FocusMove::Stay);
}

#[test]
fn another_focus_key_on_the_edge_of_the_grid_does_nothing() {
    let (arrangement, _, _) = side_by_side();
    let to = focus_towards(Keyboard::Grid, Direction::Up, &arrangement, true, None);
    assert_eq!(to, FocusMove::Stay);
}

#[test]
fn focus_right_in_the_sidebar_returns_the_keyboard_to_the_focused_terminal() {
    let (arrangement, _, _) = side_by_side();
    let to = focus_towards(
        Keyboard::Sidebar,
        Direction::Right,
        &arrangement,
        true,
        None,
    );
    assert_eq!(to, FocusMove::FocusedTerminal);
}

#[test]
fn the_other_focus_keys_in_the_sidebar_and_every_focus_key_in_the_preview_over_the_grid_do_nothing()
{
    let (arrangement, _, _) = side_by_side();
    let over = Some(Place::Over);
    for direction in [Direction::Left, Direction::Up, Direction::Down] {
        let to = focus_towards(Keyboard::Sidebar, direction, &arrangement, true, None);
        assert_eq!(to, FocusMove::Stay, "{direction:?}");
    }
    for direction in [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ] {
        let to = focus_towards(Keyboard::Preview, direction, &arrangement, true, over);
        assert_eq!(to, FocusMove::Stay, "{direction:?}");
    }
}

#[test]
fn focus_right_on_the_right_edge_of_the_grid_moves_the_keyboard_to_the_preview_beside_it() {
    let (arrangement, _, _) = side_by_side();
    let to = |preview| {
        focus_towards(
            Keyboard::Grid,
            Direction::Right,
            &arrangement,
            true,
            preview,
        )
    };
    assert_eq!(to(Some(Place::Beside)), FocusMove::Preview);
    assert_eq!(to(Some(Place::Over)), FocusMove::Stay);
    assert_eq!(to(None), FocusMove::Stay);
}

#[test]
fn focus_right_in_a_terminal_left_of_another_moves_to_it_also_with_the_preview_beside() {
    let (arrangement, left, right) = side_by_side();
    let arrangement = arrangement.focus(left).unwrap();
    let to = focus_towards(
        Keyboard::Grid,
        Direction::Right,
        &arrangement,
        true,
        Some(Place::Beside),
    );
    let FocusMove::Terminal(moved) = to else {
        panic!("the focus went to {to:?}");
    };
    assert_eq!(moved.focused(), Some(right));
}

#[test]
fn focus_left_in_the_preview_beside_the_grid_returns_the_keyboard_and_the_others_do_nothing() {
    let (arrangement, _, _) = side_by_side();
    let beside = Some(Place::Beside);
    let to = |direction| focus_towards(Keyboard::Preview, direction, &arrangement, true, beside);
    assert_eq!(to(Direction::Left), FocusMove::FocusedTerminal);
    for direction in [Direction::Right, Direction::Up, Direction::Down] {
        assert_eq!(to(direction), FocusMove::Stay, "{direction:?}");
    }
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
fn the_file_commands_act_on_the_sidebars_selection_only_beside_the_grid_or_without_a_preview() {
    for from in [Keyboard::Grid, Keyboard::Sidebar, Keyboard::Preview] {
        assert!(acts_on_selection(from, None), "{from:?}");
        assert!(!acts_on_selection(from, Some(Place::Over)), "{from:?}");
    }
    assert!(acts_on_selection(Keyboard::Sidebar, Some(Place::Beside)));
    assert!(!acts_on_selection(Keyboard::Grid, Some(Place::Beside)));
    assert!(!acts_on_selection(Keyboard::Preview, Some(Place::Beside)));
}
