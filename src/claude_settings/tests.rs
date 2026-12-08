//! Tests of what Claude Code's settings file says about how Claude Code tells the user it waits
//! for them. `hook` tests the text that adds Ruta's hook.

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

mod hook;
