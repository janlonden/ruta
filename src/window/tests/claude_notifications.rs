//! The palette's command and the Notifications button that add Ruta's Notification hook to
//! Claude Code's settings, run against a settings file in a scratch folder (`docs/design.md`,
//! Claude Code's notifications).

use super::*;
use crate::claude_notifications;
use crate::claude_notifications::testing::{button_is_drawn, run_claude, run_program};
use crate::claude_settings::{self, Reading};

pub(super) const LABEL: &str = "Turn on Claude Code's notifications in Ruta";

pub(super) const QUESTION: &str =
    "Claude Code doesn't tell Ruta when it waits for you. Add a hook to its settings so it does?";

/// What the settings file at `path` says, as Ruta reads it.
fn reading(path: &Path) -> Reading {
    claude_settings::read(Some(&std::fs::read_to_string(path).unwrap()))
}

/// Opens a window that reads Claude Code's settings at `path`, which holds `text`.
pub(super) fn open_with_settings(
    name: &str,
    text: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let folder = testing::folder(name);
    let path = folder.join("settings.json");
    std::fs::write(&path, text).unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| claude_notifications::start_at(path.clone(), cx));
    cx.run_until_parked();
    (window, cx, path)
}

/// Whether the palette lists the command, which leaves the palette open.
fn palette_offers(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    cx.run_until_parked();
    let offers = window
        .read_with(cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .matches()
                .iter()
                .any(|entry| entry.label == LABEL)
        })
        .unwrap();
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    offers
}

/// Runs the command from the palette and answers its question with `answer`.
fn run_and_answer(answer: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line(LABEL, cx);
    cx.run_until_parked();
    assert_eq!(
        cx.pending_prompt(),
        Some((
            QUESTION.into(),
            "The hook does nothing outside Ruta.".into()
        ))
    );
    cx.simulate_prompt_answer(answer);
    cx.run_until_parked();
}

#[gpui::test]
fn turn_on_puts_the_hook_after_the_opening_brace(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings(
        "claude-notifications-on",
        "{\n  \"theme\": \"dark\"\n}\n",
        cx,
    );
    assert!(palette_offers(&window, &mut cx));
    run_and_answer("Turn on", &mut cx);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("{\"hooks\": {\"Notification\": [{\"hooks\": [{\"type\": \"command\"")
    );
    assert!(text.ends_with("]},\n  \"theme\": \"dark\"\n}\n"));
    assert_eq!(reading(&path), Reading::Hooked);
    assert!(!text.contains("preferredNotifChannel"));
    assert!(!palette_offers(&window, &mut cx));
    assert_eq!(problem_headings(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn not_now_writes_nothing_and_the_command_stays(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings(
        "claude-notifications-not-now",
        r#"{"preferredNotifChannel": "auto"}"#,
        cx,
    );
    run_and_answer("Not now", &mut cx);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"preferredNotifChannel": "auto"}"#
    );
    assert!(palette_offers(&window, &mut cx));
}

#[gpui::test]
fn a_value_the_user_chose_gets_no_command(cx: &mut TestAppContext) {
    let (window, mut cx, _) = open_with_settings(
        "claude-notifications-chosen",
        r#"{"preferredNotifChannel": "iterm2"}"#,
        cx,
    );
    assert!(!palette_offers(&window, &mut cx));
}

#[gpui::test]
fn the_bell_set_before_gets_no_command_or_button_and_the_file_stays_as_it_is(
    cx: &mut TestAppContext,
) {
    let text = r#"{"preferredNotifChannel": "terminal_bell"}"#;
    let (window, mut cx, path) = open_with_settings("claude-notifications-bell", text, cx);
    assert!(!palette_offers(&window, &mut cx));
    run_claude(window, &path, &mut cx);
    assert!(!button_is_drawn(&mut cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

#[gpui::test]
fn a_file_with_ruta_s_hook_gets_no_command_or_button(cx: &mut TestAppContext) {
    let text = claude_settings::hooked(Some(r#"{"theme": "dark"}"#)).unwrap();
    let (window, mut cx, path) = open_with_settings("claude-notifications-hooked", &text, cx);
    assert!(!palette_offers(&window, &mut cx));
    run_claude(window, &path, &mut cx);
    assert!(!button_is_drawn(&mut cx));
}

#[gpui::test]
fn a_file_that_isn_t_json_stays_as_it_is_and_the_problems_box_names_it(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings("claude-notifications-invalid", "{}", cx);
    // The file breaks after Ruta read it, so the palette still offers the command.
    std::fs::write(&path, "{\"theme\": \"dark\",}").unwrap();
    run_and_answer("Turn on", &mut cx);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"theme\": \"dark\",}"
    );
    assert_eq!(
        problem_headings(&window, &mut cx),
        [format!(
            "Ruta didn't turn on Claude Code's notifications in {}:",
            path.display()
        )]
    );
    assert_eq!(
        problems(&window, &mut cx),
        ["It isn't valid JSON: trailing comma at line 1 column 18"]
    );
}

#[gpui::test]
fn a_file_that_isn_t_json_at_launch_shows_in_the_problems_box_and_gets_no_command(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) = open_with_settings(
        "claude-notifications-invalid-at-launch",
        "{\"theme\": \"dark\",}",
        cx,
    );
    assert_eq!(
        problem_headings(&window, &mut cx),
        [format!(
            "Ruta didn't turn on Claude Code's notifications in {}:",
            path.display()
        )]
    );
    assert_eq!(
        problems(&window, &mut cx),
        ["It isn't valid JSON: trailing comma at line 1 column 18"]
    );
    assert!(!palette_offers(&window, &mut cx));
}

#[gpui::test]
fn a_file_that_can_t_be_read_at_launch_shows_in_the_problems_box_and_gets_no_command(
    cx: &mut TestAppContext,
) {
    // A folder at the file's path can't be read as a file on any platform.
    let folder = testing::folder("claude-notifications-unreadable-at-launch");
    let path = folder.join("settings.json");
    std::fs::create_dir(&path).unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| claude_notifications::start_at(path.clone(), cx));
    cx.run_until_parked();
    assert_eq!(
        problem_headings(&window, &mut cx),
        [format!(
            "Ruta didn't turn on Claude Code's notifications in {}:",
            path.display()
        )]
    );
    let lines = problems(&window, &mut cx);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("reading the file: "), "{lines:?}");
    assert!(!palette_offers(&window, &mut cx));
}

#[gpui::test]
fn the_button_shows_once_a_terminal_runs_claude_and_the_file_lacks_the_key_and_the_hook(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) =
        open_with_settings("notifications-button", "{\"theme\": \"dark\"}", cx);
    assert!(!button_is_drawn(&mut cx));
    run_claude(window, &path, &mut cx);
    assert!(button_is_drawn(&mut cx));
}

