//! Tests of the text that a drop of paths on a terminal types.

use std::path::PathBuf;

use super::*;

fn typed(path: &str) -> Option<String> {
    dropped_paths(&[PathBuf::from(path)])
}

#[test]
fn a_dropped_path_is_typed_with_a_space_after_it() {
    assert_eq!(
        typed("/Users/jan/notes.txt").as_deref(),
        Some("/Users/jan/notes.txt ")
    );
}

#[test]
fn a_dropped_path_with_a_character_the_shell_reads_is_quoted() {
    assert_eq!(
        typed("/tmp/my notes.txt").as_deref(),
        Some("'/tmp/my notes.txt' ")
    );
    assert_eq!(typed("/tmp/$HOME").as_deref(), Some("'/tmp/$HOME' "));
    assert_eq!(typed("/tmp/it's").as_deref(), Some(r"'/tmp/it'\''s' "));
}

#[test]
fn dropped_paths_keep_letters_of_any_language_and_follow_each_other_with_spaces() {
    let paths = [
        PathBuf::from("/tmp/Löndén/Ålö.txt"),
        PathBuf::from("/tmp/~draft"),
        PathBuf::from("/tmp/b.rs"),
    ];
    assert_eq!(
        dropped_paths(&paths).as_deref(),
        Some("/tmp/Löndén/Ålö.txt '/tmp/~draft' /tmp/b.rs ")
    );
}

#[test]
fn a_drop_of_no_paths_types_nothing() {
    assert_eq!(dropped_paths(&[]), None);
}

#[test]
fn a_control_character_in_a_name_is_escaped_so_it_never_reaches_the_line_editor() {
    assert_eq!(typed("/tmp/a\tb").as_deref(), Some(r"$'/tmp/a\tb' "));
    assert_eq!(typed("/tmp/a\nb").as_deref(), Some(r"$'/tmp/a\nb' "));
    assert_eq!(
        typed("/tmp/\x1b[31mred").as_deref(),
        Some(r"$'/tmp/\x1b[31mred' ")
    );
    assert_eq!(
        typed("/tmp/it's\tÅ\\").as_deref(),
        Some(r"$'/tmp/it\'s\tÅ\\' ")
    );
}

#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf_8_is_typed_byte_for_byte() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let path = PathBuf::from(OsStr::from_bytes(b"/tmp/caf\xe9 1"));
    assert_eq!(
        dropped_paths(&[path]).as_deref(),
        Some(r"$'/tmp/caf\xe9 1' ")
    );
}
