//! Tests of the read of Claude Code's session file, from files in a scratch folder, of the
//! sessions that the shell host must hear of, and of how a new shell gets the resume line.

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

/// How `program` started with `arguments` and `integration` on `platform` resumes the session
/// `83dbcdc2`.
fn resume(
    program: &str,
    arguments: &[&str],
    integration: ShellIntegration,
    platform: Platform,
) -> Resume {
    let arguments: Vec<String> = arguments.iter().map(|&argument| argument.into()).collect();
    Resume::of(&id("83dbcdc2"), program, &arguments, integration, platform)
}

#[test]
fn the_typed_resume_line_ends_with_the_enter_of_the_platform() {
    assert_eq!(
        resume("/bin/zsh", &["-l"], ShellIntegration::On, Platform::MacOs),
        Resume::Typed("claude --resume 83dbcdc2\n".into())
    );
    assert_eq!(
        resume("cmd.exe", &[], ShellIntegration::On, Platform::Windows),
        Resume::Typed("claude --resume 83dbcdc2\r".into())
    );
}

#[test]
fn powershell_with_integration_gets_the_resume_line_in_a_variable_on_every_platform() {
    for (program, platform) in [
        ("pwsh.exe", Platform::Windows),
        (
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            Platform::Windows,
        ),
        ("/opt/homebrew/bin/pwsh", Platform::MacOs),
        ("pwsh", Platform::Linux),
    ] {
        assert_eq!(
            resume(program, &["-NoLogo"], ShellIntegration::On, platform),
            Resume::Variable {
                name: "RUTA_FIRST_LINE",
                line: "claude --resume 83dbcdc2".into()
            },
            "{program}"
        );
    }
}

#[test]
fn powershell_without_rutas_script_gets_the_resume_line_typed() {
    assert_eq!(
        resume(
            "pwsh.exe",
            &["-NoLogo"],
            ShellIntegration::Off,
            Platform::Windows
        ),
        Resume::Typed("claude --resume 83dbcdc2\r".into())
    );
    assert_eq!(
        resume(
            "pwsh",
            &["-Command", "Get-Date"],
            ShellIntegration::On,
            Platform::Linux
        ),
        Resume::Typed("claude --resume 83dbcdc2\n".into())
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
