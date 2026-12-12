//! Tests of the files that the shell host writes of its terminals, for a launch after a logout
//! or a reboot (`docs/design.md`, Windows and quitting).

use std::time::Duration;

use super::super::serve::SessionEnd;
use super::super::terminal_file::{QUIET, TerminalFile, file_name};
use super::*;
use crate::claude_session::SessionId;
use crate::testing::wait_for_showing;

/// A command that prints `marker-42`, which the command line itself doesn't show.
const PRINT_MARKER: &[u8] = if cfg!(windows) {
    b"echo marker-4^2\r"
} else {
    b"printf 'marker-%s\\n' 42\r"
};

/// A shell host in a thread that writes the file of a terminal to a new folder once its output
/// has stopped for `quiet`, a connection to it, the folder, and what tells it that the session
/// ends.
fn host_writing_files(quiet: Duration) -> (Arc<Connection>, PathBuf, SessionEnd) {
    let socket = new_socket();
    let terminals = testing::folder("files").join("terminals");
    let session_end = serve_in_thread_writing_to(&socket, &terminals, quiet);
    (
        Connection::connect(&socket).unwrap(),
        terminals,
        session_end,
    )
}

/// Opens a shell through `connection`, has it print `marker-42`, and waits until the window's
/// output state shows it. Returns the shell and its file, which may not exist yet.
fn open_and_print(connection: &Connection, terminals: &Path) -> (ShellId, PathBuf) {
    let (shell, file, _) = open_and_print_at(connection, terminals);
    (shell, file)
}

/// `open_and_print`, which also returns when it sent the input that prints the marker.
fn open_and_print_at(connection: &Connection, terminals: &Path) -> (ShellId, PathBuf, Instant) {
    let state = output_state();
    let (shell, _) = connection
        .open(
            testing::shell_start(sh(), &testing::folder("shell"), SIZE),
            &state,
        )
        .unwrap();
    let sent = Instant::now();
    connection.input(shell, PRINT_MARKER);
    wait_for("the window shows the output", || {
        screen(&state.term().lock()).contains("marker-42")
    });
    let host = connection.list().unwrap().host;
    (shell, terminals.join(file_name(host, shell)), sent)
}

/// The text in the file at `path`, or nothing while no file is there.
fn text_in(path: &Path) -> String {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| TerminalFile::decode(&bytes))
        .map_or_else(String::new, |file| {
            String::from_utf8_lossy(&file.text).into_owned()
        })
}

/// The text in the file at `path`, once the file exists and holds the marker.
fn wait_for_marker_in(path: &Path) -> String {
    let mut text = String::new();
    wait_for_showing(
        "the shell host writes the file with the output",
        || {
            text = text_in(path);
            text.contains("marker-42")
        },
        || path.display().to_string(),
    );
    text
}

/// Checks that only the current user can open `path`: the mode `mode` on macOS and Linux.
#[cfg(unix)]
fn assert_only_the_user_can_open(path: &Path, mode: u32) {
    let permissions = std::fs::metadata(path).unwrap().permissions();
    assert_eq!(permissions.mode() & 0o777, mode, "{}", path.display());
}

/// Checks that only the current user can open `path`: an access list whose every entry
/// allows the user's account, on Windows. Each entry's trustee goes through `pipe::sid_of`,
/// because the list's text names an account that has an alias by the alias.
#[cfg(windows)]
fn assert_only_the_user_can_open(path: &Path, _: u32) {
    let sid = pipe::current_user_sid().unwrap();
    let list = super::super::files::access_list(path).unwrap();
    let entries: Vec<&str> = list
        .split('(')
        .skip(1)
        .map(|entry| entry.trim_end_matches(')'))
        .collect();
    assert!(!entries.is_empty(), "{list}");
    for entry in entries {
        let trustee = entry.rsplit(';').next().unwrap();
        assert!(
            entry.starts_with("A;") && pipe::sid_of(trustee).unwrap() == sid,
            "{list}"
        );
    }
}

