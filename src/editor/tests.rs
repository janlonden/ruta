//! Tests of the line that opens a file in the editor.

use std::path::{Path, PathBuf};

use super::*;

#[test]
fn the_editor_opens_the_quoted_path_in_the_root_folder() {
    let (folder, line) = open_in_editor(
        Some("hx"),
        Some(Path::new("/repo")),
        Path::new("/repo/src/main.rs"),
    );
    assert_eq!(folder, PathBuf::from("/repo"));
    assert_eq!(line, "hx '/repo/src/main.rs'\n");
}

#[test]
fn without_an_editor_in_the_config_file_the_shell_picks_editor_or_vi() {
    let (_, line) = open_in_editor(None, Some(Path::new("/repo")), Path::new("/repo/a"));
    assert_eq!(line, "${EDITOR:-vi} '/repo/a'\n");
}

#[test]
fn without_a_root_the_editor_runs_in_the_folder_of_the_file() {
    let (folder, _) = open_in_editor(Some("hx"), None, Path::new("/notes/today.md"));
    assert_eq!(folder, PathBuf::from("/notes"));
}

#[test]
fn a_single_quote_in_the_path_stays_part_of_the_path() {
    let (_, line) = open_in_editor(Some("hx"), None, Path::new("/it's here"));
    assert_eq!(line, "hx '/it'\\''s here'\n");
}
