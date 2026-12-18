//! The keys bar over the bottom of the grid, from `docs/design.md`, section "Keyboard": `⌘` held
//! alone on macOS shows it, and "Show the keys" in the palette shows it on every platform. A
//! key or a click hides it and acts as it does without the bar.

use std::time::Duration;

use gpui::{Modifiers, TestAppContext};

use super::*;
use crate::keys_bar::HOLD;
use crate::look::GAP;

/// Whether the window draws the keys bar.
fn shows_keys_bar(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("keys-bar").is_some()
}

/// Holds the modifiers `held` down for `duration`.
fn hold(held: Modifiers, duration: Duration, cx: &mut VisualTestContext) {
    cx.simulate_modifiers_change(held);
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

/// Runs "Show the keys" from the palette.
fn show_the_keys(cx: &mut VisualTestContext) {
    press("cmd-shift-p", cx);
    type_line("show the keys", cx);
    cx.run_until_parked();
}

#[gpui::test]
fn show_the_keys_in_the_palette_shows_the_keys_bar_until_the_next_key_or_click(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = open(&testing::folder("keys-bar-palette"), cx);

    show_the_keys(&mut cx);
    cx.executor().advance_clock(10 * HOLD);
    assert!(shows_keys_bar(&mut cx));
    let button = bounds("sidebar-button", &mut cx);
    let key = bounds("sidebar-button-key", &mut cx);
    assert_eq!(
        key.left() - button.right(),
        px(GAP),
        "the space before the key"
    );
    assert_eq!(key.center().y, button.center().y, "the key's middle");
    press("a", &mut cx);
    assert!(cx.debug_bounds("sidebar-button-key").is_none());
    assert!(!shows_keys_bar(&mut cx));

    show_the_keys(&mut cx);
    assert!(shows_keys_bar(&mut cx));
    click("grid", 1, &mut cx);
    assert!(!shows_keys_bar(&mut cx));
}

/// In a window too narrow for its keys on one line, the keys bar keeps the sheet's margin from
/// the terminals at each side and from the window's bottom edge.
#[gpui::test]
fn in_a_narrow_window_the_keys_bar_keeps_24_from_the_terminals_and_the_bottom_edge(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("keys-bar-narrow"), cx);
    cx.simulate_resize(size(px(500.), px(700.)));
    for font_size in [12., 16.] {
        change_config(&format!("[font]\nsize = {font_size}"), &mut cx);
        window.update(&mut cx, RutaWindow::show_keys_bar).unwrap();
        let bar = bounds("keys-bar", &mut cx);
        let terminal = focused_box(&window, &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}: {bar:?} over {terminal:?}");
        // The layout rounds each edge to a device pixel, half a pixel on the test's screen.
        for (space, what) in [
            (bar.left() - terminal.left(), "the space at the left"),
            (terminal.right() - bar.right(), "the space at the right"),
            (px(700.) - bar.bottom(), "the space under it"),
        ] {
            assert!((f32::from(space) - 24.).abs() <= 0.5, "{}", at(what));
        }
        press("a", &mut cx);
    }
}

#[gpui::test]
fn a_lone_modifier_tapped_keeps_the_keys_bar_that_show_the_keys_showed(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("keys-bar-lone-modifier"), cx);

    show_the_keys(&mut cx);
    for tapped in [
        Modifiers::shift(),
        Modifiers::control(),
        Modifiers::command(),
    ] {
        cx.simulate_modifiers_change(tapped);
        cx.simulate_modifiers_change(Modifiers::none());
        assert!(shows_keys_bar(&mut cx), "{tapped:?}");
    }
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn no_modifier_held_alone_shows_the_keys_bar_on_linux(cx: &mut TestAppContext) {
    let (_window, mut cx) = open(&testing::folder("keys-bar-linux"), cx);
    for held in [Modifiers::control(), Modifiers::alt(), Modifiers::command()] {
        hold(held, 10 * HOLD, &mut cx);
        assert!(!shows_keys_bar(&mut cx), "{held:?}");
        cx.simulate_modifiers_change(Modifiers::none());
    }
}

/// `⌘` held alone, which shows the bar on macOS only.
#[cfg(target_os = "macos")]
mod cmd_held {
    use alacritty_terminal::grid::Dimensions;
    use gpui::point;

    use super::super::links::{link_modifier, point_with_link_modifier, run};
    use super::super::system::assert_near;
    use super::*;
    use crate::look::SHEET_MARGIN;

    /// Holds `⌘` alone for `duration`.
    fn hold_cmd(duration: Duration, cx: &mut VisualTestContext) {
        hold(Modifiers::command(), duration, cx);
    }

    #[gpui::test]
    fn cmd_held_alone_for_the_hold_shows_the_keys_bar_over_the_bottom_of_the_grid(
        cx: &mut TestAppContext,
    ) {
        let (_window, mut cx) = open(&testing::folder("keys-bar-held"), cx);
        assert!(!shows_keys_bar(&mut cx));

        hold_cmd(HOLD, &mut cx);
        assert!(shows_keys_bar(&mut cx));
        let bar = bounds("keys-bar", &mut cx);
        let grid = bounds("grid", &mut cx);
        let window_bottom = cx.update(|window, _| window.viewport_size().height);
        assert_near(
            bar.center().x,
            f32::from(grid.center().x),
            "the bar's middle",
        );
        assert_near(
            window_bottom - bar.bottom(),
            SHEET_MARGIN,
            "the space under the bar",
        );
    }

