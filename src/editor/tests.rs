//! Tests of the line that opens a file in the editor.

use std::path::{Path, PathBuf};

use super::*;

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
        line("edit", path, ShellKind::PowerShell, Platform::Windows),
        "edit 'C:\\it''s here\\100%.txt'\r"
    );
    assert_eq!(
        line("edit", path, ShellKind::Cmd, Platform::Windows),
        "edit \"C:\\it's here\\100\"^%\".txt\"\r"
    );
}

#[test]
fn a_single_quote_in_the_path_stays_part_of_the_path() {
    assert_eq!(
        line(
            "hx",
            Path::new("/it's here"),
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
        line("hx", path, ShellKind::Posix, Platform::MacOs),
        "hx $'/notes/caf\\xe9.md'\n"
    );
}

#[test]
fn the_line_ends_with_a_line_feed_on_macos_and_linux_and_with_the_enter_key_on_windows() {
    let path = Path::new("/notes/today.md");
    for platform in [Platform::MacOs, Platform::Linux] {
        assert_eq!(
            line("hx", path, ShellKind::Posix, platform),
            "hx /notes/today.md\n"
        );
    }
    assert_eq!(
        line("hx", path, ShellKind::Posix, Platform::Windows),
        "hx /notes/today.md\r"
    );
}
