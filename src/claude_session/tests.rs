//! Tests of the read of Claude Code's session file, from files in a scratch folder, and of the
//! sessions that the shell host must hear of.

use std::ffi::OsStr;
use std::path::Path;

use super::*;
use crate::testing;

/// The session id `text`, which the test knows to be one.
fn id(text: &str) -> SessionId {
    SessionId::new(text).unwrap()
}

/// A folder of session files with the file of process `pid` holding `text`.
fn sessions_with(pid: u32, text: &str) -> PathBuf {
    let folder = testing::folder("claude-sessions");
    std::fs::write(folder.join(format!("{pid}.json")), text).unwrap();
    folder
}

#[test]
fn a_file_with_an_id_gives_the_id() {
    let folder = sessions_with(
        6614,
        r#"{"pid":6614,"sessionId":"83dbcdc2-77e6-4905-acf2-3eb2563223cd","cwd":"/Users/jan/code","version":"2.1.337","kind":"interactive","status":"busy"}"#,
    );
    assert_eq!(
        file::read(&folder, 6614),
        Some(id("83dbcdc2-77e6-4905-acf2-3eb2563223cd"))
    );
}

#[test]
fn a_missing_file_gives_no_id() {
    let folder = sessions_with(
        6614,
        r#"{"sessionId":"83dbcdc2-77e6-4905-acf2-3eb2563223cd"}"#,
    );
    assert_eq!(file::read(&folder, 6615), None);
    assert_eq!(file::read(&folder.join("missing"), 6614), None);
}

#[test]
fn a_file_that_isnt_json_gives_no_id() {
    let folder = sessions_with(6614, "sessionId: 83dbcdc2");
    assert_eq!(file::read(&folder, 6614), None);
}

#[test]
fn a_file_without_a_session_id_gives_no_id() {
    for text in [
        r#"{"pid":6614,"status":"idle"}"#,
        r#"{"sessionId":null}"#,
        r#"{"sessionId":42}"#,
        r#"["sessionId"]"#,
    ] {
        let folder = sessions_with(6614, text);
        assert_eq!(file::read(&folder, 6614), None, "{text}");
    }
}

#[test]
fn an_id_that_a_shell_would_read_as_more_than_a_word_gives_no_id() {
    for word in ["", "a b", "a;rm -rf ~", "$(id)", "a\nb", "a'b"] {
        let text = serde_json::json!({ "sessionId": word }).to_string();
        let folder = sessions_with(6614, &text);
        assert_eq!(file::read(&folder, 6614), None, "{word:?}");
    }
}

#[test]
fn the_sessions_are_in_the_config_folder() {
    let home = Path::new("/home/jan");
    assert_eq!(
        sessions_folder(None, home),
        PathBuf::from("/home/jan/.claude/sessions")
    );
    assert_eq!(
        sessions_folder(Some(OsStr::new("/tmp/claude")), home),
        PathBuf::from("/tmp/claude/sessions")
    );
}

#[test]
fn the_resume_line_ends_with_the_enter_of_the_platform() {
    assert_eq!(
        resume_line(&id("83dbcdc2"), Platform::MacOs),
        "claude --resume 83dbcdc2\n"
    );
    assert_eq!(
        resume_line(&id("83dbcdc2"), Platform::Windows),
        "claude --resume 83dbcdc2\r"
    );
}

#[test]
fn the_shell_host_hears_of_a_session_that_changed_or_that_it_was_never_told() {
    let told = HashMap::from([
        (TerminalId(1), Some(id("a"))),
        (TerminalId(2), Some(id("b"))),
        (TerminalId(3), None),
    ]);
    let sessions = [
        (TerminalId(1), Some(id("a"))),
        (TerminalId(2), None),
        (TerminalId(3), Some(id("c"))),
        (TerminalId(4), None),
    ];
    assert_eq!(
        changed_sessions(&told, &sessions),
        [
            (TerminalId(2), None),
            (TerminalId(3), Some(&id("c"))),
            (TerminalId(4), None)
        ]
    );
}
