//! Tests that run Ruta's Notification hook in the shell that Claude Code runs it in on this
//! platform.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

use super::*;

/// What Claude Code gives the hook on its standard input when it waits for a permission.
const INPUT: &str = r#"{"session_id":"abc123","transcript_path":"/Users/jan/.claude/projects/x/abc123.jsonl","cwd":"/Users/jan","hook_event_name":"Notification","message":"Claude needs your permission to use Bash","title":"Claude Code","notification_type":"permission_prompt"}"#;

/// The shell that Claude Code runs the hook in: `sh -c`, or PowerShell for the hook's
/// `"shell": "powershell"` (`docs/facts.md`, Claude Code in Ruta and in tests).
fn shell(command: &str) -> Command {
    if cfg!(windows) {
        let mut shell = Command::new("powershell");
        shell.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            command,
        ]);
        shell
    } else {
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", command]);
        shell
    }
}

/// Runs this platform's hook with `input`, in Ruta when `in_ruta`, and gives its standard
/// output after checking that it exited with 0 and wrote no error.
fn run_hook(input: &str, in_ruta: bool) -> String {
    let mut shell = shell(Hook::OF_THIS_PLATFORM.command);
    shell
        .env_remove("RUTA")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if in_ruta {
        shell.env("RUTA", "1");
    }
    let mut child = shell.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    String::from_utf8(output.stdout).unwrap()
}

/// The sequence that Claude Code writes for the hook's output, which must be one JSON object
/// with only `terminalSequence`.
fn sequence(input: &str) -> String {
    let output: Value = serde_json::from_str(&run_hook(input, true)).unwrap();
    let object = output.as_object().unwrap();
    assert_eq!(object.len(), 1, "{output}");
    object["terminalSequence"].as_str().unwrap().to_string()
}

#[test]
fn in_ruta_the_hook_prints_osc_777_with_the_title_and_the_message() {
    assert_eq!(
        sequence(INPUT),
        "\u{1b}]777;notify;Claude Code;Claude needs your permission to use Bash\u{7}"
    );
}

#[test]
fn outside_ruta_the_hook_prints_nothing() {
    assert_eq!(run_hook(INPUT, false), "");
}

#[test]
fn a_notification_without_a_title_gets_an_empty_title() {
    let input = r#"{"hook_event_name":"Notification","message":"Claude is waiting for your input","notification_type":"idle_prompt"}"#;
    assert_eq!(
        sequence(input),
        "\u{1b}]777;notify;;Claude is waiting for your input\u{7}"
    );
}

#[test]
fn quotes_backslashes_escapes_and_letters_outside_ascii_reach_the_sequence() {
    let input = r#"{"message":"Fix \"ä\" in C:\\tmp, caf\u00e9 🦀","title":"Claude \"Code\"","notification_type":"x"}"#;
    assert_eq!(
        sequence(input),
        "\u{1b}]777;notify;Claude \"Code\";Fix \"ä\" in C:\\tmp, café 🦀\u{7}"
    );
}

#[test]
fn a_semicolon_in_the_title_becomes_a_comma_so_the_body_keeps_its_place() {
    let input = r#"{"message":"Done; all tests pass","title":"Claude; Code"}"#;
    assert_eq!(
        sequence(input),
        "\u{1b}]777;notify;Claude, Code;Done; all tests pass\u{7}"
    );
}

/// Claude Code drops a `terminalSequence` over 4096 bytes (`docs/facts.md`, Claude Code in
/// Ruta and in tests), so the hook cuts the title and the message. The cut never splits a
/// letter or a JSON escape, wherever it falls.
#[test]
fn a_long_title_and_message_are_cut_so_the_sequence_stays_within_4096_bytes() {
    let long = [
        "é".repeat(5000),
        "\"".repeat(5000),
        "\\".repeat(5000),
        "\u{1}".repeat(5000),
        "🦀".repeat(5000),
    ];
    for prefix in ["", "a", "ab", "abc", "abcd", "abcde"] {
        for text in &long {
            let text = format!("{prefix}{text}");
            let input = serde_json::json!({"title": text, "message": text}).to_string();
            let sequence = sequence(&input);
            assert!(sequence.len() <= 4096, "{} bytes", sequence.len());
            let (title, message) = sequence
                .strip_prefix("\u{1b}]777;notify;")
                .and_then(|rest| rest.strip_suffix('\u{7}'))
                .and_then(|rest| rest.split_once(';'))
                .unwrap();
            assert!(!title.is_empty() && text.starts_with(title), "{title:?}");
            assert!(
                message.len() > title.len() && text.starts_with(message),
                "{message:?}"
            );
        }
    }
}

#[test]
fn spaces_and_line_breaks_between_the_input_s_fields_count_for_nothing() {
    let input = "{\n  \"title\" : \"Claude Code\",\n  \"message\":  \"Done\"\n}\n";
    assert_eq!(sequence(input), "\u{1b}]777;notify;Claude Code;Done\u{7}");
}

#[test]
fn the_entry_runs_the_command_for_every_notification_and_not_in_the_background() {
    let entry: Value = serde_json::from_str(&Hook::SH.entry()).unwrap();
    assert_eq!(
        entry,
        serde_json::json!({"hooks": [{"type": "command", "command": Hook::SH.command}]})
    );
    let entry: Value = serde_json::from_str(&Hook::POWERSHELL.entry()).unwrap();
    assert_eq!(
        entry,
        serde_json::json!({"hooks": [{
            "type": "command",
            "command": Hook::POWERSHELL.command,
            "shell": "powershell",
        }]})
    );
}
