//! Tests of what the pointer is on while the link modifier is held: when the line needs no
//! reading again, which link shows, and what the check of a path changes.

use super::*;
use crate::character_cells::{Column, Line};

/// The character cell at `column` of the first line of the screen.
fn at(column: usize) -> Point {
    Point::new(Line(0), Column(column))
}

/// A link to `target` over the columns `start` to `end` of the first line.
fn text_link(target: Target, start: usize, end: usize) -> TextLink {
    TextLink {
        target,
        start: at(start),
        end: at(end),
    }
}

fn url() -> TextLink {
    text_link(Target::Url("https://example.com".into()), 2, 20)
}

fn path() -> TextLink {
    text_link(Target::File(PathBuf::from("/work/ruta/src/grid.rs")), 2, 12)
}

#[test]
fn a_url_shows_at_once_and_a_path_waits_for_its_check() {
    assert_eq!(Hover::new(at(4), Some(url())).shown(), Some(&url()));
    assert_eq!(Hover::new(at(4), Some(path())).shown(), None);
    assert_eq!(Hover::new(at(4), None).shown(), None);
}

#[test]
fn a_path_shows_once_its_check_finds_a_file() {
    let hover = Hover::new(at(4), Some(path()));
    let checked = hover.checked(&path(), true).unwrap();
    assert_eq!(checked.shown(), Some(&path()));
}

#[test]
fn a_check_that_finds_no_file_or_comes_after_the_pointer_left_changes_nothing() {
    let hover = Hover::new(at(4), Some(path()));
    assert_eq!(hover.checked(&path(), false), None);
    let elsewhere = Hover::new(at(30), None);
    assert_eq!(elsewhere.checked(&path(), true), None);
}

#[test]
fn the_pointer_stays_on_a_link_or_a_path_anywhere_in_it() {
    for hover in [
        Hover::new(at(4), Some(url())),
        Hover::new(at(4), Some(path())),
    ] {
        assert!(hover.is_at(at(2)));
        assert!(hover.is_at(at(12)));
        assert!(!hover.is_at(at(21)));
    }
}

#[test]
fn the_pointer_stays_on_text_without_a_link_only_in_the_same_character_cell() {
    let hover = Hover::new(at(4), None);
    assert!(hover.is_at(at(4)));
    assert!(!hover.is_at(at(5)));
}
