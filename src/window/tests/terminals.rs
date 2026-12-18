//! Terminals in a window driven by the default keys: typing, splitting, closing, focus,
//! copy and paste, and how a terminal is painted.

use alacritty_terminal::grid::Dimensions;
use gpui::TestAppContext;

use super::attention::mark;
use super::*;
use crate::grid::Direction;
use crate::look::{TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT};
use crate::process;
use crate::status::Mark;
use crate::status_poll::STATUS_INTERVAL;

#[gpui::test]
fn a_window_starts_with_one_terminal_that_has_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("start"), cx);
    let terminals = rects(&window, &mut cx);
    assert_eq!(terminals.len(), 1);
    assert_eq!(terminals[0].1, rect(0, 0, COLUMNS, ROWS));
    let (id, _) = terminals[0];
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn typed_text_reaches_the_shell(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("typing"), cx);
    let id = focused(&window, &mut cx);
    type_line("echo ruta-$((40+2))", &mut cx);
    wait_for("the shell prints the sum", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("ruta-42")
    });
}

#[gpui::test]
fn the_editing_keys_send_their_bytes_to_the_shell(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("editing-keys"), cx);
    let id = focused(&window, &mut cx);
    start_cat(&window, id, &mut cx);
    cx.simulate_keystrokes("cmd-left cmd-right cmd-backspace ctrl-backspace enter");
    // Only macOS has the Cmd chords that edit the line. Super with these keys sends nothing
    // on Linux, so only Ctrl+Backspace reaches cat there.
    let codes = label("^A^E^U^W", "^W");
    wait_for("cat prints the control codes", &mut cx, |cx| {
        screen_text(&window, id, cx).contains(&codes)
    });
    assert_eq!(
        screen_text(&window, id, &mut cx).contains("^A"),
        cfg!(target_os = "macos")
    );
}

#[gpui::test]
fn cmd_t_splits_the_focused_terminal_and_cmd_w_closes_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("new"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    assert_ne!(first, second);
    assert_eq!(
        rects(&window, &mut cx),
        vec![(first, rect(0, 0, 12, 12)), (second, rect(12, 0, 12, 12))]
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    assert_eq!(rects(&window, &mut cx), vec![(first, rect(0, 0, 24, 12))]);
    assert_eq!(focused(&window, &mut cx), first);
}

#[gpui::test]
fn the_second_new_terminal_of_a_default_window_stacks_the_halves_of_a_tall_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("tall"), cx);
    cx.simulate_resize(size(px(DEFAULT_WINDOW_WIDTH), px(DEFAULT_WINDOW_HEIGHT)));
    let first = focused(&window, &mut cx);
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    // Beside the sidebar, a terminal of 12 by 12 cells is about 415 pixels wide and 650 high.
    press("cmd-t", &mut cx);
    let third = focused(&window, &mut cx);
    assert_eq!(
        rects(&window, &mut cx),
        vec![
            (first, rect(0, 0, 12, 12)),
            (second, rect(12, 0, 12, 6)),
            (third, rect(12, 6, 12, 6)),
        ]
    );
}

#[gpui::test]
fn the_window_measures_the_grid_at_the_size_it_draws_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("measure"), cx);
    for case in ["with the sidebar", "without it"] {
        let drawn = bounds("grid", &mut cx).size;
        let measured = window
            .update(&mut cx, |this, window, cx| {
                this.grid_size_on_screen(window, cx)
            })
            .unwrap();
        assert_eq!(measured, drawn, "{case}");
        press("cmd-b", &mut cx);
    }
}

#[gpui::test]
fn closing_a_terminal_ends_its_shell_while_the_view_is_still_held(cx: &mut TestAppContext) {
    // The last painted frame holds the view until the next frame, and macOS paints no frame
    // while the screen is locked.
    let (window, mut cx) = open_without_sidebar(&testing::folder("ends"), cx);
    let id = focused(&window, &mut cx);
    let view = window
        .read_with(&cx, |this, _| this.terminal(id).unwrap().clone())
        .unwrap();
    let pid = view.read_with(&cx, |view, _| view.pty().pid());
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    wait_for("the shell ends", &mut cx, |_| !process::exists(pid as i32));
    drop(view);
}

#[gpui::test]
fn a_triple_click_selects_a_line_and_cmd_c_copies_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("copy"), cx);
    let id = focused(&window, &mut cx);
    print_first_line("copy", &window, id, &mut cx);
    click_at(FIRST_LINE, 3, &mut cx);
    // The click copied the line already, so the clipboard gets other text before `⌘C`.
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("other".into()));
    cx.simulate_keystrokes(&crate::test_keys("cmd-c"));
    assert_eq!(clipboard_text(&mut cx).as_deref(), Some("copy-42"));
}

