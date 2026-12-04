//! The palette's command that turns on Claude Code's bell, run against a settings file in a
//! scratch folder (`docs/design.md`, Claude Code's bell).

use super::*;
use crate::claude_bell;

const LABEL: &str = "Turn on Claude Code's bell";

/// Opens a window that reads Claude Code's settings at `path`, which holds `text`.
fn open_with_settings(
    name: &str,
    text: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let folder = testing::folder(name);
    let path = folder.join("settings.json");
    std::fs::write(&path, text).unwrap();
    let (window, mut cx) = open(&folder, cx);
    cx.update(|_, cx| claude_bell::start_at(path.clone(), cx));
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
            "Claude Code doesn't tell Ruta when it waits for you. Turn on its terminal bell?"
                .into(),
            "Claude Code then rings the bell in every terminal, not only in Ruta.".into()
        ))
    );
    cx.simulate_prompt_answer(answer);
    cx.run_until_parked();
}

#[gpui::test]
fn turn_on_puts_the_key_after_the_opening_brace(cx: &mut TestAppContext) {
    let (window, mut cx, path) =
        open_with_settings("claude-bell-on", "{\n  \"theme\": \"dark\"\n}\n", cx);
    assert!(palette_offers(&window, &mut cx));
    run_and_answer("Turn on", &mut cx);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"preferredNotifChannel\": \"terminal_bell\",\n  \"theme\": \"dark\"\n}\n"
    );
    assert!(!palette_offers(&window, &mut cx));
    assert_eq!(problem_headings(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn not_now_writes_nothing_and_the_command_stays(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings(
        "claude-bell-not-now",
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
        "claude-bell-chosen",
        r#"{"preferredNotifChannel": "iterm2"}"#,
        cx,
    );
    assert!(!palette_offers(&window, &mut cx));
}

#[gpui::test]
fn a_file_that_isn_t_json_stays_as_it_is_and_the_problems_box_names_it(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings("claude-bell-invalid", "{}", cx);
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
            "Ruta didn't turn on Claude Code's bell in {}:",
            path.display()
        )]
    );
    assert_eq!(
        problems(&window, &mut cx),
        ["It isn't valid JSON: trailing comma at line 1 column 18"]
    );
}
