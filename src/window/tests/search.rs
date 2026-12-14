//! The search row of a terminal: `⌘F` opens it, typing finds the newest match in the
//! scrollback and the screen, Enter and Shift+Enter move between matches, and Esc or the
//! "close" label closes it.

use alacritty_terminal::grid::Dimensions;
use gpui::{Modifiers, TestAppContext};

use super::mouse::{drag, selection, text_point};
use super::*;
use crate::actions::Find;
use crate::colors::Theme;
use crate::look::PADDING_BOTTOM;
use crate::terminal_view::OUTPUT_PAUSE;

/// Prints three lines "found 1" to "found 3" into terminal `id`, each 100 lines above the
/// next, and waits for the last line. The typed command doesn't hold the word "found", so
/// only the output matches it.
fn print_three_matches(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once(
        "for n in 1 2 3; do printf 'fou%s %s\\n' nd $n; seq 1 100; done; echo done-$((6*7))",
        cx,
    );
    wait_for("the shell prints the last line", cx, |cx| {
        screen_text(window, id, cx).contains("done-42")
    });
}

/// The text of the current match of terminal `id`'s search, while its search row is open.
fn current_match(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            let view = this.terminal(id).unwrap().read(cx);
            let term = view.pty().term().lock();
            let found = view.search()?.current(&term)?;
            Some(term.bounds_to_string(*found.start(), *found.end()))
        })
        .unwrap()
}

/// Whether the current match of terminal `id` lies on its screen at the current scroll.
fn current_match_shows(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> bool {
    window
        .read_with(cx, |this, cx| {
            let view = this.terminal(id).unwrap().read(cx);
            let term = view.pty().term().lock();
            let Some(found) = view.search().and_then(|search| search.current(&term)) else {
                return false;
            };
            let top = -(term.grid().display_offset() as i32);
            let bottom = top + term.screen_lines() as i32;
            (top..bottom).contains(&found.start().line.0)
        })
        .unwrap()
}

/// The text of terminal `id`'s screen at the bottom of the scrollback, also while the
/// terminal is scrolled up.
fn bottom_text(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> String {
    use alacritty_terminal::index::{Column, Line, Point};
    read_term(window, id, cx, |term| {
        let end = Point::new(term.bottommost_line(), term.last_column());
        term.bounds_to_string(Point::new(Line(0), Column(0)), end)
    })
}

/// How many lines terminal `id` is scrolled up into its scrollback.
fn display_offset(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> usize {
    read_term(window, id, cx, |term| term.grid().display_offset())
}

/// The note that terminal `id`'s search row draws, such as "3 of 17", or `None` when the row
/// draws none.
fn shown_note(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Option<String> {
    cx.debug_bounds("search-row-note")?;
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).search_note()
        })
        .unwrap()
}

fn row_is_open(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> bool {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).search().is_some()
        })
        .unwrap()
}

/// Whether the field of terminal `id`'s search row has the keyboard.
fn row_has_keyboard(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> bool {
    window
        .update(cx, |this, window, cx| {
            this.terminal(id)
                .unwrap()
                .read(cx)
                .search_field_has_keyboard(window, cx)
        })
        .unwrap()
}

#[gpui::test]
fn cmd_f_opens_the_search_row_with_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-opens"), cx);
    let id = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    assert!(row_is_open(&window, id, &mut cx));
    assert!(row_has_keyboard(&window, id, &mut cx));
    assert!(!has_keyboard(&window, id, &mut cx));
}

/// The search row mirrors the title row: its middle is as far from the terminal's bottom edge
/// as the title row's middle is from the top edge, and the space under the text stays above it
/// (`docs/design.md`, Look). Checked at the default font size and at 16.
#[gpui::test]
fn the_search_row_sits_on_the_bottom_edge_with_the_space_under_the_text_above_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-bottom-edge"), cx);
    let id = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.run_until_parked();
        let terminal = cx
            .debug_bounds(format!("terminal-{}: focused", id.0).leak())
            .unwrap();
        let title = cx
            .debug_bounds(format!("title-row-{}: Idle", id.0).leak())
            .unwrap();
        let row = cx.debug_bounds("search-row").unwrap();
        let text = cx.debug_bounds("terminal-text").unwrap();
        assert_eq!(row.bottom(), terminal.bottom(), "at a change of {change}");
        assert_eq!(
            terminal.bottom() - row.center().y,
            title.center().y - terminal.top(),
            "at a change of {change}"
        );
        assert_eq!(
            row.top() - text.bottom(),
            px(PADDING_BOTTOM),
            "at a change of {change}"
        );
    }
}