#[gpui::test]
fn a_value_the_user_chose_gets_no_button(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings(
        "notifications-button-chosen",
        r#"{"preferredNotifChannel": "iterm2"}"#,
        cx,
    );
    run_claude(window, &path, &mut cx);
    assert!(!button_is_drawn(&mut cx));
}

#[gpui::test]
fn the_button_shows_for_claude_code_named_after_its_version(cx: &mut TestAppContext) {
    // The installer links `claude` to the program file `claude/versions/<version>`, and macOS
    // names the process after the file (`docs/facts.md`, Claude Code in Ruta and in tests).
    let (window, mut cx, path) = open_with_settings("notifications-button-version", "{}", cx);
    let folder = path.parent().unwrap();
    run_program(window, &folder.join("2.1.335"), &mut cx);
    assert!(!button_is_drawn(&mut cx));
    press("ctrl-c", &mut cx);
    let program = folder.join("share/claude/versions/2.1.336");
    run_program(window, &program, &mut cx);
    assert!(button_is_drawn(&mut cx));
}

/// Clicks the button and answers its question, which is the palette command's, with `answer`.
fn click_button_and_answer(answer: &str, cx: &mut VisualTestContext) {
    click("notifications-button", 1, cx);
    assert_eq!(
        cx.pending_prompt().map(|(question, _)| question),
        Some(QUESTION.into())
    );
    cx.simulate_prompt_answer(answer);
    cx.run_until_parked();
}

/// A window whose settings file lacks the key, with `claude` running in its focused terminal
/// and the button in its toolbar.
fn window_with_button(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let (window, mut cx, path) = open_with_settings(name, "{}", cx);
    run_claude(window, &path, &mut cx);
    assert!(button_is_drawn(&mut cx));
    (window, cx, path)
}

#[gpui::test]
fn not_now_on_the_button_hides_it_for_good_and_the_command_stays(cx: &mut TestAppContext) {
    let (window, mut cx, path) = window_with_button("notifications-button-not-now", cx);
    click_button_and_answer("Not now", &mut cx);
    assert!(!button_is_drawn(&mut cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
    press("ctrl-c", &mut cx);
    let id = focused(&window, &mut cx);
    wait_for("claude ends", &mut cx, |cx| {
        title(&window, id, cx) != "claude"
    });
    run_claude(window, &path, &mut cx);
    assert!(!button_is_drawn(&mut cx));
    assert!(palette_offers(&window, &mut cx));
}

#[gpui::test]
fn turn_on_on_the_button_hides_it_once_the_file_has_the_hook(cx: &mut TestAppContext) {
    let (_window, mut cx, path) = window_with_button("notifications-button-on", cx);
    click_button_and_answer("Turn on", &mut cx);
    assert!(!button_is_drawn(&mut cx));
    assert_eq!(reading(&path), Reading::Hooked);
}

#[gpui::test]
fn a_key_set_by_hand_hides_the_button_when_a_terminal_next_starts_claude(cx: &mut TestAppContext) {
    let (window, mut cx, path) = window_with_button("notifications-button-by-hand", cx);
    std::fs::write(&path, r#"{"preferredNotifChannel": "terminal_bell"}"#).unwrap();
    press("ctrl-c", &mut cx);
    let id = focused(&window, &mut cx);
    wait_for("claude ends", &mut cx, |cx| {
        title(&window, id, cx) != "claude"
    });
    assert!(button_is_drawn(&mut cx));
    run_claude(window, &path, &mut cx);
    assert!(!button_is_drawn(&mut cx));
}

#[gpui::test]
fn the_button_waits_for_the_read_that_claude_code_starts(cx: &mut TestAppContext) {
    let (_window, mut cx, path) = open_with_settings("notifications-button-waits", "{}", cx);
    std::fs::write(&path, r#"{"preferredNotifChannel": "terminal_bell"}"#).unwrap();
    // The window would draw the button from what the read at launch found.
    cx.update(|_, cx| {
        claude_notifications::claude_code_started(cx);
        assert!(!claude_notifications::shows_button(cx));
    });
    assert!(!button_is_drawn(&mut cx));
}