#[gpui::test]
fn a_selection_with_the_mouse_is_copied_and_a_plain_click_keeps_the_clipboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("copy-on-select"), cx);
    let id = focused(&window, &mut cx);
    print_first_line("selected", &window, id, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
    click_at(FIRST_LINE, 3, &mut cx);
    assert_eq!(clipboard_text(&mut cx).as_deref(), Some("selected-42"));

    // A plain click clears the selection and has nothing to copy.
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("after".into()));
    click_at(FIRST_LINE, 1, &mut cx);
    assert_eq!(clipboard_text(&mut cx).as_deref(), Some("after"));
}

#[gpui::test]
fn a_triple_click_on_an_empty_line_keeps_the_clipboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("copy-empty-line"), cx);
    let id = focused(&window, &mut cx);
    // The cleared screen holds the line and the prompt, so the lines below them are empty.
    print_first_line("cleared", &window, id, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
    click_at(super::mouse::text_point(24., 6.), 3, &mut cx);
    assert_eq!(clipboard_text(&mut cx).as_deref(), Some("before"));
}

/// The middle of the first line of text, which starts after the toolbar and the title row, and
/// is 18 pixels high.
const FIRST_LINE: gpui::Point<Pixels> =
    gpui::point(px(24.), px(TOOLBAR_HEIGHT + TITLE_ROW_HEIGHT + 9.));

/// Clears the screen and prints `<word>-42` on its first line.
fn print_first_line(
    word: &str,
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once(&format!("clear; echo {word}-$((6*7))"), cx);
    let line = format!("{word}-42");
    wait_for("the shell prints the line", cx, |cx| {
        screen_text(window, id, cx).starts_with(&line)
    });
}

/// The clipboard's text without the spaces at the end of its lines.
fn clipboard_text(cx: &mut VisualTestContext) -> Option<String> {
    let text = cx.read_from_clipboard().and_then(|item| item.text())?;
    Some(text.trim_end().to_string())
}

#[gpui::test]
fn cmd_a_selects_the_scrollback_and_the_screen_and_cmd_c_copies_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("select-all"), cx);
    let id = focused(&window, &mut cx);
    // The typed command holds "300" too, so the test waits for a text that only the output has.
    testing::type_line_at_once("seq 1 300; echo done-$((6*7))", &mut cx);
    wait_for("the shell prints the last number", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("done-42")
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-a cmd-c"));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let lines: Vec<String> = copied
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim_end().to_string())
        .collect();
    // The first line is the typed command, which scrolled out of the screen long ago.
    assert!(lines[0].contains("seq 1 300"), "{lines:?}");
    assert_eq!(lines[1], "1");
    assert!(lines.iter().any(|line| line == "300"), "{lines:?}");
}

/// How many lines of scrollback the terminal holds.
pub(super) fn history_size(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> usize {
    read_term(window, id, cx, Term::history_size)
}

#[gpui::test]
fn cmd_k_drops_the_scrollback_and_the_lines_above_the_prompt(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("clear-scrollback"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once("seq 1 300; echo done-$((1+1))", &mut cx);
    wait_for("the shell prints the last line", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("done-2")
    });
    assert!(history_size(&window, id, &mut cx) > 0);

    cx.simulate_keystrokes(&crate::test_keys("cmd-k"));
    assert_eq!(history_size(&window, id, &mut cx), 0);
    assert!(!screen_text(&window, id, &mut cx).contains("done-2"));

    // The prompt is on the first line now, so a short output scrolls nothing back in.
    testing::type_line_at_once("echo after-$((2+2))", &mut cx);
    wait_for("the shell runs the next command", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("after-4")
    });
    assert_eq!(history_size(&window, id, &mut cx), 0);
}

#[gpui::test]
fn cmd_k_leaves_a_program_on_the_alternate_screen_alone(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("clear-alternate"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once(
        r"sh -c 'printf \\033[?1049h; stty -echo -icanon; echo cat-$((6*7)); exec cat -v'",
        &mut cx,
    );
    wait_for("cat runs on the alternate screen", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("cat-42")
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-k"));
    testing::type_line_at_once("after", &mut cx);
    wait_for("cat prints what it read", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("after")
    });
    assert!(!screen_text(&window, id, &mut cx).contains("^L"));
    assert!(screen_text(&window, id, &mut cx).contains("cat-42"));
}

/// How many lines the terminal shows above the screen, and the lines of the screen.
fn scrolled(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> (usize, usize) {
    read_term(window, id, cx, |term| {
        (term.grid().display_offset(), term.screen_lines())
    })
}

#[gpui::test]
fn shift_page_up_cmd_home_and_cmd_end_scroll_the_scrollback(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("scroll-keys"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once("seq 1 300; echo done-$((1+1))", &mut cx);
    wait_for("the shell prints the last line", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("done-2")
    });
    let (_, screen) = scrolled(&window, id, &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("shift-pageup"));
    assert_eq!(scrolled(&window, id, &mut cx), (screen, screen));
    cx.simulate_keystrokes(&crate::test_keys("shift-pagedown"));
    assert_eq!(scrolled(&window, id, &mut cx), (0, screen));

    cx.simulate_keystrokes(&crate::test_keys("cmd-home"));
    let history = history_size(&window, id, &mut cx);
    assert_eq!(scrolled(&window, id, &mut cx), (history, screen));
    cx.simulate_keystrokes(&crate::test_keys("cmd-end"));
    assert_eq!(scrolled(&window, id, &mut cx), (0, screen));
}

#[gpui::test]
fn page_up_without_shift_goes_to_the_program(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("page-up"), cx);
    let id = focused(&window, &mut cx);
    start_cat(&window, id, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("pageup shift-pageup enter"));
    wait_for("cat prints what it read", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("^[[5~")
    });
    assert_eq!(
        screen_text(&window, id, &mut cx).matches("^[[5~").count(),
        1
    );
}