#[gpui::test]
fn typing_goes_to_the_newest_match_and_scrolls_the_scrollback_to_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-typing"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found");
    cx.run_until_parked();
    assert_eq!(
        current_match(&window, id, &mut cx).as_deref(),
        Some("found")
    );
    // "found 3" is more than 100 lines above the bottom, so the terminal scrolled up to it.
    assert!(display_offset(&window, id, &mut cx) > 0);
    assert!(current_match_shows(&window, id, &mut cx));
    cx.simulate_input(" 3");
    cx.run_until_parked();
    assert_eq!(
        current_match(&window, id, &mut cx).as_deref(),
        Some("found 3")
    );
}

#[gpui::test]
fn enter_goes_to_older_matches_and_shift_enter_to_newer_ones_up_to_the_ends(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-enter"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found ");
    cx.run_until_parked();
    let mut steps = Vec::new();
    for key in [
        "enter",
        "enter",
        "enter",
        "shift-enter",
        "shift-enter",
        "shift-enter",
    ] {
        press(key, &mut cx);
        // The match is "found " and the number after it tells which one is current.
        let line = window
            .read_with(&cx, |this, cx| {
                let view = this.terminal(id).unwrap().read(cx);
                let term = view.pty().term().lock();
                let found = view.search().unwrap().current(&term).unwrap();
                let mut after = *found.end();
                after.column += 1;
                term.bounds_to_string(after, after)
            })
            .unwrap();
        assert!(current_match_shows(&window, id, &mut cx));
        steps.push(line);
    }
    assert_eq!(steps, ["2", "1", "1", "2", "3", "3"]);
}

#[gpui::test]
fn a_query_without_a_match_says_so_and_leaves_the_scroll(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-none"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found");
    cx.run_until_parked();
    let scrolled = display_offset(&window, id, &mut cx);
    cx.simulate_input("x");
    cx.run_until_parked();
    assert_eq!(
        shown_note(&window, id, &mut cx).as_deref(),
        Some("No match")
    );
    assert_eq!(current_match(&window, id, &mut cx), None);
    assert_eq!(display_offset(&window, id, &mut cx), scrolled);
}

#[gpui::test]
fn the_row_counts_the_matches_and_enter_and_shift_enter_change_the_place(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-count"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    assert_eq!(shown_note(&window, id, &mut cx), None);
    cx.simulate_input("found");
    cx.run_until_parked();
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("1 of 3"));
    press("enter", &mut cx);
    press("enter", &mut cx);
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("3 of 3"));
    press("shift-enter", &mut cx);
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("2 of 3"));
}

#[gpui::test]
fn output_while_the_row_is_open_counts_new_matches_and_keeps_the_current_one(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-output"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    // The shell prints a fourth match and 50 lines after it once it reads a line.
    testing::type_line_at_once("read x; printf 'fou%s 4\\n' nd; seq 1 50", &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found ");
    press("enter", &mut cx);
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("2 of 3"));
    // The place counts from the newest match, so a new match below moves it up by one.
    write_to_shell(&window, id, b"\n", &mut cx);
    // The first search can run between the fourth match and the 50 lines, which then scroll
    // the current match up before the next search.
    wait_for("the 50 lines arrive", &mut cx, |cx| {
        read_term(&window, id, cx, |term| {
            let grid = term.grid();
            (grid.topmost_line().0..=grid.bottommost_line().0).any(|line| {
                let row = &grid[alacritty_terminal::index::Line(line)];
                let text: String = (0..grid.columns())
                    .map(|column| row[alacritty_terminal::index::Column(column)].c)
                    .collect();
                text.trim_end() == "50"
            })
        })
    });
    let current_text = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                let view = this.terminal(id).unwrap().read(cx);
                let term = view.pty().term().lock();
                let found = view.search().unwrap().current(&term).unwrap();
                let mut after = *found.end();
                after.column += 1;
                term.bounds_to_string(*found.start(), after)
            })
            .unwrap()
    };
    wait_for("the search after the last output", &mut cx, |cx| {
        shown_note(&window, id, cx).as_deref() == Some("3 of 4") && current_text(cx) == "found 2"
    });
}

