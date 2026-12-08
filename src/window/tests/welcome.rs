//! The welcome box over the grid, from `docs/design.md`, section "Welcome": how the palette shows
//! it again, the keys it shows and how it gives the keyboard back. The launch that shows it
//! first is in `windows/tests.rs`.

use gpui::TestAppContext;

use super::*;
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
                    format!("{} {}", row.label, keys.join(" "))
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
fn the_welcome_shows_the_six_things_with_their_keys(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("welcome-keys"), cx);
    show_welcome(&mut cx);
    let expected = if cfg!(target_os = "macos") {
        [
            "Command palette ⇧⌘P",
            "New terminal ⌘T",
            "Split side by side ⌘D",
            "Move the focus ⌥⌘←↓↑→",
            "Find a file ⌘P",
            "Open a file path shown in a terminal ⌘click",
        ]
    } else {
        [
            "Command palette Ctrl+Shift+P",
            "New terminal Ctrl+Shift+T",
            "Split side by side Ctrl+Shift+D",
            "Move the focus Ctrl+Shift+Alt+←↓↑→",
            "Find a file Ctrl+Shift+Alt+P",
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
            "Move the focus Ctrl+Shift+Alt+Left Ctrl+Shift+Alt+Down Super+J \
             Ctrl+Shift+Alt+Right",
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