#[gpui::test]
fn option_as_meta_sends_escape_and_the_letter_to_the_program(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("option-as-meta"), cx);
    change_config("option-as-meta = true\n", &mut cx);
    let id = focused(&window, &mut cx);
    start_cat(&window, id, &mut cx);
    cx.simulate_keystrokes("alt-b alt-shift-f enter");
    wait_for("cat prints what it read", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("^[b^[F")
    });
}

#[gpui::test]
fn cmd_v_pastes_the_clipboard_with_newlines_as_return(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("paste"), cx);
    let id = focused(&window, &mut cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        "echo pasted-$((1+1))\n".into(),
    ));
    cx.simulate_keystrokes(&crate::test_keys("cmd-v"));
    wait_for("the shell runs the pasted line", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("pasted-2")
    });
}

#[gpui::test]
fn cmd_d_splits_side_by_side_and_cmd_shift_d_one_above_the_other(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("splits"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-d"));
    let second = focused(&window, &mut cx);
    assert_ne!(first, second);
    assert_eq!(
        rects(&window, &mut cx),
        vec![(first, rect(0, 0, 24, 6)), (second, rect(0, 6, 24, 6))]
    );

    // The second terminal is 24 wide and 6 high, so cmd-t would split it side by side too.
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let third = focused(&window, &mut cx);
    assert_eq!(
        rects(&window, &mut cx),
        vec![
            (first, rect(0, 0, 24, 6)),
            (second, rect(0, 6, 12, 6)),
            (third, rect(12, 6, 12, 6)),
        ]
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-d"));
    let fourth = focused(&window, &mut cx);
    assert_eq!(
        rects(&window, &mut cx),
        vec![
            (first, rect(0, 0, 24, 6)),
            (second, rect(0, 6, 12, 6)),
            (third, rect(12, 6, 12, 3)),
            (fourth, rect(12, 9, 12, 3)),
        ]
    );
}

// alacritty's reflow kept the cursor on its row and moved the rows that new wraps added into the
// scrollback, so a split hid the first rows of a running command's output (audit finding 0603).
#[gpui::test]
fn a_split_keeps_the_first_rows_of_a_running_commands_output_on_the_screen(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("split-running"), cx);
    let first = focused(&window, &mut cx);
    let (columns, _) = columns_and_rows(&window, first, &mut cx);
    // A line one character shorter than the terminal fits on one row until the split halves it.
    testing::type_line_at_once(
        &format!(
            "clear; echo first-$((6*7)); printf '%0{}d\\n' 0; echo last-$((6*7)); read x",
            columns - 1
        ),
        &mut cx,
    );
    wait_for("the shell prints the last line", &mut cx, |cx| {
        screen_text(&window, first, cx).contains("last-42")
    });

    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    wait_for("the split narrows the first terminal", &mut cx, |cx| {
        columns_and_rows(&window, first, cx).0 < columns
    });
    let screen = screen_text(&window, first, &mut cx);
    assert!(screen.starts_with("first-42"), "{screen}");
}

#[gpui::test]
fn a_split_starts_in_the_focused_terminals_folder(cx: &mut TestAppContext) {
    let folder = testing::folder("split-folder");
    let inner = folder.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    testing::type_line_at_once("cd inner", &mut cx);
    let first = focused(&window, &mut cx);
    wait_for("the shell changes folder", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.terminal(first).unwrap().read(cx).pty().folder()
            })
            .unwrap()
            .as_ref()
            == Some(&inner)
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let second = focused(&window, &mut cx);
    assert_ne!(first, second);
    let folder = window
        .read_with(&cx, |this, cx| {
            this.terminal(second).unwrap().read(cx).pty().folder()
        })
        .unwrap();
    assert_eq!(folder, Some(inner));
}