#[gpui::test]
fn output_during_the_pause_after_a_search_is_found_when_the_pause_ends(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-pause"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    // Once the shell reads a line, it prints a line, which starts the pause, and a fourth match
    // after a wait.
    testing::type_line_at_once(
        "read x; echo first; sleep 0.3; printf 'fou%s 4\\n' nd",
        &mut cx,
    );
    press("cmd-f", &mut cx);
    cx.simulate_input("found ");
    cx.run_until_parked();
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("1 of 3"));
    write_to_shell(&window, id, b"\n", &mut cx);
    // The app's clock stands still here, so the pause doesn't end.
    testing::wait_for("the fourth match arrives", || {
        cx.run_until_parked();
        bottom_text(&window, id, &mut cx).contains("found 4")
    });
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("1 of 3"));
    cx.executor().advance_clock(OUTPUT_PAUSE);
    cx.run_until_parked();
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("2 of 4"));
}

#[gpui::test]
fn clearing_the_scrollback_finds_the_query_again(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-clear"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found");
    cx.run_until_parked();
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("1 of 3"));
    // Clearing the scrollback sends the shell nothing, so no output follows it.
    press("cmd-k", &mut cx);
    assert_eq!(
        shown_note(&window, id, &mut cx).as_deref(),
        Some("No match")
    );
    assert_eq!(current_match(&window, id, &mut cx), None);
}

#[gpui::test]
fn on_the_alternate_screen_the_search_covers_the_screen_only(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-alternate"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    // A fourth match on the alternate screen, which stays while the shell waits for a line.
    testing::type_line_at_once("printf '\\033[?1049hfou%s 4\\n' nd; read x", &mut cx);
    wait_for("the shell prints on the alternate screen", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("found 4")
    });
    press("cmd-f", &mut cx);
    cx.simulate_input("found");
    cx.run_until_parked();
    assert_eq!(shown_note(&window, id, &mut cx).as_deref(), Some("1 of 1"));
}