    #[gpui::test]
    fn the_keys_bar_goes_when_the_window_stops_being_active(cx: &mut TestAppContext) {
        let (_window, mut cx) = open(&testing::folder("keys-bar-inactive"), cx);
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();

        // `⌘Tab` moves to another app, which gets the Tab and the release of `⌘`.
        hold_cmd(HOLD, &mut cx);
        assert!(shows_keys_bar(&mut cx));
        cx.deactivate_window();
        assert!(!shows_keys_bar(&mut cx));
    }

    #[gpui::test]
    fn cmd_held_alone_shows_the_keys_bar_after_a_cmd_click_on_the_window_in_the_background(
        cx: &mut TestAppContext,
    ) {
        let (_window, mut cx) = open(&testing::folder("keys-bar-background"), cx);
        cx.deactivate_window();

        // macOS doesn't activate a window on a `⌘`-click, and the app in front gets the
        // release of `⌘`.
        let grid = bounds("grid", &mut cx).center();
        cx.simulate_modifiers_change(Modifiers::command());
        cx.simulate_click(grid, Modifiers::command());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();

        hold_cmd(HOLD, &mut cx);
        assert!(shows_keys_bar(&mut cx));
    }

    #[gpui::test]
    fn cmd_released_before_the_hold_shows_nothing(cx: &mut TestAppContext) {
        let (_window, mut cx) = open(&testing::folder("keys-bar-short"), cx);

        hold_cmd(HOLD.saturating_sub(Duration::from_millis(1)), &mut cx);
        assert!(!shows_keys_bar(&mut cx));
        cx.simulate_modifiers_change(Modifiers::none());
        cx.executor().advance_clock(HOLD);
        assert!(!shows_keys_bar(&mut cx));
    }

    #[gpui::test]
    fn a_key_pressed_with_cmd_runs_its_command_and_hides_the_keys_bar(cx: &mut TestAppContext) {
        let (window, mut cx) = open(&testing::folder("keys-bar-key"), cx);

        hold_cmd(HOLD, &mut cx);
        assert!(shows_keys_bar(&mut cx));
        press("cmd-t", &mut cx);
        assert!(!shows_keys_bar(&mut cx));
        wait_for("the new terminal opens", &mut cx, |cx| {
            rects(&window, cx).len() == 2
        });

        // A key pressed before the hold ends the wait, though `⌘` stays down.
        cx.simulate_modifiers_change(Modifiers::none());
        hold_cmd(HOLD / 2, &mut cx);
        press("cmd-d", &mut cx);
        cx.executor().advance_clock(HOLD);
        assert!(!shows_keys_bar(&mut cx));
        wait_for("the split opens", &mut cx, |cx| {
            rects(&window, cx).len() == 3
        });
    }

    #[gpui::test]
    fn a_key_or_a_press_with_cmd_keeps_the_keys_bar_hidden_until_cmd_is_pressed_again(
        cx: &mut TestAppContext,
    ) {
        let (_window, mut cx) = open(&testing::folder("keys-bar-spent"), cx);

        // `⌘⇧P` opens the palette, and `⌘` stays down once `⇧` is released.
        cx.simulate_modifiers_change(Modifiers::command());
        cx.simulate_modifiers_change(Modifiers::command_shift());
        press("cmd-shift-p", &mut cx);
        hold_cmd(10 * HOLD, &mut cx);
        assert!(!shows_keys_bar(&mut cx), "after a key");
        cx.simulate_modifiers_change(Modifiers::none());
        press("escape", &mut cx);

        let grid = bounds("grid", &mut cx).center();
        cx.simulate_modifiers_change(Modifiers::command_shift());
        cx.simulate_click(grid, Modifiers::command_shift());
        hold_cmd(10 * HOLD, &mut cx);
        assert!(!shows_keys_bar(&mut cx), "after a press");

        cx.simulate_modifiers_change(Modifiers::none());
        hold_cmd(HOLD, &mut cx);
        assert!(shows_keys_bar(&mut cx), "after ⌘ is pressed again");
    }

    #[gpui::test]
    fn a_cmd_click_on_a_link_under_the_keys_bar_opens_the_link_and_hides_the_bar(
        cx: &mut TestAppContext,
    ) {
        let (window, mut cx) = open_without_sidebar(&testing::folder("keys-bar-link"), cx);
        let id = focused(&window, &mut cx);
        let lines = read_term(&window, id, &mut cx, Dimensions::screen_lines);
        let columns = read_term(&window, id, &mut cx, Dimensions::columns);
        // Every line above the prompt holds the URL, so one lies under the bar.
        let url = format!("https://example.com/{}", "7".repeat(columns - 21));
        run(
            &format!("for line in $(seq {}); do echo {url}; done", lines - 1),
            &url,
            &window,
            id,
            &mut cx,
        );

        hold_cmd(HOLD, &mut cx);
        // The bar's top lies over a line above the prompt's.
        let bar = bounds("keys-bar", &mut cx);
        let under_bar = point(bar.center().x, bar.top() + px(1.));
        point_with_link_modifier(under_bar, &mut cx);
        cx.simulate_click(under_bar, link_modifier());
        cx.run_until_parked();
        assert_eq!(cx.opened_url().as_deref(), Some(url.as_str()));
        assert!(!shows_keys_bar(&mut cx));
    }
}
