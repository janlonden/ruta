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

/// A path link over the columns `start` to `end` of the first line.
fn path(file: &str, start: usize, end: usize) -> TextLink {
    let target = Target::File {
        path: PathBuf::from(file),
        position: None,
    };
    text_link(target, start, end)
}

/// The paths of `src/grid.rs:42`: the whole text, and the file without its line.
fn paths() -> Vec<TextLink> {
    vec![
        path("/work/ruta/src/grid.rs:42", 2, 15),
        path("/work/ruta/src/grid.rs", 2, 15),
    ]
}

/// The hover of the pointer at column 4 on `paths()`, which have the same paths from column 2
/// to column 12.
fn on_paths() -> Hover {
    Hover::new(at(4), paths(), at(2)..=at(12))
}

#[test]
fn a_url_shows_at_once_and_paths_wait_for_their_check() {
    assert_eq!(
        Hover::new(at(4), vec![url()], at(2)..=at(20)).shown(),
        Some(&url())
    );
    assert_eq!(on_paths().shown(), None);
    assert_eq!(on_paths().paths(), Some(paths().as_slice()));
    assert_eq!(Hover::new(at(4), Vec::new(), at(4)..=at(4)).shown(), None);
}

/// What a check of `paths()` found when the one at index `file` names a file.
fn found(file: usize) -> FoundPath {
    FoundPath::new(paths(), Some(file)).unwrap()
}

#[test]
fn the_path_that_the_check_finds_shows() {
    let checked = on_paths().checked(&found(1)).unwrap();
    assert_eq!(checked.shown(), Some(&paths()[1]));
}

#[test]
fn a_check_that_finds_no_file_or_comes_after_the_pointer_left_changes_nothing() {
    assert_eq!(FoundPath::new(paths(), None), None);
    let elsewhere = Hover::new(at(30), Vec::new(), at(30)..=at(30));
    assert_eq!(elsewhere.checked(&found(0)), None);
    let other = Hover::new(at(4), paths()[1..].to_vec(), at(2)..=at(12));
    assert_eq!(other.checked(&found(0)), None);
}

#[test]
fn a_found_path_stays_until_the_pointer_leaves_the_path_that_names_the_file() {
    // The file is `src/grid.rs` over the columns 2 to 15.
    assert_eq!(found(1).kept_at(Some(at(2))), Some(found(1)));
    assert_eq!(found(1).kept_at(Some(at(15))), Some(found(1)));
    assert_eq!(found(1).kept_at(Some(at(16))), None);
    assert_eq!(found(1).kept_at(None), None);
}

#[test]
fn the_pointer_stays_on_a_link_anywhere_in_it() {
    let hover = Hover::new(at(4), vec![url()], at(2)..=at(20));
    assert!(hover.is_at(at(2)));
    assert!(hover.is_at(at(20)));
    assert!(!hover.is_at(at(21)));
}

#[test]
fn the_pointer_stays_on_paths_only_where_the_same_paths_cover_it() {
    assert!(on_paths().is_at(at(2)));
    assert!(on_paths().is_at(at(12)));
    assert!(!on_paths().is_at(at(13)));
    assert!(!on_paths().is_at(at(1)));
}

#[test]
fn the_pointer_stays_on_text_without_a_link_only_in_the_same_character_cell() {
    let hover = Hover::new(at(4), Vec::new(), at(4)..=at(4));
    assert!(hover.is_at(at(4)));
    assert!(!hover.is_at(at(5)));
}