#[gpui::test]
fn esc_closes_the_row_scrolls_to_the_bottom_and_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-esc"), cx);
    let id = focused(&window, &mut cx);
    print_three_matches(&window, id, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("found");
    cx.run_until_parked();
    press("escape", &mut cx);
    assert!(!row_is_open(&window, id, &mut cx));
    assert_eq!(display_offset(&window, id, &mut cx), 0);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn the_close_label_closes_the_row(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-close"), cx);
    let id = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    click("search-row-close", 1, &mut cx);
    assert!(!row_is_open(&window, id, &mut cx));
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn the_config_file_can_change_the_key_of_find(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-key"), cx);
    let id = focused(&window, &mut cx);
    change_config("[keys]\nfind = \"cmd-ctrl-g\"\n", &mut cx);
    cx.simulate_keystrokes("cmd-ctrl-g");
    cx.run_until_parked();
    assert!(row_is_open(&window, id, &mut cx));
}

#[gpui::test]
fn the_palette_runs_find_in_the_terminal_it_opened_from(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-palette"), cx);
    let id = focused(&window, &mut cx);
    cx.dispatch_action(CommandPalette);
    cx.simulate_input("Find");
    cx.run_until_parked();
    // The palette lists "Find" before "Find a file", in the order of the commands.
    press("enter", &mut cx);
    assert!(row_is_open(&window, id, &mut cx));
    assert!(row_has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_window_key_from_the_row_runs_and_the_row_gets_the_keyboard_back_after_a_box(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-box"), cx);
    let id = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    cx.dispatch_action(CommandPalette);
    assert!(palette_is_open(&window, &mut cx));
    press("escape", &mut cx);
    assert!(row_has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_click_in_the_search_row_of_another_terminal_focuses_that_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-click-row"), cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    let first = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    press("cmd-t", &mut cx);
    assert_ne!(focused(&window, &mut cx), first);
    click("search-row-field", 1, &mut cx);
    assert_eq!(focused(&window, &mut cx), first);
    assert!(row_has_keyboard(&window, first, &mut cx));
}

/// Presses `keys` in a screenshot window, one after another. `Keystroke::parse` takes a
/// `&'static str`.
fn press_in(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, keys: &[&'static str]) {
    cx.update_window(window.into(), |_, window, cx| {
        for key in keys {
            window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        }
    })
    .unwrap();
    repaint(cx, window);
}

#[test]
fn the_current_match_is_drawn_on_yellow_and_the_other_matches_on_a_faint_yellow() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-find"));
    // "beta" alone on the third and the fifth line, with the cursor hidden and sent home.
    print(
        &mut cx,
        window,
        "\x1b[?25l\x1b[2J\x1b[3;1Hbeta\x1b[5;1Hbeta\x1b[H",
    );
    dispatch(&mut cx, window, Find);
    repaint(&mut cx, window);
    press_in(&mut cx, window, &["b", "e", "t", "a"]);
    let image = screenshot(&mut cx, window);
    dump(&image, "find-current-match");

    // Four character cells of about 7.4 pixels, on one line of 18. The newest match, on the
    // fifth line, is current.
    let size = |(xs, ys): (Range<u32>, Range<u32>)| {
        (
            xs.len() as f32 / SCALE,
            ys.len() as f32 / SCALE,
            ys.start as f32 / SCALE,
        )
    };
    let (width, height, current_top) = size(extent(&image, Theme::light().yellow()));
    assert!((28.0..31.0).contains(&width), "the yellow is {width} wide");
    assert!(
        (17.0..19.0).contains(&height),
        "the yellow is {height} high"
    );
    // The light theme's yellow, #b25000, at 0.35 over the white of the focused terminal.
    let faint = Rgb {
        r: 0xe4,
        g: 0xc2,
        b: 0xa6,
    };
    // The white text on the current match blends into the same color at its edges, so the
    // faint yellow is looked for above the current match only.
    let above = 0.0..current_top;
    let width_of_image = image.width() as f32 / SCALE;
    let (width, height, other_top) =
        size(extent_where(&image, 0.0..width_of_image, above, is(faint)));
    assert!(
        (28.0..31.0).contains(&width),
        "the faint yellow is {width} wide"
    );
    assert!(
        (17.0..19.0).contains(&height),
        "the faint yellow is {height} high"
    );
    let lines_above = (current_top - other_top) / 18.;
    assert!(
        (1.9..2.1).contains(&lines_above),
        "the other match is {lines_above} lines above the current one"
    );
}

#[gpui::test]
fn cmd_f_in_the_open_row_selects_the_query_so_typing_replaces_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-again"), cx);
    let id = focused(&window, &mut cx);
    press("cmd-f", &mut cx);
    cx.simulate_input("abc");
    press("cmd-f", &mut cx);
    cx.simulate_input("x");
    cx.run_until_parked();
    let query = window
        .read_with(&cx, |this, cx| {
            this.terminal(id)
                .unwrap()
                .read(cx)
                .search_query(cx)
                .unwrap()
        })
        .unwrap();
    assert_eq!(query, "x");
}

#[gpui::test]
fn cmd_f_with_a_selection_opens_the_row_with_an_empty_query(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-selection"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once("clear; echo select-$((6*7))", &mut cx);
    wait_for("the shell prints the line", &mut cx, |cx| {
        screen_text(&window, id, cx).starts_with("select-42")
    });
    drag(
        text_point(1., 0.),
        text_point(60., 0.),
        Modifiers::default(),
        &mut cx,
    );
    let selected = selection(&window, id, &mut cx).unwrap_or_default();
    assert!(selected.starts_with("select"), "selected {selected:?}");

    press("cmd-f", &mut cx);
    let query = window
        .read_with(&cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).search_query(cx)
        })
        .unwrap();
    assert_eq!(query.as_deref(), Some(""));
}

#[gpui::test]
fn the_link_modifier_shows_no_link_while_the_search_row_has_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("find-link"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once("clear; echo https://example.com/$((6*7))", &mut cx);
    wait_for("the shell prints the URL", &mut cx, |cx| {
        screen_text(&window, id, cx).starts_with("https://example.com/42")
    });
    let shows_link = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                this.terminal(id).unwrap().read(cx).shows_link()
            })
            .unwrap()
    };
    let link_modifier = if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    };
    press("cmd-f", &mut cx);
    cx.simulate_mouse_move(text_point(1., 0.), None, Modifiers::default());
    cx.simulate_modifiers_change(link_modifier);
    cx.run_until_parked();
    assert!(!shows_link(&mut cx));
}
