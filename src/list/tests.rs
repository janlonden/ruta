//! Tests of the selection of a list and its answer to a key.

use super::*;

#[test]
fn the_selection_moves_down_one_and_wraps_from_the_last_to_the_first() {
    assert_eq!(next(0, 3), 1);
    assert_eq!(next(2, 3), 0);
}

#[test]
fn the_selection_moves_up_one_and_wraps_from_the_first_to_the_last() {
    assert_eq!(previous(2, 3), 1);
    assert_eq!(previous(0, 3), 2);
}

/// A list of three letters with a query that keeps the letters it is made of.
#[derive(Clone, Debug, Default, PartialEq)]
struct Letters {
    query: String,
    selected: usize,
}

const LETTERS: [char; 3] = ['a', 'b', 'c'];

impl List for Letters {
    type Choice = char;

    fn select_next(self) -> Letters {
        let selected = next(self.selected, LETTERS.len());
        Letters { selected, ..self }
    }

    fn select_previous(self) -> Letters {
        let selected = previous(self.selected, LETTERS.len());
        Letters { selected, ..self }
    }

    fn chosen(&self) -> Option<char> {
        LETTERS
            .into_iter()
            .filter(|letter| self.query.chars().all(|typed| typed == *letter))
            .nth(self.selected)
    }
}

#[test]
fn the_arrow_keys_move_the_selection_and_change_the_list() {
    let (letters, reply) = Letters::default().take(Key::Next);
    assert_eq!(reply, Reply::Changed);
    assert_eq!(letters.chosen(), Some('b'));
    let (letters, reply) = letters.take(Key::Previous);
    assert_eq!(reply, Reply::Changed);
    assert_eq!(letters.chosen(), Some('a'));
}

#[test]
fn enter_chooses_the_selected_entry_and_keeps_the_list() {
    let letters = Letters::default().select_next();
    let (after, reply) = letters.clone().take(Key::Confirm);
    assert_eq!(reply, Reply::Chosen('b'));
    assert_eq!(after, letters);
}

#[test]
fn enter_with_nothing_selected_does_nothing() {
    let letters = Letters {
        query: "x".into(),
        selected: 0,
    };
    let (_, reply) = letters.take(Key::Confirm);
    assert_eq!(reply, Reply::Ignored);
}

#[test]
fn escape_dismisses_the_list() {
    let (_, reply) = Letters::default().take(Key::Dismiss);
    assert_eq!(reply, Reply::Dismissed);
}

#[test]
fn a_scroll_moves_the_rows_shown_and_leaves_the_selection() {
    let selection = Selection::default().scrolled(3., 30);
    assert_eq!(selection.shown(30), 3..15);
    assert_eq!(selection.index(), 0);
    assert_eq!(selection.scrolled(-2., 30).shown(30), 1..13);
}

#[test]
fn a_scroll_stops_at_the_first_and_the_last_row() {
    let bottom = Selection::default().scrolled(100., 30);
    assert_eq!(bottom.shown(30), 18..30);
    assert_eq!(bottom.scrolled(1., 30).shown(30), 18..30);
    // One row up from the bottom moves at once, with no rows left over past the end.
    assert_eq!(bottom.scrolled(-1., 30).shown(30), 17..29);
    assert_eq!(bottom.scrolled(-100., 30).shown(30), 0..12);
}

#[test]
fn a_short_list_does_not_scroll() {
    assert_eq!(Selection::default().scrolled(3., 5).shown(5), 0..5);
    assert_eq!(Selection::default().scrolled(3., 0).shown(0), 0..0);
}

#[test]
fn small_steps_of_a_trackpad_add_up_to_whole_rows() {
    let selection = (0..5).fold(Selection::default(), |selection, _| {
        selection.scrolled(0.25, 30)
    });
    assert_eq!(selection.shown(30), 1..13);
    let back = (0..3).fold(selection, |selection, _| selection.scrolled(-0.5, 30));
    assert_eq!(back.shown(30), 0..12);
}