#[gpui::test]
fn a_new_terminal_starts_in_the_focused_terminals_folder(cx: &mut TestAppContext) {
    let folder = testing::folder("folder");
    let inner = folder.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    testing::type_line_at_once("cd inner", &mut cx);
    let first = focused(&window, &mut cx);
    wait_for("the shell changes folder", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.terminal(first).unwrap().read(cx).pty().folder()
            })
            .unwrap()
            .as_ref()
            == Some(&inner)
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    let folder = window
        .read_with(&cx, |this, cx| {
            this.terminal(second).unwrap().read(cx).pty().folder()
        })
        .unwrap();
    assert_eq!(folder, Some(inner));
}

#[gpui::test]
fn a_shell_that_cant_start_says_why_in_the_problems_box_until_one_starts(cx: &mut TestAppContext) {
    let folder = testing::folder("no-shell");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    // The config check found the program when it read the file, and it is gone since.
    let program = folder.join("gone");
    change_config(&format!("shell = [\"{}\"]", program.display()), &mut cx);
    press("cmd-t", &mut cx);
    assert_eq!(rects(&window, &mut cx).len(), 1);
    let lines = problems(&window, &mut cx);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!(
            "{} can't start in {}: ",
            program.display(),
            folder.display()
        )),
        "{lines:?}"
    );
    assert!(lines[0].contains("No such file or directory"), "{lines:?}");

    testing::write_with_mode(&folder, "gone", "#!/bin/sh\nexec /bin/sh\n", 0o755);
    press("cmd-t", &mut cx);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn a_shell_that_cant_start_has_its_own_heading_under_the_problems_of_the_file(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("no-shell-heading");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    change_config(r#"shell = ["/nowhere/sh"]"#, &mut cx);
    press("cmd-t", &mut cx);
    assert_eq!(
        problem_headings(&window, &mut cx),
        vec!["A new terminal didn't open:"]
    );

    // A refused file keeps the shell of the last good settings.
    change_config("shell = [\"/nowhere/sh\"]\n[grid]\ncolumns = 2\n", &mut cx);
    press("cmd-t", &mut cx);
    assert_eq!(
        problem_headings(&window, &mut cx),
        vec![
            "The config file has a problem, so the last good settings stay:",
            "A new terminal didn't open:",
        ]
    );
    let lines = problems(&window, &mut cx);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], "grid.columns must be from 4 to 200, not 2");
    assert!(
        lines[1].starts_with("/nowhere/sh can't start in "),
        "{lines:?}"
    );
}

#[gpui::test]
fn a_changed_config_clears_the_problem_of_a_shell_that_cant_start(cx: &mut TestAppContext) {
    let folder = testing::folder("no-shell-config");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    change_config(r#"shell = ["/nowhere/sh"]"#, &mut cx);
    press("cmd-t", &mut cx);
    assert_eq!(problems(&window, &mut cx).len(), 1);
    change_config("", &mut cx);
    assert_eq!(problems(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn a_shell_that_cant_start_leaves_the_terminals_as_they_were(cx: &mut TestAppContext) {
    let folder = testing::folder("no-shell-records");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    press("cmd-t", &mut cx);
    change_config(r#"shell = ["/nowhere/sh"]"#, &mut cx);
    let records = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, _| {
                (this.arrangement().clone(), this.terminals_with_views())
            })
            .unwrap()
    };
    let before = records(&mut cx);
    assert_eq!(before.1, vec![TerminalId(1), TerminalId(2)]);

    press("cmd-t", &mut cx);
    assert_eq!(problems(&window, &mut cx).len(), 1);
    assert_eq!(records(&mut cx), before);
}

#[gpui::test]
fn a_font_size_command_keeps_the_problem_of_a_shell_that_cant_start(cx: &mut TestAppContext) {
    let folder = testing::folder("no-shell-font-size");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    change_config(r#"shell = ["/nowhere/sh"]"#, &mut cx);
    press("cmd-t", &mut cx);
    let lines = problems(&window, &mut cx);
    assert_eq!(lines.len(), 1);
    press("cmd-=", &mut cx);
    assert_eq!(problems(&window, &mut cx), lines);
}

#[gpui::test]
fn the_focus_keys_move_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("focus"), cx);
    let left = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), left);
    assert!(has_keyboard(&window, left, &mut cx));

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(focused(&window, &mut cx), right);
}