#[test]
fn a_terminals_file_is_written_a_while_after_its_output_stops_and_only_its_user_can_open_it() {
    let quiet = Duration::from_millis(250);
    let (connection, terminals, _) = host_writing_files(quiet);
    let (_, file, sent) = open_and_print_at(&connection, &terminals);
    wait_for_marker_in(&file);
    // The output with the marker arrives after the input that prints it, so the file is
    // written no sooner than `quiet` after the input. The time the window shows the output
    // would need slack, because a busy machine shows it late.
    assert!(
        sent.elapsed() >= quiet,
        "written after {:?}",
        sent.elapsed()
    );
    assert_only_the_user_can_open(&terminals, 0o700);
    assert_only_the_user_can_open(&file, 0o600);
}

#[test]
fn a_shell_that_exits_or_that_its_window_ends_takes_its_file_with_it() {
    let (connection, terminals, _) = host_writing_files(TEST_QUIET);
    let (exiting, exiting_file) = open_and_print(&connection, &terminals);
    let (ended, ended_file) = open_and_print(&connection, &terminals);
    wait_for_marker_in(&exiting_file);
    wait_for_marker_in(&ended_file);
    connection.input(exiting, b"exit\r");
    connection.end(ended);
    wait_for("the files go", || {
        !exiting_file.exists() && !ended_file.exists()
    });
}

#[test]
fn clearing_the_scrollback_writes_the_file_again_without_the_cleared_lines() {
    let (connection, terminals, _) = host_writing_files(TEST_QUIET);
    let (shell, file) = open_and_print(&connection, &terminals);
    wait_for_marker_in(&file);
    connection.clear_scrollback(shell);
    wait_for("the shell host writes the file without the marker", || {
        !text_in(&file).contains("marker-42")
    });
}

#[test]
fn ending_every_shell_removes_every_file() {
    let (connection, terminals, _) = host_writing_files(TEST_QUIET);
    let (_, first) = open_and_print(&connection, &terminals);
    let (_, second) = open_and_print(&connection, &terminals);
    wait_for_marker_in(&first);
    wait_for_marker_in(&second);
    connection.end_all();
    wait_for("the files go", || !first.exists() && !second.exists());
}

#[test]
fn the_end_of_the_session_writes_every_terminal_at_once_and_keeps_the_files() {
    // With the app's wait, no file is written before the end of the session.
    let (connection, terminals, session_end) = host_writing_files(QUIET);
    let (shell, file) = open_and_print(&connection, &terminals);
    let (_, other) = open_and_print(&connection, &terminals);
    session_end.write_every_terminal();
    let text = std::fs::read(&file).unwrap();
    let text = TerminalFile::decode(&text).unwrap().text;
    assert!(String::from_utf8_lossy(&text).contains("marker-42"));
    assert!(other.exists());
    // The system ends the shells after the signal, and their files stay for the next launch.
    connection.input(shell, b"exit\r");
    wait_for("the shell exits", || {
        connection
            .list()
            .unwrap()
            .shells
            .iter()
            .all(|listed| listed.shell != shell)
    });
    assert!(file.exists());
}

#[test]
fn the_end_of_the_session_writes_a_terminal_whose_file_had_all_its_output() {
    let (connection, terminals, session_end) = host_writing_files(TEST_QUIET);
    let (_, file) = open_and_print(&connection, &terminals);
    wait_for_marker_in(&file);
    std::fs::remove_file(&file).unwrap();
    session_end.write_every_terminal();
    let text = TerminalFile::decode(&std::fs::read(&file).unwrap())
        .unwrap()
        .text;
    assert!(String::from_utf8_lossy(&text).contains("marker-42"));
}

/// The Claude Code session in the file at `path`, once the end of the session wrote it.
fn claude_session_in(path: &Path, session_end: &SessionEnd) -> Option<SessionId> {
    session_end.write_every_terminal();
    TerminalFile::decode(&std::fs::read(path).unwrap())
        .unwrap()
        .claude_session
}

#[test]
fn the_file_records_the_claude_code_session_that_the_window_last_named() {
    let (connection, terminals, session_end) = host_writing_files(TEST_QUIET);
    let (shell, file) = open_and_print(&connection, &terminals);
    let id = SessionId::new("83dbcdc2-77e6-4905-acf2-3eb2563223cd");
    connection.record_claude_session(shell, id.as_ref());
    wait_for("the shell host writes the session", || {
        claude_session_in(&file, &session_end) == id
    });

    // Claude Code ended, and its session no longer resumes.
    connection.record_claude_session(shell, None);
    wait_for("the shell host forgets the session", || {
        claude_session_in(&file, &session_end).is_none()
    });
}
