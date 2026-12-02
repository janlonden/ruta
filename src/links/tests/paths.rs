//! Tests of the paths in a terminal's line: where a path starts and ends, and what it resolves
//! to.

use super::*;

/// The file that the path at the character `index` of `text` names, and the characters of the
/// path.
fn path_at(text: &str, index: usize) -> Option<(PathBuf, Range<usize>)> {
    path_on(Platform::MacOs, text, index)
}

/// `path_at` in a terminal on Windows.
fn windows_path_at(text: &str, index: usize) -> Option<(PathBuf, Range<usize>)> {
    path_on(Platform::Windows, text, index)
}

fn path_on(platform: Platform, text: &str, index: usize) -> Option<(PathBuf, Range<usize>)> {
    link_on(platform, &line(text), index).and_then(|link| match link.target {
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
        platform: Platform::MacOs,
    };
    assert_eq!(at(&line("src/grid.rs"), 2, &places), None);
    assert_eq!(
        at(&line("/etc/hosts"), 2, &places).map(|link| link.target),
        Some(Target::File("/etc/hosts".into()))
    );
}

#[test]
fn on_windows_a_path_that_starts_with_a_drive_or_two_backslashes_is_absolute() {
    for written in [
        r"C:\Users\jan\a.txt",
        "c:/Users/jan/a.txt",
        r"\\server\share\a.txt",
    ] {
        let text = format!("open {written} now");
        let end = 5 + written.len();
        for index in 5..end {
            assert_eq!(
                windows_path_at(&text, index),
                Some((PathBuf::from(written), 5..end)),
                "{written} at {index}"
            );
        }
    }
}

#[test]
fn on_windows_the_colon_after_a_drive_letter_is_part_of_the_path_and_a_line_after_it_is_not() {
    for text in [r"C:\src\grid.rs:42", r"C:\src\grid.rs:42:7: error"] {
        for index in [0, 1, 2, 13] {
            assert_eq!(
                windows_path_at(text, index),
                Some((PathBuf::from(r"C:\src\grid.rs"), 0..14)),
                "{text} at {index}"
            );
        }
        assert_eq!(windows_path_at(text, 14), None, "{text}");
    }
}

#[test]
fn on_windows_a_colon_after_a_longer_name_still_ends_the_path() {
    assert_eq!(
        windows_path_at(r"ab:\c.txt", 0),
        Some((Path::new(FOLDER).join("ab"), 0..2))
    );
    assert_eq!(windows_path_at(r"ab:\c.txt", 2), None);
}

#[test]
fn on_windows_a_relative_path_with_backslashes_resolves_against_the_terminals_folder() {
    assert_eq!(
        windows_path_at(r"edit src\grid.rs now", 8),
        Some((Path::new(FOLDER).join(r"src\grid.rs"), 5..16))
    );
}

#[test]
fn on_windows_a_tilde_and_either_slash_resolves_against_the_home_folder() {
    for written in [r"~\notes\todo.md", "~/notes/todo.md"] {
        assert_eq!(
            windows_path_at(written, 4),
            Some((Path::new(HOME).join(&written[2..]), 0..15)),
            "{written}"
        );
    }
}

#[test]
fn on_macos_and_linux_a_drive_letter_starts_no_path() {
    assert_eq!(path_at(r"C:\Users\a.txt", 1), None);
    assert_eq!(
        path_at(r"C:\Users\a.txt", 0),
        Some((PathBuf::from("/work/ruta/C"), 0..1))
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
