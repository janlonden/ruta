//! Links in a terminal's text: a URL or an OSC 8 hyperlink that the link modifier, `⌘` on macOS
//! and Ctrl on Linux, shows and opens (`docs/design.md`, Mouse). GPUI's test platform records
//! the URL that `open_url` gets, and `opened_url` reads it.

use gpui::{Modifiers, TestAppContext};

use super::mouse::text_point;
use super::*;

/// `⌘` on macOS and Ctrl on Linux.
fn link_modifier() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    }
}

/// Runs `command` after `clear` in the terminal with the keyboard, and waits until the screen
/// starts with `shown`.
fn print(
    command: &str,
    shown: &str,
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    type_line(&format!("clear; {command}"), cx);
    wait_for("the shell prints the line", cx, |cx| {
        screen_text(window, id, cx).starts_with(shown)
    });
}

#[gpui::test]
fn a_click_with_the_link_modifier_opens_a_url_in_the_text(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-url"), cx);
    let id = focused(&window, &mut cx);
    print(
        "echo https://example.com/$((6*7)).",
        "https://example.com/42.",
        &window,
        id,
        &mut cx,
    );

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/42"));
}

#[gpui::test]
fn a_click_with_the_link_modifier_opens_an_osc_8_hyperlink(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("link-osc-8"), cx);
    let id = focused(&window, &mut cx);
    print(
        r"printf '\033]8;;mailto:jan@example.com\033\\mail\033]8;;\033\\ me\n'",
        "mail me",
        &window,
        id,
        &mut cx,
    );

    cx.simulate_click(text_point(1., 0.), link_modifier());
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some("mailto:jan@example.com"));
}