#[gpui::test]
fn the_swap_resize_and_distribute_keys_change_the_rectangles(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("arrangement-keys"), cx);
    let left = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let right = focused(&window, &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-shift-left"));
    assert_eq!(
        rects(&window, &mut cx),
        vec![(left, rect(12, 0, 12, 12)), (right, rect(0, 0, 12, 12))]
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-ctrl-right cmd-ctrl-right"));
    assert_eq!(
        rects(&window, &mut cx),
        vec![(left, rect(14, 0, 10, 12)), (right, rect(0, 0, 14, 12))]
    );

    cx.simulate_keystrokes(&crate::test_keys("cmd-e"));
    assert_eq!(
        rects(&window, &mut cx),
        vec![(left, rect(12, 0, 12, 12)), (right, rect(0, 0, 12, 12))]
    );
}

#[gpui::test]
fn ctrl_cmd_f_enters_and_leaves_full_screen(cx: &mut TestAppContext) {
    let (_, mut cx) = open(&testing::folder("full-screen"), cx);
    let full_screen = |cx: &mut VisualTestContext| cx.update(|window, _| window.is_fullscreen());
    cx.simulate_keystrokes(&crate::test_keys("ctrl-cmd-f"));
    assert!(full_screen(&mut cx));
    cx.simulate_keystrokes(&crate::test_keys("ctrl-cmd-f"));
    assert!(!full_screen(&mut cx));
}

#[gpui::test]
fn a_terminal_closes_when_its_shell_exits(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("exit"), cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    testing::type_line_at_once("exit", &mut cx);
    wait_for("the terminal closes", &mut cx, |cx| {
        rects(&window, cx) == vec![(first, rect(0, 0, 24, 12))]
    });
    assert_eq!(focused(&window, &mut cx), first);
}

#[gpui::test]
fn closing_a_terminal_with_a_running_command_asks_first(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("confirm"), cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    let second = focused(&window, &mut cx);
    testing::type_line_at_once("sleep 30", &mut cx);
    wait_for("sleep runs", &mut cx, |cx| {
        window
            .read_with(cx, RutaWindow::has_running_command)
            .unwrap()
    });

    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(rects(&window, &mut cx).len(), 2);

    cx.simulate_keystrokes(&crate::test_keys("cmd-w"));
    cx.simulate_prompt_answer("Close");
    cx.run_until_parked();
    assert_eq!(rects(&window, &mut cx).len(), 1);
    assert!(
        window
            .read_with(&cx, |this, _| this.terminal(second).is_none())
            .unwrap()
    );
}

#[gpui::test]
fn the_folder_follows_a_cd_each_folder_interval_and_the_status_each_status_interval(
    cx: &mut TestAppContext,
) {
    let second = testing::folder("polls-cd");
    let (window, mut cx) = open_without_sidebar(&testing::folder("polls"), cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once(&format!("cd '{}' && sleep 30", second.display()), &mut cx);
    // The clock stands still until the probe sees the command, so the polls' rounds keep the
    // times they got when the window opened.
    let shell = window
        .read_with(&cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).pty().probed_shell()
        })
        .unwrap();
    testing::wait_for("sleep runs in the new folder", || {
        let answer = &crate::process_probe::probe(std::slice::from_ref(&shell))[0];
        answer.is_running() && answer.folder.as_ref() == Some(&second)
    });
    let folder = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                this.sidebar_listing()
                    .read(cx)
                    .folder()
                    .map(Path::to_path_buf)
            })
            .unwrap()
    };
    let mark = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, _| this.status(id).unwrap().mark())
            .unwrap()
    };

    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(folder(&mut cx), Some(second));
    assert_ne!(mark(&mut cx), Mark::Running);

    cx.executor()
        .advance_clock(STATUS_INTERVAL.saturating_sub(FOLDER_INTERVAL));
    cx.run_until_parked();
    assert_eq!(mark(&mut cx), Mark::Running);
}

/// The folder that the sidebar follows.
pub(super) fn sidebar_folder(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| {
            this.sidebar_listing()
                .read(cx)
                .folder()
                .map(Path::to_path_buf)
        })
        .unwrap()
}

/// Opens a window whose `/bin/sh` prints the `A` mark and reports its folder in OSC 7 once, as
/// shell integration does at each prompt, and waits until a round of the status poll has found
/// it idle there, so that the folder poll rests. The status round was the last thing the clock
/// moved for. Returns the folder and the terminal.
fn open_with_resting_folder_poll(
    name: &str,
    cx: &mut TestAppContext,
) -> (
    WindowHandle<RutaWindow>,
    VisualTestContext,
    PathBuf,
    TerminalId,
) {
    let folder = testing::folder(name);
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once(
        r#"printf '\033]133;A\007\033]7;file://%s\007' "$PWD""#,
        &mut cx,
    );
    wait_for("the folder poll rests", &mut cx, |cx| {
        window
            .read_with(cx, RutaWindow::focused_folder_poll_rests)
            .unwrap()
    });
    (window, cx, folder, id)
}

