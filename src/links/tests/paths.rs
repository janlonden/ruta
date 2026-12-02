//! Tests of the paths in a terminal's line: where a path starts and ends, and what it resolves
//! to.

use super::*;

/// The file that the path at the character `index` of `text` names, and the characters of the
/// path.
fn path_at(text: &str, index: usize) -> Option<(PathBuf, Range<usize>)> {
    link_at(&line(text), index).and_then(|link| match link.target {
        Target::File(path) => Some((path, link.characters)),
        Target::Url(_) => None,
    })
}

#[test]
fn a_relative_path_resolves_against_the_terminals_folder() {
    let text = "edit src/grid.rs now";
    for index in 5..16 {
        assert_eq!(
            path_at(text, index),
            Some((PathBuf::from("/work/ruta/src/grid.rs"), 5..16)),
            "{index}"
        );
    }
    assert_eq!(path_at(text, 4), None);
    assert_eq!(path_at(text, 16), None);
}

#[test]
fn punctuation_that_ends_a_sentence_and_the_marks_around_a_path_are_left_out() {
    for text in [
        "see src/a.rs.",
        "see src/a.rs, then",
        "is it src/a.rs?",
        "see (src/a.rs)",
        "see [src/a.rs]",
        "see `src/a.rs`",
        "see 'src/a.rs'",
        "see \"src/a.rs\";",
        "see <src/a.rs>!",
        "see “src/a.rs”",
    ] {
        let start = text
            .char_indices()
            .position(|(byte, _)| text[byte..].starts_with("src"))
            .unwrap();
        assert_eq!(
            path_at(text, start + 2),
            Some((PathBuf::from("/work/ruta/src/a.rs"), start..start + 8)),
            "{text}"
        );
    }
}

#[test]
fn punctuation_alone_is_no_path() {
    assert_eq!(path_at("see ...", 5), None);
    assert_eq!(path_at("a , b", 2), None);
}

#[test]
fn a_line_and_a_column_after_a_path_are_not_part_of_it() {
    for text in [
        "src/grid.rs:42",
        "src/grid.rs:42:7",
        "src/grid.rs:42:7: error",
    ] {
        assert_eq!(
            path_at(text, 3),
            Some((PathBuf::from("/work/ruta/src/grid.rs"), 0..11)),
            "{text}"
        );
        assert_eq!(path_at(text, 11), None, "{text}");
    }
}

#[test]
fn an_absolute_path_stays_as_it_is() {
    assert_eq!(
        path_at("open /etc/hosts", 8),
        Some((PathBuf::from("/etc/hosts"), 5..15))
    );
}

#[test]
fn a_path_that_starts_with_a_tilde_and_a_slash_resolves_against_the_home_folder() {
    assert_eq!(
        path_at("~/notes/todo.md", 4),
        Some((PathBuf::from("/home/jan/notes/todo.md"), 0..15))
    );
}

#[test]
fn a_relative_path_is_no_path_while_the_terminals_folder_is_unknown() {
    let places = Places {
        folder: None,
        home: Path::new(HOME),
    };
    assert_eq!(at(&line("src/grid.rs"), 2, &places), None);
    assert_eq!(
        at(&line("/etc/hosts"), 2, &places).map(|link| link.target),
        Some(Target::File("/etc/hosts".into()))
    );
}

#[test]
fn a_url_is_a_url_and_not_a_path() {
    assert_eq!(
        link_at(&line("https://example.com/a"), 12).map(|link| link.target),
        Some(Target::Url("https://example.com/a".into()))
    );
}

#[test]
fn a_path_is_a_link_only_when_it_names_a_file() {
    let file = Target::File("/work/ruta/a.md".into());
    assert!(is_link(&file, |_| Found::File));
    assert!(!is_link(&file, |_| Found::Folder));
    assert!(!is_link(&file, |_| Found::Nothing));
    let url = Target::Url("https://example.com".into());
    assert!(is_link(&url, |_| unreachable!("a URL needs no check")));
}
