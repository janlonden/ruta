//! Tests of the text that a drop of paths on a terminal types.

use std::path::PathBuf;

use super::*;

fn typed(path: &str) -> Option<String> {
    typed_for(ShellKind::Posix, path)
}

fn typed_for(kind: ShellKind, path: &str) -> Option<String> {
    dropped_paths(&[PathBuf::from(path)], kind)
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
        dropped_paths(&paths, ShellKind::Posix).as_deref(),
        Some("/tmp/Löndén/Ålö.txt '/tmp/~draft' /tmp/b.rs ")
    );
}

#[test]
fn a_drop_of_no_paths_types_nothing() {
    assert_eq!(dropped_paths(&[], ShellKind::Posix), None);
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
        dropped_paths(&[path], ShellKind::Posix).as_deref(),
        Some(r"$'/tmp/caf\xe9 1' ")
    );
}

#[test]
fn powershell_gets_a_plain_path_as_it_is_and_another_in_single_quotes() {
    assert_eq!(
        typed_for(ShellKind::PowerShell, r"C:\Users\jan\notes.txt").as_deref(),
        Some(r"C:\Users\jan\notes.txt ")
    );
    assert_eq!(
        typed_for(ShellKind::PowerShell, r"C:\my notes\$HOME (1).txt").as_deref(),
        Some(r"'C:\my notes\$HOME (1).txt' ")
    );
    assert_eq!(
        typed_for(ShellKind::PowerShell, "C:\\a,b;c&d@e`f").as_deref(),
        Some("'C:\\a,b;c&d@e`f' ")
    );
}

#[test]
fn powershell_reads_a_doubled_single_quote_as_one_and_a_curly_quote_as_a_straight_one() {
    assert_eq!(
        typed_for(ShellKind::PowerShell, r"C:\it's here").as_deref(),
        Some(r"'C:\it''s here' ")
    );
    assert_eq!(
        typed_for(ShellKind::PowerShell, "C:\\it\u{2019}s").as_deref(),
        Some("'C:\\it\u{2019}\u{2019}s' ")
    );
}

#[test]
fn powershell_gets_a_control_character_as_a_subexpression_in_double_quotes() {
    assert_eq!(
        typed_for(ShellKind::PowerShell, "/tmp/a\tb $x \"y\" `z").as_deref(),
        Some("\"/tmp/a$([char]0x9)b `$x `\"y`\" ``z\" ")
    );
    assert_eq!(
        typed_for(ShellKind::PowerShell, "C:\\a\u{85}1").as_deref(),
        Some("\"C:\\a$([char]0x85)1\" ")
    );
}

#[test]
fn cmd_gets_a_plain_path_as_it_is_and_another_in_double_quotes() {
    assert_eq!(
        typed_for(ShellKind::Cmd, r"C:\Users\jan\notes.txt").as_deref(),
        Some(r"C:\Users\jan\notes.txt ")
    );
    assert_eq!(
        typed_for(ShellKind::Cmd, r"C:\it's here & (1)^.txt").as_deref(),
        Some(r#""C:\it's here & (1)^.txt" "#)
    );
}

#[test]
fn cmd_gets_a_percent_sign_outside_the_quotes_behind_a_caret() {
    assert_eq!(
        typed_for(ShellKind::Cmd, r"C:\100%\%PATH%.txt").as_deref(),
        Some(r#""C:\100"^%"\\"^%"PATH"^%".txt" "#)
    );
}

#[test]
fn cmd_doubles_the_backslashes_before_a_closing_quote_so_a_program_keeps_them() {
    assert_eq!(
        typed_for(ShellKind::Cmd, r"C:\my files\").as_deref(),
        Some(r#""C:\my files\\" "#)
    );
}

#[test]
fn fish_gets_a_plain_path_as_it_is_and_another_in_single_quotes_with_its_escapes() {
    assert_eq!(
        typed_for(ShellKind::Fish, "/tmp/notes.txt").as_deref(),
        Some("/tmp/notes.txt ")
    );
    assert_eq!(
        typed_for(ShellKind::Fish, "/tmp/a\\").as_deref(),
        Some(r"'/tmp/a\\' ")
    );
    assert_eq!(
        typed_for(ShellKind::Fish, r"/tmp/it's $HOME\\n").as_deref(),
        Some(r"'/tmp/it\'s $HOME\\\\n' ")
    );
}

#[test]
fn fish_gets_a_control_character_as_an_escape_outside_the_quotes() {
    assert_eq!(
        typed_for(ShellKind::Fish, "/tmp/a\tb").as_deref(),
        Some(r"'/tmp/a'\t'b' ")
    );
    assert_eq!(
        typed_for(ShellKind::Fish, "/tmp/\x1b[31mred\n").as_deref(),
        Some(r"'/tmp/'\x1b'[31mred'\n ")
    );
    assert_eq!(
        typed_for(ShellKind::Fish, "/tmp/\u{85}\u{7f}1").as_deref(),
        Some(r"'/tmp/'\u0085\x7f'1' ")
    );
}

#[cfg(unix)]
#[test]
fn fish_gets_a_byte_that_is_not_utf_8_as_a_byte_escape() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let path = PathBuf::from(OsStr::from_bytes(b"/tmp/caf\xe9 1"));
    assert_eq!(
        dropped_paths(&[path], ShellKind::Fish).as_deref(),
        Some(r"'/tmp/caf'\Xe9' 1' ")
    );
}
