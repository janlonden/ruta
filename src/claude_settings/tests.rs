//! Tests of what Claude Code's settings file says about its bell, and of the text that turns it
//! on.

use std::ffi::OsStr;
use std::path::Path;

use super::*;

#[test]
fn a_file_without_the_key_is_an_offer() {
    assert_eq!(read(Some(r#"{"theme": "dark"}"#)), Reading::Offer);
}

#[test]
fn auto_is_an_offer() {
    assert_eq!(
        read(Some(r#"{"preferredNotifChannel": "auto"}"#)),
        Reading::Offer
    );
}

#[test]
fn every_other_value_is_the_user_s_choice() {
    for value in [
        r#""terminal_bell""#,
        r#""iterm2""#,
        r#""iterm2_with_bell""#,
        r#""kitty""#,
        r#""ghostty""#,
        r#""notifications_disabled""#,
        r#""a channel of a later version""#,
        "null",
        "1",
    ] {
        let text = format!(r#"{{"preferredNotifChannel": {value}}}"#);
        assert_eq!(read(Some(&text)), Reading::Chosen, "{value}");
    }
}

#[test]
fn a_missing_file_and_an_empty_object_are_offers() {
    assert_eq!(read(None), Reading::Offer);
    assert_eq!(read(Some("{}")), Reading::Offer);
    assert_eq!(read(Some(" {\n}\n")), Reading::Offer);
}

#[test]
fn the_key_inside_a_nested_object_doesn_t_count() {
    let text = r#"{"hooks": {"preferredNotifChannel": "iterm2"}, "env": [{"preferredNotifChannel": "kitty"}]}"#;
    assert_eq!(read(Some(text)), Reading::Offer);
    let text = r#"{"hooks": {"preferredNotifChannel": "auto"}, "preferredNotifChannel": "kitty"}"#;
    assert_eq!(read(Some(text)), Reading::Chosen);
}

#[test]
fn text_that_isn_t_json_is_a_problem() {
    for text in [
        "",
        "{",
        r#"{"theme": "dark",}"#,
        "// comment\n{}",
        "\u{feff}{}",
    ] {
        assert!(
            matches!(read(Some(text)), Reading::Problem(Problem::NotJson(_))),
            "{text:?}"
        );
    }
}

#[test]
fn json_that_isn_t_an_object_is_a_problem() {
    for text in [
        "[]",
        r#"[{"preferredNotifChannel": "auto"}]"#,
        "null",
        "1",
        r#""auto""#,
    ] {
        assert_eq!(
            read(Some(text)),
            Reading::Problem(Problem::NotObject),
            "{text}"
        );
    }
}

/// Checks that turning the bell on in `before` gives `after`, which Claude Code reads as
/// `terminal_bell`.
fn assert_turns_on(before: Option<&str>, after: &str) {
    let turned = turned_on(before);
    assert_eq!(turned.as_deref(), Some(after));
    let value: Value = serde_json::from_str(after).unwrap();
    assert_eq!(value[KEY], "terminal_bell");
}

#[test]
fn a_missing_file_gets_the_one_key() {
    assert_turns_on(None, "{ \"preferredNotifChannel\": \"terminal_bell\" }\n");
}

#[test]
fn the_key_goes_after_the_opening_brace_and_the_rest_stays() {
    assert_turns_on(
        Some("{\n  \"theme\": \"dark\",\n  \"hooks\": {}\n}\n"),
        "{\"preferredNotifChannel\": \"terminal_bell\",\n  \"theme\": \"dark\",\n  \"hooks\": {}\n}\n",
    );
    assert_turns_on(
        Some("\n\t {\"a\":1}"),
        "\n\t {\"preferredNotifChannel\": \"terminal_bell\",\"a\":1}",
    );
}

#[test]
fn an_object_with_no_keys_gets_the_key_without_a_comma() {
    assert_turns_on(Some("{}"), "{\"preferredNotifChannel\": \"terminal_bell\"}");
    assert_turns_on(
        Some("{\n}\n"),
        "{\"preferredNotifChannel\": \"terminal_bell\"\n}\n",
    );
}

#[test]
fn a_key_only_in_a_nested_object_gets_the_top_level_key() {
    assert_turns_on(
        Some(r#"{"hooks": {"preferredNotifChannel": "iterm2"}}"#),
        r#"{"preferredNotifChannel": "terminal_bell","hooks": {"preferredNotifChannel": "iterm2"}}"#,
    );
}

/// Claude Code, like most JSON readers, takes the last of two equal keys, so a second key
/// before `auto` would change nothing.
#[test]
fn auto_becomes_terminal_bell_in_its_place() {
    assert_turns_on(
        Some(
            "{\n  \"theme\": \"dark\",\n  \"preferredNotifChannel\" :  \"auto\",\n  \"x\": 1\n}\n",
        ),
        "{\n  \"theme\": \"dark\",\n  \"preferredNotifChannel\" :  \"terminal_bell\",\n  \"x\": 1\n}\n",
    );
    assert_turns_on(
        Some(
            r#"{"hooks": {"preferredNotifChannel": "auto", "s": "{\"\\"}, "preferredNotifChannel": "auto"}"#,
        ),
        r#"{"hooks": {"preferredNotifChannel": "auto", "s": "{\"\\"}, "preferredNotifChannel": "terminal_bell"}"#,
    );
}

#[test]
fn a_chosen_value_and_a_problem_change_nothing() {
    for text in [
        r#"{"preferredNotifChannel": "iterm2"}"#,
        r#"{"preferredNotifChannel": "terminal_bell"}"#,
        "[]",
        "{",
    ] {
        assert_eq!(turned_on(Some(text)), None, "{text}");
    }
}

#[test]
fn the_file_is_in_claude_config_dir_when_it_is_set_and_in_the_home_folder_otherwise() {
    let home = Path::new("/home/jan");
    assert_eq!(
        settings_path(Some(OsStr::new("/elsewhere/claude")), home),
        Path::new("/elsewhere/claude/settings.json")
    );
    assert_eq!(
        settings_path(None, home),
        Path::new("/home/jan/.claude/settings.json")
    );
    assert_eq!(
        settings_path(Some(OsStr::new("")), home),
        Path::new("/home/jan/.claude/settings.json")
    );
}

#[test]
fn claude_code_is_the_command_claude_or_a_program_file_in_claudes_versions() {
    let versions = Path::new("/Users/jan/.local/share/claude/versions/2.1.336");
    assert!(is_claude_code("claude", None));
    assert!(is_claude_code("2.1.336", Some(versions)));
    assert!(!is_claude_code("2.1.336", Some(Path::new("/tmp/2.1.336"))));
    assert!(!is_claude_code("2.1.336", None));
    assert!(!is_claude_code("claude-code", None));
}