#[test]
fn the_rows_shown_start_at_the_top_until_the_selection_passes_the_last_visible_row() {
    let down =
        |count: usize| (0..count).fold(Selection::default(), |selection, _| selection.next(30));
    assert_eq!(down(11).shown(30), 0..12);
    assert_eq!(down(12).shown(30), 1..13);
    assert_eq!(down(29).shown(30), 18..30);
}

#[test]
fn an_arrow_key_after_a_scroll_moves_the_selection_from_where_it_was_and_shows_it() {
    let scrolled = Selection::default().scrolled(10., 30);
    let next = scrolled.next(30);
    assert_eq!(next.index(), 1);
    assert_eq!(next.shown(30), 1..13);
    let previous = scrolled.previous(30);
    assert_eq!(previous.index(), 29);
    assert_eq!(previous.shown(30), 18..30);
}

#[test]
fn a_selection_that_shows_stays_in_view_when_its_row_moves() {
    let selection = Selection::default().next(30).relocated(20, 40);
    assert_eq!(selection.index(), 20);
    assert_eq!(selection.shown(40), 9..21);
}

#[test]
fn a_selection_scrolled_out_of_view_keeps_the_rows_when_its_row_moves() {
    let selection = Selection::default().scrolled(15., 30).relocated(3, 40);
    assert_eq!(selection.index(), 3);
    assert_eq!(selection.shown(40), 15..27);
}

#[test]
fn an_arrow_key_in_an_empty_list_keeps_the_first_row() {
    assert_eq!(Selection::default().next(0), Selection::default());
    assert_eq!(Selection::default().previous(0), Selection::default());
}

#[test]
fn the_rows_shown_keep_their_positions_in_the_list() {
    let items = ["a", "b", "c", "d"];
    let shown: Vec<_> = shown_rows(items, 1..3).collect();
    assert_eq!(shown, [(1, "b"), (2, "c")]);
}

#[test]
fn a_scroll_that_stops_at_an_end_keeps_no_part_of_a_row_past_it() {
    let bottom = Selection::default().scrolled(100., 30).scrolled(0.5, 30);
    assert_eq!(bottom.scrolled(-1., 30).shown(30), 17..29);
    let top = Selection::default().scrolled(-0.5, 30);
    assert_eq!(top.scrolled(1., 30).shown(30), 1..13);
}

#[test]
fn an_arrow_key_drops_the_part_of_a_row_that_the_wheel_turned() {
    let after_key = Selection::default().scrolled(0.5, 30).next(30);
    assert_eq!(after_key.scrolled(0.5, 30).shown(30), 0..12);
}

#[test]
fn a_box_with_room_for_fewer_rows_shows_and_scrolls_only_those() {
    let selection = Selection::default().fitting(5, 20);
    assert_eq!(selection.shown(20), 0..5);
    let selection = (0..6).fold(selection, |selection, _| selection.next(20));
    assert_eq!(selection.index(), 6);
    assert_eq!(selection.shown(20), 2..7);
    assert_eq!(selection.scrolled(100., 20).shown(20), 15..20);
    assert_eq!(selection.cleared().shown(20), 0..5);
}

#[test]
fn a_selection_that_shows_stays_in_view_when_the_room_shrinks() {
    let selection = (0..10).fold(Selection::default(), |selection, _| selection.next(20));
    assert_eq!(selection.shown(20), 0..12);
    assert_eq!(selection.fitting(5, 20).shown(20), 6..11);
    assert_eq!(selection.fitting(50, 20).shown(20), 0..12);
}

#[test]
fn a_box_with_room_for_no_row_shows_one_also_of_a_list_with_headings() {
    let under_headings = Selection::default().with_headings(true);
    assert_eq!(under_headings.fitting(1, 20).shown(20), 0..2);
    assert_eq!(under_headings.fitting(0, 20).shown(20), 0..1);
    let selection = (0..6).fold(Selection::default(), |selection, _| selection.next(20));
    assert_eq!(selection.fitting(0, 20).shown(20), 6..7);
}
