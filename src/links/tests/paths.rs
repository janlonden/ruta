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

/// The first path that the check tries at the character `index` of `text`, and its characters.
fn path_on(platform: Platform, text: &str, index: usize) -> Option<(PathBuf, Range<usize>)> {
    link_on(platform, &line(text), index).and_then(|link| match link.target {
        Target::File { path, .. } => Some((path, link.characters)),
        Target::Url(_) => None,
    })
}

/// A path link that the check found: its file, its characters and its line and column.
type FileLink = (PathBuf, Range<usize>, Option<Position>);

/// The path link at the character `index` of `text` when only `files` exist, as absolute paths.
fn file_at(text: &str, index: usize, files: &[&str]) -> Option<FileLink> {
    file_on(Platform::MacOs, text, index, files)
}

/// `file_at` in a terminal on `platform`.
fn file_on(platform: Platform, text: &str, index: usize, files: &[&str]) -> Option<FileLink> {
    let links = candidates_on(platform, &line(text), index)?.links;
    let found = |path: &Path| {
        if files.iter().any(|file| Path::new(file) == path) {
            Found::File
        } else {
            Found::Nothing
        }
    };
    let first = first_link(links.iter().map(|link| &link.target), found)?;
    match &links[first].target {
        Target::File { path, position } => {
            Some((path.clone(), links[first].characters.clone(), *position))
        }
        Target::Url(_) => None,
    }
}