/// Waits until the shell of terminal `id` runs `command` in `folder`, or idles there when
/// `command` is `None`, without moving the app's clock. The shell hands the terminal to the
/// command's group before its copy in that group becomes the command, and a status round in
/// between would name the shell, so the wait is for the command's name.
pub(super) fn wait_for_shell(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    folder: &Path,
    command: Option<&str>,
    cx: &mut VisualTestContext,
) {
    let shell = window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).pty().probed_shell()
        })
        .unwrap();
    testing::wait_for("the shell is in the new folder", || {
        let answer = &crate::process_probe::probe(std::slice::from_ref(&shell))[0];
        let foreground = answer
            .foreground
            .as_ref()
            .map(|foreground| foreground.name.as_str());
        foreground == command && answer.folder.as_deref() == Some(folder)
    });
    cx.run_until_parked();
}

#[gpui::test]
fn while_the_shell_waits_in_the_folder_it_reported_the_sidebar_follows_a_cd_only_at_the_status_round(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, folder, id) = open_with_resting_folder_poll("rest", cx);
    let second = testing::folder("rest-cd");
    // A cd that the shell doesn't report, as a shell that replaced itself with one without
    // shell integration would make.
    testing::type_line_at_once(&format!("cd '{}'", second.display()), &mut cx);
    wait_for_shell(&window, id, &second, None, &mut cx);

    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(sidebar_folder(&window, &mut cx), Some(folder));

    cx.executor()
        .advance_clock(STATUS_INTERVAL.saturating_sub(FOLDER_INTERVAL));
    cx.run_until_parked();
    assert_eq!(sidebar_folder(&window, &mut cx), Some(second));
}

#[gpui::test]
fn while_the_folder_poll_rests_the_sidebar_follows_a_reported_folder_at_once(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _, _) = open_with_resting_folder_poll("rest-report", cx);
    let second = testing::folder("rest-report-cd");
    testing::type_line_at_once(
        &format!(
            r#"cd '{}' && printf '\033]7;file://%s\007' "$PWD""#,
            second.display()
        ),
        &mut cx,
    );
    testing::wait_for("the sidebar follows the reported folder", || {
        cx.run_until_parked();
        sidebar_folder(&window, &mut cx).as_ref() == Some(&second)
    });
}

#[gpui::test]
fn a_command_that_starts_ends_the_rest_and_the_folder_follows_it_each_folder_interval(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _, id) = open_with_resting_folder_poll("rest-start", cx);
    let second = testing::folder("rest-start-cd");
    testing::type_line_at_once(
        &format!(
            r"printf '\033]133;C\007' && cd '{}' && sleep 30",
            second.display()
        ),
        &mut cx,
    );
    wait_for_shell(&window, id, &second, Some("sleep"), &mut cx);
    // The mark reaches the window through the shell host, which can take longer than the
    // probe takes to see the command.
    // The event that wakes the polls follows the mark, so the window runs once more after it.
    testing::wait_for("the window has the C mark", || {
        let marked = !window
            .read_with(&cx, RutaWindow::focused_folder_poll_rests)
            .unwrap();
        cx.run_until_parked();
        marked
    });

    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(sidebar_folder(&window, &mut cx), Some(second));
}

#[gpui::test]
fn a_shell_that_reports_its_folder_without_marks_keeps_the_quarter_second_rounds(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("unmarked");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    let id = focused(&window, &mut cx);
    // As nu's prompt does: OSC 7 and no OSC 133 mark.
    testing::type_line_at_once(r#"printf '\033]7;file://%s\007' "$PWD""#, &mut cx);
    testing::wait_for("the window has the report", || {
        cx.run_until_parked();
        window
            .read_with(&cx, |this, cx| {
                this.terminal(id).unwrap().read(cx).pty().reported_folder()
            })
            .unwrap()
            .is_some()
    });
    for _ in 0..4 {
        cx.executor().advance_clock(STATUS_INTERVAL);
        cx.run_until_parked();
    }
    assert!(
        !window
            .read_with(&cx, RutaWindow::focused_folder_poll_rests)
            .unwrap()
    );

    let second = testing::folder("unmarked-cd");
    testing::type_line_at_once(&format!("cd '{}'", second.display()), &mut cx);
    wait_for_shell(&window, id, &second, None, &mut cx);
    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    assert_eq!(sidebar_folder(&window, &mut cx), Some(second));
}

/// Waits until the rounds of the status poll of `window` rest. The clock moves.
pub(super) fn wait_for_resting_status_poll(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) {
    wait_for("the status poll rests", cx, |cx| {
        window
            .read_with(cx, |this, _| this.status_poll_rests())
            .unwrap()
    });
}

/// Opens a window whose one shell waits at a quiet prompt until the status poll rests, and
/// starts `cat` there without output, so no round sees it. The clock stands still after the
/// rest started. Returns the terminal.
fn open_with_unseen_cat(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let folder = testing::folder(name);
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    let id = focused(&window, &mut cx);
    write_to_shell(&window, id, testing::QUIET_PROMPT, &mut cx);
    wait_for_resting_status_poll(&window, &mut cx);
    write_to_shell(&window, id, b"cat\r", &mut cx);
    wait_for_shell(&window, id, &folder, Some("cat"), &mut cx);
    (window, cx, id)
}

#[gpui::test]
fn while_every_shell_waits_at_its_prompt_a_quiet_command_shows_within_a_status_interval_of_a_key(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, id) = open_with_unseen_cat("rest-status-key", cx);
    cx.executor().advance_clock(STATUS_INTERVAL * 3);
    cx.run_until_parked();
    assert_eq!(mark(&window, id, &mut cx), Mark::Idle);

    // The terminal driver keeps the key until a line ends, so cat prints nothing.
    cx.simulate_keystrokes("a");
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    assert_eq!(mark(&window, id, &mut cx), Mark::Running);
    assert_eq!(title(&window, id, &mut cx), "cat");
}

