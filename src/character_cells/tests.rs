//! Tests of the map between pixels and character cells.

use super::*;

const CHARACTER_CELL: CharacterCellSize = CharacterCellSize {
    width: 8.,
    height: 16.,
};

/// A selection of one character cell at the top left.
fn selection() -> Selection {
    let point = Point::new(Line(0), Column(0));
    Selection::new(SelectionType::Simple, point, Side::Left)
}

#[test]
fn the_terminal_size_counts_whole_character_cells() {
    assert_eq!(CHARACTER_CELL.terminal_size(100., 50.), (12, 3));
    assert_eq!(CHARACTER_CELL.terminal_size(96., 48.), (12, 3));
}

#[test]
fn a_tiny_terminal_still_has_two_columns_and_one_line() {
    assert_eq!(CHARACTER_CELL.terminal_size(0., 0.), (2, 1));
}

#[test]
fn the_pty_size_carries_the_columns_and_lines_and_the_character_cell_in_whole_pixels() {
    let character_cell = CharacterCellSize {
        width: 7.8,
        height: 18.,
    };
    assert_eq!(
        character_cell.pty_size(80, 24),
        Size {
            columns: 80,
            lines: 24,
            cell_width: 7,
            cell_height: 18,
        }
    );
}

#[test]
fn a_position_maps_to_the_character_cell_under_it_and_the_half_of_that_character_cell() {
    let size = (10, 5);
    assert_eq!(
        CHARACTER_CELL.point_at(17., 20., size, 0),
        (Point::new(Line(1), Column(2)), Side::Left)
    );
    assert_eq!(
        CHARACTER_CELL.point_at(21., 20., size, 0),
        (Point::new(Line(1), Column(2)), Side::Right)
    );
}

#[test]
fn a_position_outside_the_text_is_clamped_to_the_nearest_character_cell() {
    let size = (10, 5);
    assert_eq!(
        CHARACTER_CELL.point_at(-5., -5., size, 0),
        (Point::new(Line(0), Column(0)), Side::Left)
    );
    assert_eq!(
        CHARACTER_CELL.point_at(500., 500., size, 0),
        (Point::new(Line(4), Column(9)), Side::Right)
    );
}

#[test]
fn a_position_in_scrollback_maps_to_a_line_above_the_screen() {
    // Scrolled back by 3 lines, the top row of the view shows line -3 of the terminal.
    assert_eq!(
        CHARACTER_CELL.point_at(0., 0., (10, 5), 3),
        (Point::new(Line(-3), Column(0)), Side::Left)
    );
}

#[test]
fn clicks_choose_the_selection_type() {
    assert_eq!(selection_type(1), SelectionType::Simple);
    assert_eq!(selection_type(2), SelectionType::Semantic);
    assert_eq!(selection_type(3), SelectionType::Lines);
    assert_eq!(selection_type(4), SelectionType::Lines);
}

#[test]
fn a_shift_click_extends_the_selection_there_is() {
    assert_eq!(
        selection_press(Some(&selection()), true, 1),
        SelectionPress::Extend
    );
    assert_eq!(
        selection_press(Some(&selection()), true, 2),
        SelectionPress::Extend
    );
}

#[test]
fn a_single_click_clears_the_selection_and_anchors_a_drag() {
    assert_eq!(
        selection_press(Some(&selection()), false, 1),
        SelectionPress::Anchor
    );
    assert_eq!(selection_press(None, true, 1), SelectionPress::Anchor);
}

#[test]
fn a_double_or_triple_click_selects_a_word_or_lines() {
    assert_eq!(
        selection_press(None, false, 2),
        SelectionPress::Start(SelectionType::Semantic)
    );
    assert_eq!(
        selection_press(Some(&selection()), false, 3),
        SelectionPress::Start(SelectionType::Lines)
    );
}

#[test]
fn clearing_the_scrollback_lifts_the_cursors_line_to_the_top_of_the_main_screen() {
    assert_eq!(lines_above_cursor(Line(5), TermMode::empty()), 5);
    assert_eq!(lines_above_cursor(Line(0), TermMode::empty()), 0);
}

#[test]
fn clearing_the_scrollback_moves_no_line_of_the_alternate_screen() {
    assert_eq!(lines_above_cursor(Line(5), TermMode::ALT_SCREEN), 0);
}

#[test]
fn select_all_selects_whole_lines_from_the_top_of_the_scrollback_to_the_bottom_of_the_screen() {
    let selection = all_lines(Line(-300), Line(23));
    assert_eq!(selection.ty, SelectionType::Lines);
    assert!(selection.intersects_range(Line(-300)..=Line(-300)));
    assert!(selection.intersects_range(Line(23)..=Line(23)));
    assert!(!selection.intersects_range(..Line(-300)));
    assert!(!selection.intersects_range(Line(24)..));
}
