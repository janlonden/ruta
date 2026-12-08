//! Tests of how Ruta finds its Notification hook in Claude Code's settings file, and of the text
//! that adds the hook.

use super::*;
use crate::claude_settings::hook::Hook;

/// A `Notification` entry with Ruta's command, as a user might have written it by hand.
fn ruta_s_entry() -> String {
    let command = serde_json::to_string(Hook::OF_THIS_PLATFORM.command).unwrap();
    format!(r#"{{"hooks": [{{"type": "command", "command": {command}}}]}}"#)
}

/// A `Notification` entry with a hook of the user's own.
const OTHER_ENTRY: &str =
    r#"{"matcher": "idle_prompt", "hooks": [{"type": "command", "command": "say done"}]}"#;

#[test]
fn a_file_with_ruta_s_hook_is_hooked_whatever_its_channel() {
    let entry = ruta_s_entry();
    for channel in ["", r#""preferredNotifChannel": "auto", "#] {
        let text = format!(r#"{{{channel}"hooks": {{"Notification": [{OTHER_ENTRY}, {entry}]}}}}"#);
        assert_eq!(read(Some(&text)), Reading::Hooked, "{text}");
    }
    let text = format!(
        r#"{{"preferredNotifChannel": "terminal_bell", "hooks": {{"Notification": [{entry}]}}}}"#
    );
    assert_eq!(read(Some(&text)), Reading::Hooked);
}

#[test]
fn another_hook_or_ruta_s_command_under_another_event_is_still_an_offer() {
    let text = format!(r#"{{"hooks": {{"Notification": [{OTHER_ENTRY}]}}}}"#);
    assert_eq!(read(Some(&text)), Reading::Offer);
    let text = format!(r#"{{"hooks": {{"Stop": [{}]}}}}"#, ruta_s_entry());
    assert_eq!(read(Some(&text)), Reading::Offer);
}

#[test]
fn hooks_that_aren_t_an_object_or_a_notification_that_isn_t_an_array_is_a_problem() {
    assert_eq!(
        read(Some(r#"{"hooks": []}"#)),
        Reading::Problem(Problem::HooksNotObject)
    );
    assert_eq!(
        read(Some(r#"{"hooks": {"Notification": {}}}"#)),
        Reading::Problem(Problem::NotificationNotArray)
    );
    assert_eq!(
        read(Some(
            r#"{"hooks": [], "preferredNotifChannel": "notifications_disabled"}"#
        )),
        Reading::Chosen
    );
}

/// Checks that adding Ruta's hook to `before` gives `after`, in which `HOOK` stands for Ruta's
/// entry. The result must be JSON with Ruta's hook once in `hooks.Notification`, and a second
/// add must find the hook and change nothing.
fn assert_hooks(before: Option<&str>, after: &str) {
    let after = after.replace("HOOK", &Hook::OF_THIS_PLATFORM.entry());
    assert_eq!(hooked(before).as_deref(), Some(after.as_str()));
    let value: Value = serde_json::from_str(&after).unwrap();
    let ruta_s = value["hooks"]["Notification"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["hooks"][0]["type"] == "command"
                && entry["hooks"][0]["command"] == Hook::OF_THIS_PLATFORM.command
        })
        .count();
    assert_eq!(ruta_s, 1, "{after}");
    assert_eq!(read(Some(&after)), Reading::Hooked);
    assert_eq!(hooked(Some(&after)), None);
}

#[test]
fn a_missing_file_gets_hooks_with_ruta_s_hook() {
    assert_hooks(
        None,
        "{\n  \"hooks\": {\n    \"Notification\": [HOOK]\n  }\n}\n",
    );
}

#[test]
fn a_file_without_hooks_gets_them_after_its_opening_brace() {
    assert_hooks(
        Some("{\n  \"theme\": \"dark\",\n  \"preferredNotifChannel\": \"auto\"\n}\n"),
        "{\"hooks\": {\"Notification\": [HOOK]},\n  \"theme\": \"dark\",\n  \"preferredNotifChannel\": \"auto\"\n}\n",
    );
}

#[test]
fn an_empty_object_gets_hooks_without_a_comma() {
    assert_hooks(Some("{}"), "{\"hooks\": {\"Notification\": [HOOK]}}");
    assert_hooks(
        Some(" {\n}\n"),
        " {\"hooks\": {\"Notification\": [HOOK]}\n}\n",
    );
}

#[test]
fn hooks_without_notification_get_the_list_after_their_brace() {
    assert_hooks(
        Some("{\"theme\": \"dark\", \"hooks\": {\n    \"Stop\": []\n  }}"),
        "{\"theme\": \"dark\", \"hooks\": {\"Notification\": [HOOK],\n    \"Stop\": []\n  }}",
    );
    assert_hooks(
        Some(r#"{"hooks" : { }}"#),
        r#"{"hooks" : {"Notification": [HOOK] }}"#,
    );
}

#[test]
fn a_notification_list_gets_ruta_s_hook_first_and_keeps_the_others() {
    assert_hooks(
        Some(&format!(
            "{{\"hooks\": {{\"Notification\": [\n  {OTHER_ENTRY}\n]}}}}"
        )),
        &format!("{{\"hooks\": {{\"Notification\": [HOOK,\n  {OTHER_ENTRY}\n]}}}}"),
    );
    assert_hooks(
        Some(r#"{"hooks": {"Notification": []}}"#),
        r#"{"hooks": {"Notification": [HOOK]}}"#,
    );
}

/// Claude Code reads the last of two equal keys, as `serde_json` does.
#[test]
fn the_hook_goes_into_the_last_of_two_hooks_and_not_into_a_nested_or_quoted_one() {
    assert_hooks(
        Some(r#"{"hooks": {"Stop": []}, "s": "\"hooks\": {", "hooks": {}}"#),
        r#"{"hooks": {"Stop": []}, "s": "\"hooks\": {", "hooks": {"Notification": [HOOK]}}"#,
    );
    assert_hooks(
        Some(r#"{"env": {"hooks": {}}}"#),
        r#"{"hooks": {"Notification": [HOOK]},"env": {"hooks": {}}}"#,
    );
}

#[test]
fn a_file_that_holds_the_hook_or_a_channel_or_a_problem_gets_nothing() {
    for text in [
        r#"{"preferredNotifChannel": "terminal_bell"}"#,
        r#"{"preferredNotifChannel": "iterm2"}"#,
        r#"{"hooks": []}"#,
        r#"{"hooks": {"Notification": null}}"#,
        "[]",
        "{",
        "",
    ] {
        assert_eq!(hooked(Some(text)), None, "{text}");
    }
}