#[gpui::test]
fn after_a_long_rest_a_quiet_command_that_a_key_starts_late_shows_at_the_round_after_the_key(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("rest-status-late");
    let (window, mut cx) = open_without_sidebar(&folder, cx);
    let id = focused(&window, &mut cx);
    write_to_shell(&window, id, testing::QUIET_PROMPT, &mut cx);
    wait_for_resting_status_poll(&window, &mut cx);
    cx.executor().advance_clock(STATUS_INTERVAL * 3);
    cx.run_until_parked();

    // The terminal driver keeps the space until the line ends, so the shell prints nothing.
    cx.simulate_keystrokes("space");
    // The key's round comes at once and finds the shell idle, before the shell acts on the key.
    cx.executor().advance_clock(FOLDER_INTERVAL);
    cx.run_until_parked();
    // The shell starts cat only now, without a byte of output.
    write_to_shell(&window, id, b"cat\r", &mut cx);
    wait_for_shell(&window, id, &folder, Some("cat"), &mut cx);
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    assert_eq!(mark(&window, id, &mut cx), Mark::Running);
}

#[gpui::test]
fn output_ends_the_rest_of_the_status_poll_within_a_status_interval(cx: &mut TestAppContext) {
    let (window, mut cx, id) = open_with_unseen_cat("rest-status-output", cx);
    // Written to the shell past the keys, so only cat's output tells the window.
    write_to_shell(&window, id, b"ruta-output\r", &mut cx);
    // The reader thread writes the output to the terminal before it tells the window, so the
    // screen can show the line while the poll still rests.
    testing::wait_for("the output ends the rest", || {
        cx.run_until_parked();
        screen_text(&window, id, &mut cx).contains("ruta-output")
            && !window
                .read_with(&cx, |this, _| this.status_poll_rests())
                .unwrap()
    });
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    assert_eq!(mark(&window, id, &mut cx), Mark::Running);
}

/// A grid cell of the screenshot window is about 20 by 20 logical pixels.
mod screenshots {
    use alacritty_terminal::vte::ansi::Color;

    use super::*;
    use crate::colors::Theme;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    /// The pixel at a logical position.
    fn pixel(image: &RgbaImage, x: f32, y: f32) -> Rgb {
        let [red, green, blue, _] = image.get_pixel((x * SCALE) as u32, (y * SCALE) as u32).0;
        Rgb {
            r: red,
            g: green,
            b: blue,
        }
    }

    /// Where two terminals side by side lie in the screenshot window: the left one, the
    /// window between them, and the right one.
    const LEFT: Range<f32> = 8.0..236.0;
    const BETWEEN: Range<f32> = 236.0..244.0;
    const RIGHT: Range<f32> = 244.0..472.0;
    /// The title row of a terminal in the top row of the grid, and what lies under it.
    const TITLE_ROW: Range<f32> = 44.0..76.0;
    const UNDER_TITLE_ROW: Range<f32> = 76.0..232.0;

