//! The welcome box over the grid, from `docs/design.md`, section "Welcome": how the palette shows
//! it again, the keys it shows, its offer of Claude Code's notifications and how it gives the
//! keyboard back. The launch that shows it first is in `windows/tests.rs`.

use gpui::TestAppContext;

use super::claude_notifications::{
    LABEL as CLAUDE_LABEL, QUESTION as CLAUDE_QUESTION, open_with_settings,
};
use super::*;
use crate::claude_settings::{self, Reading};
use crate::config::KeyLabel;
use crate::welcome_view::WelcomeView;

fn welcome_is_open(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    window
        .read_with(cx, |this, _| this.welcome().is_some())
        .unwrap()
}

/// Opens the welcome from the palette, as "Show welcome" does.
fn show_welcome(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("show welcome", cx);
}

/// The labels of the welcome's rows to read, each with its keys as one text.
fn key_rows(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            assert!(this.welcome().is_some());
            WelcomeView::key_rows(cx)
                .iter()
                .map(|row| {
                    let keys: Vec<&str> = row.keys.iter().map(KeyLabel::as_str).collect();
                    let hold = if row.held { "hold " } else { "" };
                    format!("{} {hold}{}", row.label, keys.join(" "))
                })
                .collect()
        })
        .unwrap()
}

#[gpui::test]
fn show_welcome_in_the_palette_shows_the_welcome_again(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-palette"), cx);
    show_welcome(&mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert!(welcome_is_open(&window, &mut cx));
}

#[gpui::test]
fn escape_closes_the_welcome_and_gives_the_keyboard_back_to_the_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-escape"), cx);
    let id = focused(&window, &mut cx);
    show_welcome(&mut cx);
    assert!(!has_keyboard(&window, id, &mut cx));

    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!welcome_is_open(&window, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn the_welcome_shows_the_things_to_read_with_their_keys(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-keys"), cx);
    show_welcome(&mut cx);
    let expected: &[&str] = if cfg!(target_os = "macos") {
        &[
            "Command palette ⇧⌘P",
            "New terminal ⌘T",
            "Split side by side ⌘D",
            "Move the focus ⌥⌘←↓↑→",
            "Find a file ⌘P",
            "Open a file path shown in a terminal ⌘click",
            "Show the keys hold ⌘",
        ]
    } else {
        &[
            "Command palette Ctrl+Shift+P",
            "New terminal Ctrl+Shift+T",
            "Split side by side Ctrl+Shift+D",
            "Move the focus Alt+←↓↑→",
            "Find a file Ctrl+Shift+J",
            "Open a file path shown in a terminal Ctrl+click",
        ]
    };
    assert_eq!(key_rows(&window, &mut cx), expected);
}

#[gpui::test]
fn a_rebound_key_shows_in_the_welcome(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-rebound"), cx);
    change_config(
        "[keys]\nnew-terminal = \"cmd-y\"\nfocus-up = \"cmd-j\"\n",
        &mut cx,
    );
    show_welcome(&mut cx);
    let rows = key_rows(&window, &mut cx);
    assert_eq!(rows[1], format!("New terminal {}", label("⌘Y", "Super+Y")));
    // Focus up no longer shares the others' modifiers, so the row shows each key.
    assert_eq!(
        rows[3],
        label(
            "Move the focus ⌥⌘← ⌥⌘↓ ⌘J ⌥⌘→",
            "Move the focus Alt+Left Alt+Down Super+J Alt+Right",
        )
    );
}

#[gpui::test]
fn open_settings_in_the_welcome_opens_the_settings_sheet(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-settings"), cx);
    show_welcome(&mut cx);
    // No action row starts selected, so Enter does nothing until an arrow selects one.
    press("enter", &mut cx);
    assert!(welcome_is_open(&window, &mut cx));

    press("down enter", &mut cx);
    assert!(!welcome_is_open(&window, &mut cx));
    let sheet_is_open = window
        .read_with(&cx, |this, _| this.settings_sheet().is_some())
        .unwrap();
    assert!(sheet_is_open);
}

/// The labels of the welcome's action rows, in the order they show.
fn action_rows(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            this.welcome()
                .unwrap()
                .read(cx)
                .welcome()
                .action_rows()
                .iter()
                .map(|action_row| action_row.label().to_string())
                .collect()
        })
        .unwrap()
}

#[gpui::test]
fn the_welcome_offers_claude_code_s_notifications_while_the_file_lacks_the_hook(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _) =
        open_with_settings("welcome-claude-offer", r#"{"theme": "dark"}"#, cx);
    show_welcome(&mut cx);
    assert_eq!(
        action_rows(&window, &mut cx),
        [CLAUDE_LABEL, "Open settings", "Close"]
    );
}

#[gpui::test]
fn the_welcome_has_no_offer_once_the_file_has_ruta_s_hook(cx: &mut TestAppContext) {
    let text = claude_settings::hooked(Some(r#"{"theme": "dark"}"#)).unwrap();
    let (window, mut cx, _) = open_with_settings("welcome-claude-hooked", &text, cx);
    show_welcome(&mut cx);
    assert_eq!(action_rows(&window, &mut cx), ["Open settings", "Close"]);
}

#[gpui::test]
fn the_welcome_has_no_offer_for_the_bell_set_before(cx: &mut TestAppContext) {
    let (window, mut cx, _) = open_with_settings(
        "welcome-claude-bell",
        r#"{"preferredNotifChannel": "terminal_bell"}"#,
        cx,
    );
    show_welcome(&mut cx);
    assert_eq!(action_rows(&window, &mut cx), ["Open settings", "Close"]);
}

#[gpui::test]
fn the_offer_in_the_welcome_asks_the_question_and_turn_on_adds_the_hook(cx: &mut TestAppContext) {
    let (window, mut cx, path) =
        open_with_settings("welcome-claude-run", r#"{"theme": "dark"}"#, cx);
    show_welcome(&mut cx);
    press("down enter", &mut cx);
    cx.run_until_parked();
    assert!(!welcome_is_open(&window, &mut cx));
    assert_eq!(
        cx.pending_prompt().map(|(question, _)| question),
        Some(CLAUDE_QUESTION.into())
    );
    cx.simulate_prompt_answer("Turn on");
    cx.run_until_parked();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(claude_settings::read(Some(&text)), Reading::Hooked);

    show_welcome(&mut cx);
    assert_eq!(action_rows(&window, &mut cx), ["Open settings", "Close"]);
}

#[gpui::test]
fn the_offer_joins_a_welcome_that_opened_before_the_settings_file_was_read(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("welcome-claude-late");
    let path = folder.join("settings.json");
    std::fs::write(&path, "{}").unwrap();
    let (window, mut cx) = open(&folder, cx);
    show_welcome(&mut cx);
    assert_eq!(action_rows(&window, &mut cx), ["Open settings", "Close"]);

    cx.update(|_, cx| crate::claude_notifications::start_at(path, cx));
    cx.run_until_parked();
    assert_eq!(
        action_rows(&window, &mut cx),
        [CLAUDE_LABEL, "Open settings", "Close"]
    );
}