/// A line and a column.
fn line_and_column(line: u32, column: u32) -> Position {
    Position {
        line,
        column: Some(column),
    }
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
    for space in [4, 16] {
        assert_eq!(
            file_at(text, space, &["/work/ruta/src/grid.rs"]),
            None,
            "{space}"
        );
    }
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
fn a_line_and_a_column_after_a_path_are_kept_with_the_link() {
    let grid = "/work/ruta/src/grid.rs";
    for (text, position) in [
        (
            "src/grid.rs:42",
            Some(Position {
                line: 42,
                column: None,
            }),
        ),
        ("src/grid.rs:42:7", Some(line_and_column(42, 7))),
        ("src/grid.rs:42:7: error", Some(line_and_column(42, 7))),
    ] {
        let characters = 0..text.find(": ").unwrap_or(text.len());
        for index in [3, 11, characters.end - 1] {
            assert_eq!(
                file_at(text, index, &[grid]),
                Some((PathBuf::from(grid), characters.clone(), position)),
                "{text} at {index}"
            );
        }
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
        at(&line("/etc/hosts"), 2, &places).map(|candidates| candidates.links[0].target.clone()),
        Some(Target::File {
            path: "/etc/hosts".into(),
            position: None
        })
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
fn on_windows_the_colon_after_a_drive_letter_is_part_of_the_path_and_a_line_after_it_is_kept() {
    let grid = r"C:\src\grid.rs";
    for (text, position) in [
        (
            r"C:\src\grid.rs:42",
            Some(Position {
                line: 42,
                column: None,
            }),
        ),
        (r"C:\src\grid.rs:42:7: error", Some(line_and_column(42, 7))),
    ] {
        let characters = 0..text.find(": ").unwrap_or(text.len());
        for index in [0, 1, 2, 13, 15] {
            assert_eq!(
                file_on(Platform::Windows, text, index, &[grid]),
                Some((PathBuf::from(grid), characters.clone(), position)),
                "{text} at {index}"
            );
        }
    }
}

#[test]
fn on_windows_a_colon_after_a_longer_name_is_part_of_the_path() {
    let text = r"ab:\c.txt";
    let whole = Path::new(FOLDER).join(text);
    let ab = Path::new(FOLDER).join("ab");
    let files = [whole.to_str().unwrap(), ab.to_str().unwrap()];
    assert_eq!(
        file_on(Platform::Windows, text, 0, &files),
        Some((whole.clone(), 0..9, None))
    );
    assert_eq!(
        file_on(Platform::Windows, text, 0, &files[1..]),
        Some((ab.clone(), 0..2, None))
    );
    assert_eq!(file_on(Platform::Windows, text, 2, &files[1..]), None);
}

#[test]
fn on_windows_the_colon_after_a_drive_letter_is_never_a_cut() {
    let c = Path::new(FOLDER).join("C");
    assert_eq!(
        file_on(
            Platform::Windows,
            r"C:\missing.txt",
            0,
            &[c.to_str().unwrap()]
        ),
        None
    );
    assert_eq!(
        file_on(Platform::Windows, r"C:\a.txt:42", 0, &[r"C:\a.txt"]),
        Some((
            PathBuf::from(r"C:\a.txt"),
            0..11,
            Some(Position {
                line: 42,
                column: None
            })
        ))
    );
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

// The path joins with std's `Path`, whose rules are the running system's. On Windows `C:\`
// starts an absolute path, so the test means something only where the terminal's platform
// and the system's agree.
#[cfg(not(windows))]
#[test]
fn on_macos_and_linux_a_drive_letter_starts_no_path() {
    assert_eq!(
        path_at(r"C:\Users\a.txt", 1),
        Some((PathBuf::from(r"/work/ruta/C:\Users\a.txt"), 0..14))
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
    let file = Target::File {
        path: "/work/ruta/a.md".into(),
        position: None,
    };
    assert!(is_link(&file, |_| Found::File));
    assert!(!is_link(&file, |_| Found::Folder));
    assert!(!is_link(&file, |_| Found::Nothing));
    let url = Target::Url("https://example.com".into());
    assert!(is_link(&url, |_| unreachable!("a URL needs no check")));
}

#[test]
fn a_file_name_with_a_colon_is_found_before_a_line_after_it() {
    let colon = "/work/ruta/notes 2026:12.md";
    let numbered = "/work/ruta/build:42";
    assert_eq!(
        file_at("see 'notes 2026:12.md' now", 12, &[colon]),
        Some((PathBuf::from(colon), 5..21, None))
    );
    assert_eq!(
        file_at("build:42", 2, &[numbered, "/work/ruta/build"]),
        Some((PathBuf::from(numbered), 0..8, None))
    );
}

#[test]
fn text_inside_quotes_or_backticks_is_one_path_with_its_spaces_and_colons() {
    let file = "/work/ruta/my notes: draft.md";
    for text in [
        "open 'my notes: draft.md' now",
        "open \"my notes: draft.md\" now",
        "open `my notes: draft.md` now",
    ] {
        for index in [6, 13, 15, 23] {
            assert_eq!(
                file_at(text, index, &[file]),
                Some((PathBuf::from(file), 6..24, None)),
                "{text} at {index}"
            );
        }
    }
}

#[test]
fn an_apostrophe_before_quotes_leaves_the_quoted_path_whole() {
    let file = "/work/ruta/a b.md";
    assert_eq!(
        file_at("it's in 'a b.md'", 10, &[file]),
        Some((PathBuf::from(file), 9..15, None))
    );
}

#[test]
fn a_backslash_before_a_space_is_a_space_in_the_path() {
    let file = "/work/ruta/my notes/to do.md";
    let text = r"cat my\ notes/to\ do.md now";
    for index in [4, 6, 7, 20] {
        assert_eq!(
            file_at(text, index, &[file]),
            Some((PathBuf::from(file), 4..23, None)),
            "{index}"
        );
    }
}

#[test]
fn a_path_with_spaces_and_no_quotes_is_found_from_any_of_its_words_and_spaces() {
    let file = "/work/ruta/my big notes.md:3";
    let text = "cat my big notes.md:3: done";
    for index in [4, 6, 7, 10, 11, 20] {
        assert_eq!(
            file_at(text, index, &["/work/ruta/my big notes.md"]),
            Some((
                PathBuf::from("/work/ruta/my big notes.md"),
                4..21,
                Some(Position {
                    line: 3,
                    column: None
                })
            )),
            "{index}"
        );
    }
    assert_eq!(
        file_at(text, 7, &[file]),
        Some((PathBuf::from(file), 4..21, None))
    );
}

#[test]
fn a_path_grows_over_at_most_4_spaces() {
    let four = "/work/ruta/a b c d e.md";
    assert_eq!(
        file_at("ls a b c d e.md", 3, &[four]),
        Some((PathBuf::from(four), 3..15, None))
    );
    let five = "/work/ruta/a b c d e f.md";
    assert_eq!(file_at("ls a b c d e f.md", 3, &[five]), None);
    assert_eq!(file_at("ls a b c d e f.md", 9, &[five]), None);
}

#[test]
fn the_word_under_the_pointer_wins_and_then_the_longest_text_around_it() {
    let files = [
        "/work/ruta/a.md",
        "/work/ruta/a.md b",
        "/work/ruta/x y",
        "/work/ruta/x y z",
    ];
    assert_eq!(
        file_at("a.md b", 1, &files),
        Some((PathBuf::from(files[0]), 0..4, None))
    );
    assert_eq!(
        file_at("a.md b", 5, &files),
        Some((PathBuf::from(files[1]), 0..6, None))
    );
    assert_eq!(
        file_at("x y z", 2, &files),
        Some((PathBuf::from(files[3]), 0..5, None))
    );
}

#[test]
fn every_character_around_the_pointer_that_the_candidates_name_has_the_same_candidates() {
    for text in [
        "src/a.rs:12:fn main() {",
        "cat my\\ big notes.md:3:7: done.",
        "it's in 'a b.md' or `c:d e`, see x y z w v u t",
        "--> src/main.rs:10:5",
    ] {
        let line = line(text);
        for index in 0..line.len() {
            let Some(candidates) = candidates_on(Platform::MacOs, &line, index) else {
                continue;
            };
            assert!(candidates.characters.contains(&index), "{text} at {index}");
            for other in candidates.characters.clone() {
                assert_eq!(
                    candidates_on(Platform::MacOs, &line, other).map(|other| other.links),
                    Some(candidates.links.clone()),
                    "{text} at {index} and {other}"
                );
            }
        }
    }
}