    /// Two terminals side by side, each with its prompt. The right one has the focus.
    fn two_terminals(name: &str) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
        let (mut cx, window) = screenshot_window(&testing::folder(name));
        dispatch(&mut cx, window, NewTerminal);
        wait_until("both shells print a prompt", &mut cx, window, |this, cx| {
            this.arrangement().grid().terminals().all(|(id, _)| {
                let term = this.terminal(id).unwrap().read(cx).pty().term().lock();
                term.renderable_content()
                    .display_iter
                    .any(|cell| cell.c == '$')
            })
        });
        (cx, window)
    }

    #[test]
    fn every_terminal_has_a_background_and_no_hairline() {
        let (mut cx, window) = two_terminals("shot-focus");
        let image = screenshot(&mut cx, window);
        dump(&image, "terminals");
        let theme = Theme::light();
        // Three grays in a row of pixels under the text. Each terminal's gray reaches both of
        // its edges, so no line is drawn around a terminal.
        assert!(area_is(
            &image,
            LEFT,
            row(140.),
            theme.unfocused_terminal_background
        ));
        assert!(area_is(&image, BETWEEN, row(140.), theme.window_background));
        assert!(area_is(&image, RIGHT, row(140.), theme.terminal_background));
    }

    #[test]
    fn a_terminal_without_the_focus_has_a_dim_title_and_text_in_the_text_color() {
        let (mut cx, window) = two_terminals("shot-dim-title");
        let theme = Theme::light();
        let image = screenshot(&mut cx, window);
        assert!(area_has(
            &image,
            RIGHT,
            UNDER_TITLE_ROW,
            is(theme.foreground)
        ));
        assert!(area_has(
            &image,
            LEFT,
            UNDER_TITLE_ROW,
            is(theme.foreground)
        ));
        assert!(area_has(&image, LEFT, TITLE_ROW, is(theme.dim)));
        assert!(!area_has(&image, LEFT, TITLE_ROW, is(theme.foreground)));

        dispatch(&mut cx, window, Focus(Direction::Left));
        let image = screenshot(&mut cx, window);
        assert!(area_has(&image, RIGHT, TITLE_ROW, is(theme.dim)));
        assert!(!area_has(&image, RIGHT, TITLE_ROW, is(theme.foreground)));
        assert!(area_has(
            &image,
            RIGHT,
            UNDER_TITLE_ROW,
            is(theme.foreground)
        ));
    }

    #[test]
    fn a_resize_draws_no_grid_lines() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-grid"));
        dispatch(&mut cx, window, NewTerminal);
        // A cell boundary is near x = 22.75, inside the left terminal's empty bottom rows.
        let background = Theme::light().unfocused_terminal_background;
        let before = screenshot(&mut cx, window);
        assert!(area_is(&before, 15.0..35.0, row(225.), background));

        dispatch(&mut cx, window, Resize(Direction::Left));
        let widths: Vec<u16> = window
            .read_with(&cx, |this, _| {
                let grid = this.arrangement().grid();
                grid.terminals().map(|(_, rect)| rect.width).collect()
            })
            .unwrap();
        assert_eq!(widths, vec![11, 13]);
        let after = screenshot(&mut cx, window);
        assert!(area_is(&after, 15.0..35.0, row(225.), background));
    }

    #[test]
    fn a_true_color_background_is_painted_in_its_character_cell() {
        let (mut cx, window) = screenshot_window(&testing::folder("shot-color"));
        let id = window
            .read_with(&cx, |this, _| this.arrangement().focused())
            .unwrap()
            .unwrap();
        let term = window
            .read_with(&cx, |this, cx| {
                let pty = this.terminal(id).unwrap().read(cx).pty();
                pty.write(b"clear; printf '\\033[48;2;255;0;0m      \\033[0m\\n'\r".to_vec());
                pty.term().clone()
            })
            .unwrap();
        testing::wait_for("printf paints the first line red", || {
            term.lock()
                .renderable_content()
                .display_iter
                .any(|cell| cell.point.line.0 == 0 && cell.bg == Color::Spec(RED))
        });
        repaint(&mut cx, window);
        let image = screenshot(&mut cx, window);
        // The text starts after the toolbar, the gaps and the title row, near (18, 73).
        assert_eq!(pixel(&image, 30., 82.), RED);
    }
}

#[gpui::test]
fn a_program_that_asks_for_the_primary_device_attributes_learns_that_ruta_draws_sixel(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("device-attributes"), cx);
    let id = focused(&window, &mut cx);
    // Attribute 4 of the reply to DA1 is sixel graphics.
    testing::type_line_at_once(
        r"sh -c 'stty -echo -icanon; printf '\''\033[c'\''; exec cat -v'",
        &mut cx,
    );
    wait_for("cat prints the reply", &mut cx, |cx| {
        screen_text(&window, id, cx).contains("^[[?6;4c")
    });
}

#[gpui::test]
fn a_program_that_asks_for_the_text_area_size_in_pixels_gets_a_reply(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("text-area-size"), cx);
    let id = focused(&window, &mut cx);
    // `cat -v` prints the reply that CSI 14 t puts in the input, as `^[[4;<height>;<width>t`.
    testing::type_line_at_once(
        r"sh -c 'stty -echo -icanon; printf '\''\033[14t'\''; exec cat -v'",
        &mut cx,
    );
    let (lines, columns) = read_term(&window, id, &mut cx, |term| {
        (term.screen_lines(), term.columns())
    });
    // The default font at 12 px has a character cell 18 px high and 7.4 px wide, which the PTY's
    // size keeps in whole pixels.
    let reply = format!("^[[4;{};{}t", lines * 18, columns * 7);
    wait_for("cat prints the reply", &mut cx, |cx| {
        screen_text(&window, id, cx).contains(&reply)
    });
}
