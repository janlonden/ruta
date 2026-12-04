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

#[gpui::test]
fn a_file_that_isn_t_json_at_launch_shows_in_the_problems_box_and_gets_no_command(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) = open_with_settings(
        "claude-bell-invalid-at-launch",
        "{\"theme\": \"dark\",}",
        cx,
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
    assert!(!palette_offers(&window, &mut cx));
}

/// Runs a copy of `sleep` at `program` in the focused terminal and waits until the window's
/// poll has seen it, which starts a read of the settings file. The terminal's foreground
/// command then has the program's file name, as Claude Code's has.
fn run_program(window: &WindowHandle<RutaWindow>, program: &Path, cx: &mut VisualTestContext) {
    testing::copy_sleep(program);
    type_line(&format!("'{}' 60", program.display()), cx);
    let name = program.file_name().unwrap().to_str().unwrap();
    let id = focused(window, cx);
    wait_for("the poll sees the program", cx, |cx| {
        title(window, id, cx) == name
    });
    cx.run_until_parked();
}

/// Runs a program named `claude` in the focused terminal, as `run_program` does.
fn run_claude(window: &WindowHandle<RutaWindow>, path: &Path, cx: &mut VisualTestContext) {
    let program = path.parent().unwrap().join("bin").join("claude");
    run_program(window, &program, cx);
}

/// Whether the toolbar shows the pill that turns on the bell.
fn pill_is_drawn(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("claude-bell-pill").is_some()
}

#[gpui::test]
fn the_pill_shows_once_a_terminal_runs_claude_and_the_file_lacks_the_key(cx: &mut TestAppContext) {
    let (window, mut cx, path) =
        open_with_settings("claude-bell-pill", "{\"theme\": \"dark\"}", cx);
    assert!(!pill_is_drawn(&mut cx));
    run_claude(&window, &path, &mut cx);
    assert!(pill_is_drawn(&mut cx));
}

#[gpui::test]
fn a_value_the_user_chose_gets_no_pill(cx: &mut TestAppContext) {
    let (window, mut cx, path) = open_with_settings(
        "claude-bell-pill-chosen",
        r#"{"preferredNotifChannel": "iterm2"}"#,
        cx,
    );
    run_claude(&window, &path, &mut cx);
    assert!(!pill_is_drawn(&mut cx));
}

#[gpui::test]
fn the_pill_shows_for_claude_code_named_after_its_version(cx: &mut TestAppContext) {
    // The installer links `claude` to the program file `claude/versions/<version>`, and macOS
    // names the process after the file (`docs/facts.md`, Claude Code in Ruta and in tests).
    let (window, mut cx, path) = open_with_settings("claude-bell-pill-version", "{}", cx);
    let folder = path.parent().unwrap();
    run_program(&window, &folder.join("2.1.335"), &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    press("ctrl-c", &mut cx);
    let program = folder.join("share/claude/versions/2.1.336");
    run_program(&window, &program, &mut cx);
    assert!(pill_is_drawn(&mut cx));
}

/// Clicks the pill and answers its question, which is the palette command's, with `answer`.
fn click_pill_and_answer(answer: &str, cx: &mut VisualTestContext) {
    click("claude-bell-pill", 1, cx);
    assert_eq!(
        cx.pending_prompt().map(|(question, _)| question),
        Some(
            "Claude Code doesn't tell Ruta when it waits for you. Turn on its terminal bell?"
                .into()
        )
    );
    cx.simulate_prompt_answer(answer);
    cx.run_until_parked();
}

/// A window whose settings file lacks the key, with `claude` running in its focused terminal
/// and the pill in its toolbar.
fn window_with_pill(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let (window, mut cx, path) = open_with_settings(name, "{}", cx);
    run_claude(&window, &path, &mut cx);
    assert!(pill_is_drawn(&mut cx));
    (window, cx, path)
}

#[gpui::test]
fn not_now_on_the_pill_hides_it_for_good_and_the_command_stays(cx: &mut TestAppContext) {
    let (window, mut cx, path) = window_with_pill("claude-bell-pill-not-now", cx);
    click_pill_and_answer("Not now", &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
    press("ctrl-c", &mut cx);
    let id = focused(&window, &mut cx);
    wait_for("claude ends", &mut cx, |cx| {
        title(&window, id, cx) != "claude"
    });
    run_claude(&window, &path, &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    assert!(palette_offers(&window, &mut cx));
}

#[gpui::test]
fn turn_on_on_the_pill_hides_it_once_the_file_has_the_key(cx: &mut TestAppContext) {
    let (_window, mut cx, path) = window_with_pill("claude-bell-pill-on", cx);
    click_pill_and_answer("Turn on", &mut cx);
    assert!(!pill_is_drawn(&mut cx));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\"preferredNotifChannel\": \"terminal_bell\"}"
    );
}

#[gpui::test]
fn a_key_set_by_hand_hides_the_pill_when_a_terminal_next_starts_claude(cx: &mut TestAppContext) {
    let (window, mut cx, path) = window_with_pill("claude-bell-pill-by-hand", cx);
    std::fs::write(&path, r#"{"preferredNotifChannel": "terminal_bell"}"#).unwrap();
    press("ctrl-c", &mut cx);
    let id = focused(&window, &mut cx);
    wait_for("claude ends", &mut cx, |cx| {
        title(&window, id, cx) != "claude"
    });
    assert!(pill_is_drawn(&mut cx));
    run_claude(&window, &path, &mut cx);
    assert!(!pill_is_drawn(&mut cx));
}

#[gpui::test]
fn the_pill_waits_for_the_read_that_claude_code_starts(cx: &mut TestAppContext) {
    let (_window, mut cx, path) = open_with_settings("claude-bell-pill-waits", "{}", cx);
    std::fs::write(&path, r#"{"preferredNotifChannel": "terminal_bell"}"#).unwrap();
    // The window would draw the pill from what the read at launch found.
    cx.update(|_, cx| {
        claude_bell::claude_code_started(cx);
        assert!(!claude_bell::shows_pill(cx));
    });
    assert!(!pill_is_drawn(&mut cx));
}
