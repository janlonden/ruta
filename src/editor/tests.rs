//! Tests of the line that opens a file in the editor.

use std::path::{Path, PathBuf};

use super::*;
use crate::position::Position;

#[test]
fn the_editor_opens_the_path_in_the_root_folder() {
    assert_eq!(
        folder(Some(Path::new("/repo")), Path::new("/repo/src/main.rs")),
        PathBuf::from("/repo")
    );
    assert_eq!(
        line(
            "hx",
            Path::new("/repo/src/main.rs"),
            None,
            ShellKind::Posix,
            Platform::MacOs
        ),
        "hx /repo/src/main.rs\n"
    );
}

#[test]
fn without_a_root_the_editor_runs_in_the_folder_of_the_file() {
    assert_eq!(
        folder(None, Path::new("/notes/today.md")),
        PathBuf::from("/notes")
    );
}

#[test]
fn on_macos_and_linux_the_shell_picks_editor_or_vi() {
    for platform in [Platform::MacOs, Platform::Linux] {
        assert_eq!(default_editor(platform, Some("nano")), "${EDITOR:-vi}");
        assert_eq!(default_editor(platform, None), "${EDITOR:-vi}");
    }
}

#[test]
fn on_windows_the_default_editor_is_editor_from_the_environment_or_edit() {
    assert_eq!(
        default_editor(Platform::Windows, Some("notepad")),
        "notepad"
    );
    assert_eq!(default_editor(Platform::Windows, Some("")), "edit");
    assert_eq!(default_editor(Platform::Windows, None), "edit");
}

#[test]
fn the_path_is_quoted_for_the_shell_of_the_terminal() {
    let path = Path::new(r"C:\it's here\100%.txt");
    assert_eq!(
        line("edit", path, None, ShellKind::PowerShell, Platform::Windows),
        "edit 'C:\\it''s here\\100%.txt'\r"
    );
    assert_eq!(
        line("edit", path, None, ShellKind::Cmd, Platform::Windows),
        "edit \"C:\\it's here\\100\"^%\".txt\"\r"
    );
}

#[test]
fn a_single_quote_in_the_path_stays_part_of_the_path() {
    assert_eq!(
        line(
            "hx",
            Path::new("/it's here"),
            None,
            ShellKind::Posix,
            Platform::MacOs
        ),
        "hx '/it'\\''s here'\n"
    );
}

#[test]
fn a_tab_in_the_path_is_typed_as_an_escape() {
    assert_eq!(
        line(
            "hx",
            Path::new("/notes/a\tb.md"),
            None,
            ShellKind::Posix,
            Platform::MacOs
        ),
        "hx $'/notes/a\\tb.md'\n"
    );
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf_8_is_typed_byte_for_byte() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let path = Path::new(OsStr::from_bytes(b"/notes/caf\xe9.md"));
    assert_eq!(
        line("hx", path, None, ShellKind::Posix, Platform::MacOs),
        "hx $'/notes/caf\\xe9.md'\n"
    );
}

#[test]
fn the_line_ends_with_a_line_feed_on_macos_and_linux_and_with_the_enter_key_on_windows() {
    let path = Path::new("/notes/today.md");
    for platform in [Platform::MacOs, Platform::Linux] {
        assert_eq!(
            line("hx", path, None, ShellKind::Posix, platform),
            "hx /notes/today.md\n"
        );
    }
    assert_eq!(
        line("hx", path, None, ShellKind::Posix, Platform::Windows),
        "hx /notes/today.md\r"
    );
}

#[test]
fn the_quoted_path_goes_in_place_of_file() {
    assert_eq!(
        line(
            "hx {file} --vsplit",
            Path::new("/it's here"),
            None,
            ShellKind::Posix,
            Platform::MacOs
        ),
        "hx '/it'\\''s here' --vsplit\n"
    );
}

#[test]
fn the_line_and_the_column_go_in_place_of_their_placeholders() {
    let at = Some(Position {
        line: 42,
        column: Some(7),
    });
    let path = Path::new("/repo/src/grid.rs");
    let typed = |editor| line(editor, path, at, ShellKind::Posix, Platform::MacOs);
    assert_eq!(typed("vim +{line} {file}"), "vim +42 /repo/src/grid.rs\n");
    assert_eq!(
        typed("hx {file}:{line}:{column}"),
        "hx /repo/src/grid.rs:42:7\n"
    );
    assert_eq!(typed("vim +{line}"), "vim +42 /repo/src/grid.rs\n");
}

#[test]
fn without_a_line_the_line_and_the_column_are_1() {
    let path = Path::new("/repo/a.rs");
    let typed = |at| {
        line(
            "hx {file}:{line}:{column}",
            path,
            at,
            ShellKind::Posix,
            Platform::Linux,
        )
    };
    assert_eq!(typed(None), "hx /repo/a.rs:1:1\n");
    assert_eq!(
        typed(Some(Position {
            line: 9,
            column: None
        })),
        "hx /repo/a.rs:9:1\n"
    );
}

#[test]
fn powershell_and_cmd_get_the_path_in_their_quotes_in_place_of_file() {
    let path = Path::new(r"C:\my code\100%.rs");
    let at = Some(Position {
        line: 42,
        column: Some(7),
    });
    let editor = "code -g {file}:{line}:{column}";
    assert_eq!(
        line(editor, path, at, ShellKind::PowerShell, Platform::Windows),
        "code -g 'C:\\my code\\100%.rs':42:7\r"
    );
    assert_eq!(
        line(editor, path, at, ShellKind::Cmd, Platform::Windows),
        "code -g \"C:\\my code\\100\"^%\".rs\":42:7\r"
    );
}

#[test]
fn braces_of_the_shell_stay_as_they_are() {
    let path = Path::new("/a.rs");
    for editor in ["${EDITOR:-vi}", "${EDITOR}", "${editor}", "echo {a,b} {}"] {
        assert_eq!(
            line(editor, path, None, ShellKind::Posix, Platform::MacOs),
            format!("{editor} /a.rs\n"),
            "{editor}"
        );
    }
}
