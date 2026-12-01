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

#[test]
fn an_empty_list_keeps_the_index() {
    assert_eq!(next(0, 0), 0);
    assert_eq!(previous(0, 0), 0);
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
fn the_rows_shown_start_at_the_top_until_the_selection_passes_the_last_visible_row() {
    assert_eq!(first_visible(0, 30, 12), 0);
    assert_eq!(first_visible(11, 30, 12), 0);
    assert_eq!(first_visible(12, 30, 12), 1);
    assert_eq!(first_visible(29, 30, 12), 18);
}

#[test]
fn a_short_list_shows_every_row_from_the_first() {
    assert_eq!(first_visible(4, 5, 12), 0);
    assert_eq!(first_visible(0, 0, 12), 0);
}
