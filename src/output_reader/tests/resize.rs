//! Where the screen sits in a terminal's lines after a resize: a screen with empty rows under
//! the cursor keeps its top row, and a full screen keeps its last rows.

use std::fmt::Write as _;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;

use super::*;
use crate::images;
use crate::testing::{self, Random};

const DIGITS: &str = "0123456789012345678901234567890123456789012345678901234567890123456789\
                      012345678901234567890123456789";

/// The output of the ticket's steps: lines that `clear` moves into the scrollback, then a
/// short line, a line of 100 digits and another short line, with the cursor under them while
/// a command runs.
fn cleared_output() -> String {
    let older = numbered("older", 30);
    format!("{older}\x1b[H\x1b[2Jfirst-line\r\n{DIGITS}\r\nlast-line\r\n")
}

/// `count` lines named `name` and their number from 1, each with its line end.
fn numbered(name: &str, count: usize) -> String {
    (1..=count).fold(String::new(), |mut output, line| {
        let _ = write!(output, "{name}-{line}\r\n");
        output
    })
}

fn size(columns: u16, lines: u16) -> Size {
    Size {
        columns,
        lines,
        ..SIZE
    }
}

struct Shown {
    term: Term<VoidListener>,
    images: Images,
}

impl Shown {
    fn printing(size: Size, output: &str) -> Self {
        Shown::with_scrollback(SCROLLBACK, size, output)
    }

    fn with_scrollback(scrollback: usize, size: Size, output: &str) -> Self {
        let mut term = new_term(size, scrollback, VoidListener);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        parser.advance(&mut term, output.as_bytes());
        Shown {
            term,
            images: Images::new(size, images::no_files),
        }
    }

    fn resized(mut self, columns: u16, lines: u16) -> Self {
        resize(&mut self.term, &mut self.images, size(columns, lines));
        self
    }

    fn after(mut self, output: &str) -> Self {
        Processor::<StdSyncHandler>::new().advance(&mut self.term, output.as_bytes());
        self
    }

    fn scrolled_back(mut self, rows: i32) -> Self {
        self.term.scroll_display(Scroll::Delta(rows));
        self
    }

    /// The text of the first row that the view shows, scrolled back or not.
    fn first_row_in_view(&self) -> String {
        let grid = self.term.grid();
        let row = &grid[Line(-(grid.display_offset() as i32))];
        let text: String = (0..grid.columns()).map(|c| row[Column(c)].c).collect();
        text.trim_end().to_owned()
    }

    /// The text of each row of the screen, without the spaces at its end.
    fn rows(&self) -> Vec<String> {
        let grid = self.term.grid();
        (0..grid.screen_lines() as i32)
            .map(|line| {
                let row = &grid[Line(line)];
                let text: String = (0..grid.columns()).map(|c| row[Column(c)].c).collect();
                text.trim_end().to_owned()
            })
            .collect()
    }

    /// The cursor's row and column, and whether it waits at the right edge.
    fn cursor(&self) -> (i32, usize, bool) {
        let cursor = &self.term.grid().cursor;
        (
            cursor.point.line.0,
            cursor.point.column.0,
            cursor.input_needs_wrap,
        )
    }

    fn cursor_line(&self) -> i32 {
        self.term.grid().cursor.point.line.0
    }

    fn history_size(&self) -> usize {
        self.term.grid().history_size()
    }
}

// alacritty's reflow keeps the cursor on its row and moves the rows that new wraps add into the
// scrollback, even with empty rows under the cursor (audit finding 0603).
#[test]
fn a_narrower_terminal_keeps_its_first_rows_on_the_screen_while_a_command_runs() {
    let shown = Shown::printing(size(120, 24), &cleared_output()).resized(61, 24);
    assert_eq!(
        shown.rows()[..5],
        ["first-line", &DIGITS[..61], &DIGITS[61..], "last-line", ""]
    );
    assert_eq!(shown.cursor_line(), 4);
}

#[test]
fn a_narrower_terminal_takes_only_the_empty_rows_under_the_cursor() {
    let fill = numbered("fill", 17);
    let output = format!("\x1b[H\x1b[2Jfirst-line\r\n{DIGITS}\r\n{DIGITS}\r\n{DIGITS}\r\n{fill}");
    let before = Shown::printing(size(120, 24), &output);
    assert_eq!(before.cursor_line(), 21);

    // The three lines of digits wrap into three more rows, and two empty rows lie under the
    // cursor, so one row moves into the scrollback.
    let shown = before.resized(61, 24);
    assert_eq!(shown.rows()[0], &DIGITS[..61]);
    assert_eq!(shown.rows()[22], "fill-17");
    assert_eq!(shown.cursor_line(), 23);
}

#[test]
fn a_narrower_and_then_wider_terminal_shows_the_rows_it_showed_before() {
    let before = Shown::printing(size(120, 24), &cleared_output());
    let (rows, cursor_line, history_size) =
        (before.rows(), before.cursor_line(), before.history_size());

    // A larger font size and back gives fewer columns and lines, and then the first ones again.
    let shown = before.resized(61, 20).resized(120, 24);
    assert_eq!(shown.rows(), rows);
    assert_eq!(shown.cursor_line(), cursor_line);
    assert_eq!(shown.history_size(), history_size);
}

#[test]
fn a_taller_terminal_with_empty_rows_under_the_cursor_keeps_its_top_row() {
    let shown = Shown::printing(size(120, 24), &cleared_output()).resized(120, 30);
    assert_eq!(shown.rows()[0], "first-line");
    assert_eq!(shown.cursor_line(), 3);
}

#[test]
fn a_taller_full_screen_shows_more_of_the_scrollback_above_its_rows() {
    let output = numbered("line", 40);
    let before = Shown::printing(size(120, 24), &output);
    assert_eq!(before.rows()[0], "line-18");

    let shown = before.resized(120, 30);
    assert_eq!(shown.rows()[0], "line-12");
    assert_eq!(shown.cursor_line(), 29);
}

const ENTER_ALTERNATE: &str = "\x1b[?1049h";
const LEAVE_ALTERNATE: &str = "\x1b[?1049l";

// A program such as vim shows the alternate screen, and the shell's screen under it reflows too.
#[test]
fn a_resize_while_a_program_is_on_the_alternate_screen_keeps_the_shells_top_row() {
    let before = Shown::printing(size(120, 24), &cleared_output());
    let rows = before.rows();

    let narrow = before
        .after(ENTER_ALTERNATE)
        .resized(61, 24)
        .after(LEAVE_ALTERNATE);
    assert_eq!(
        narrow.rows()[..5],
        ["first-line", &DIGITS[..61], &DIGITS[61..], "last-line", ""]
    );
    assert_eq!(narrow.cursor_line(), 4);
    assert_eq!(narrow.resized(120, 24).rows(), rows);
}

#[test]
fn a_resize_on_the_alternate_screen_leaves_its_text_and_its_keyboard_flags() {
    let output = format!(
        "{}{ENTER_ALTERNATE}\x1b[=5;1u\x1b[2;1Hedited",
        cleared_output()
    );
    let before = Shown::printing(size(120, 24), &output);
    let mode = *before.term.mode();
    let shown = before.resized(61, 20);
    assert_eq!(shown.rows()[1], "edited");
    assert_eq!(*shown.term.mode(), mode);
}

#[test]
fn a_taller_or_narrower_terminal_that_is_scrolled_back_keeps_the_first_row_in_view() {
    for (columns, lines) in [(120, 30), (61, 24), (61, 30), (120, 10)] {
        let before = Shown::printing(size(120, 24), &cleared_output()).scrolled_back(3);
        let first = before.first_row_in_view();
        assert!(first.starts_with("older-"), "{first}");
        let shown = before.resized(columns, lines);
        assert_eq!(shown.first_row_in_view(), first, "{columns} by {lines}");
    }
}

// A completion list under the prompt leaves rows with text under the cursor.
#[test]
fn a_narrower_terminal_keeps_the_cursors_line_above_long_lines_under_it() {
    let list = format!("\r\n{DIGITS}").repeat(5);
    let older = numbered("older", 30);
    let output = format!("{older}\x1b[H\x1b[2J$ list{list}\x1b[1;7H");
    let before = Shown::printing(size(120, 24), &output);
    let rows = before.rows();

    let narrow = before.resized(61, 24);
    assert_eq!(narrow.rows()[..3], ["$ list", &DIGITS[..61], &DIGITS[61..]]);
    assert_eq!(
        narrow.term.grid().cursor.point,
        Point::new(Line(0), Column(6))
    );

    let wide = narrow.resized(120, 24);
    assert_eq!(wide.rows(), rows);
    assert_eq!(
        wide.term.grid().cursor.point,
        Point::new(Line(0), Column(6))
    );
}

#[test]
fn a_shorter_terminal_that_drops_text_under_the_cursor_keeps_the_screen_and_the_cursor() {
    let older = numbered("older", 30);
    let output = format!("{older}\x1b[H\x1b[2Jtop\x1b[11;1Hunder\x1b[4;1H");
    let shown = Shown::printing(size(120, 24), &output).resized(120, 10);
    assert_eq!(shown.rows()[..2], ["top", ""]);
    assert_eq!(shown.cursor_line(), 3);
}

#[test]
fn a_narrower_terminal_keeps_a_top_row_inside_a_line_of_wide_characters() {
    // 60 wide characters fill a row of 120 columns, and 30 a row of 61.
    let line: String = (0..200).map(wide).collect();
    let output = format!("{line}\r\n\x1b[20;1H\r\n\r\n\r\n\r\n\r\n\x1b[3;1H\x1b[J");
    let shown = Shown::printing(size(120, 24), &output);
    assert!(shown.rows()[0].starts_with(wide(60)));
    let shown = shown.resized(61, 24);
    assert!(shown.rows()[0].starts_with(wide(60)), "{:?}", shown.rows());
}

#[test]
fn a_cursor_that_waits_at_the_right_edge_stays_after_its_line_above_long_lines() {
    let older = numbered("older", 30);
    let list = format!("\r\n{DIGITS}").repeat(5);
    let full = "x".repeat(119);
    for columns in [61, 60] {
        let output = format!("{older}\x1b[H\x1b[2J{list}\x1b[1;1H{full}y");
        let shown = Shown::printing(size(120, 24), &output)
            .resized(columns, 24)
            .after("z");
        let text = shown.rows().concat();
        assert!(text.contains("xyz"), "{columns}: {:?}", shown.rows());
    }
}

// A prompt can leave blanks before the place where it reads, and the reflow drops blanks at the
// end of a line.
#[test]
fn a_cursor_past_the_end_of_its_text_wraps_with_the_blanks_before_it() {
    let older = numbered("older", 30);
    let output = format!("{older}\x1b[H\x1b[2JName:\r\nunder\x1b[1;81H");
    let narrow = Shown::printing(size(120, 24), &output).resized(61, 24);
    assert_eq!(narrow.rows()[..3], ["Name:", "", "under"]);
    assert_eq!(narrow.cursor(), (1, 19, false));
    let wide = narrow.resized(120, 24);
    assert_eq!(wide.rows()[..3], ["Name:", "under", ""]);
    assert_eq!(wide.cursor(), (0, 80, false));

    let edge = wide.resized(80, 24);
    assert_eq!(edge.rows()[..3], ["Name:", "under", ""]);
    assert_eq!(edge.cursor(), (0, 79, true));
}

// `tput sc` and `tput rc` in a loop draw a status again in its place.
#[test]
fn a_saved_cursor_stays_on_its_line() {
    let older = numbered("older", 30);
    let output = format!("{older}\x1b[H\x1b[2J\x1b7{DIGITS}\r\n{DIGITS}\r\n{DIGITS}\r\n");
    let shown = Shown::printing(size(120, 24), &output)
        .resized(61, 24)
        .resized(40, 24)
        .after("\x1b8");
    assert_eq!(shown.cursor(), (0, 0, false));
    assert_eq!(shown.rows()[0], &DIGITS[..40]);

    // A position under the last row in use keeps its distance to it.
    let output = format!("{older}\x1b[H\x1b[2J{DIGITS}\x1b[5;3H\x1b7\x1b[1;1H");
    let shown = Shown::printing(size(120, 24), &output)
        .resized(61, 24)
        .after("\x1b8");
    assert_eq!(shown.cursor(), (5, 2, false));
}

// The reflow drops the oldest rows past the size of the scrollback, so the start of such a line
// is gone.
#[test]
fn a_narrower_terminal_keeps_a_top_row_inside_a_line_longer_than_the_scrollback() {
    let line: String = (0..3_000).map(narrow).collect();
    let start = size(40, 10);
    let output = format!("{line}\x1b[6;1H\x1b[J\x1b[8;1Hprompt");
    let before = Shown::with_scrollback(80, start, &output);
    let top = before.rows()[0].chars().next().unwrap();

    let shown = before.resized(37, 10);
    assert!(shown.rows()[0].contains(top), "{:?}", shown.rows());
    let (row, column, _) = shown.cursor();
    assert_eq!(shown.rows()[row as usize], "prompt");
    assert_eq!(column, 6);
}

// A saved cursor wraps no blanks, because nothing shows where it is.
#[test]
fn a_saved_cursor_past_the_new_width_stops_at_the_right_edge_of_its_row() {
    let older = numbered("older", 30);
    let output = format!("{older}\x1b[H\x1b[2JName:\r\nunder\x1b[1;101H\x1b7\x1b[4;1H");
    let shown = Shown::printing(size(120, 24), &output)
        .resized(61, 24)
        .after("\x1b84");
    assert_eq!(shown.rows()[1], "under");
    assert_eq!(shown.rows()[0], format!("Name:{:55}4", ""));
}

// The line above the list starts in the scrollback, so it can take as many rows when wider.
#[test]
fn a_shorter_and_wider_terminal_keeps_the_rows_under_the_cursor() {
    let list: Vec<String> = (1..=18).map(|n| format!("item-{n}")).collect();
    let output = format!(
        "{}\x1b[24;1H\r\n\x1b[3;1H{}\x1b[3;1H",
        "x".repeat(180),
        list.join("\r\n"),
    );
    let before = Shown::printing(size(60, 24), &output);
    assert_eq!(before.rows()[19], "item-18");
    let after = before.resized(61, 20);
    for item in &list {
        assert!(
            after.rows().contains(item),
            "{item} is gone: {:?}",
            after.rows()
        );
    }
}

// A shorter and wider terminal cuts a wrapped line at its last row and leaves the wrap's mark.
#[test]
fn a_taller_and_narrower_terminal_keeps_two_lines_apart_that_come_from_the_scrollback() {
    let mut shown =
        Shown::printing(size(10, 4), "\x1b[3;1Habcdefghijklmnop\x1b[1;1H").resized(20, 3);
    assert_eq!(shown.rows()[2], "abcdefghij");
    shown = shown.after("\x1b[3;1H\r\nnext\r\n2\r\n3\r\n4");
    let after = shown.resized(8, 12);
    assert!(
        after.rows().contains(&"next".to_string()),
        "{:?}",
        after.rows()
    );
}

/// The wide character number `n`, each a character of its own.
fn wide(n: u32) -> char {
    char::from_u32(0x4E00 + n).unwrap()
}

/// The narrow character number `n`, each a character of its own, from the private use area.
fn narrow(n: u32) -> char {
    char::from_u32(0xE000 + n).unwrap()
}

/// The row that holds `character`, counted from the screen's first row.
fn row_of(term: &Term<VoidListener>, character: char) -> Option<i32> {
    let grid = term.grid();
    (grid.topmost_line().0..grid.screen_lines() as i32).find(|&line| {
        (0..grid.columns()).any(|column| grid[Line(line)][Column(column)].c == character)
    })
}

/// The character at `point`, when it holds text.
fn character_at(term: &Term<VoidListener>, point: Point) -> Option<char> {
    Some(term.grid()[point].c).filter(|&c| c != ' ')
}

/// How many character cells lie from `character` to the cursor of `term`.
fn gap_after(term: &Term<VoidListener>, character: char) -> i32 {
    let grid = term.grid();
    let row = row_of(term, character).unwrap();
    let column = (0..grid.columns())
        .find(|&column| grid[Line(row)][Column(column)].c == character)
        .unwrap();
    let cursor = &grid.cursor;
    (cursor.point.line.0 - row) * grid.columns() as i32 + cursor.point.column.0 as i32
        - column as i32
        + i32::from(cursor.input_needs_wrap)
}

/// The last character of the cursor's row and the gap to the cursor, when the cursor is past it.
fn gap_before_cursor(term: &Term<VoidListener>) -> Option<(char, i32)> {
    let cursor = term.grid().cursor.point;
    // The spacer before a wide character that wraps is no blank.
    if term.grid()[cursor]
        .flags
        .contains(Flags::LEADING_WIDE_CHAR_SPACER)
    {
        return None;
    }
    let last = (0..term.columns())
        .rev()
        .find_map(|column| character_at(term, Point::new(cursor.line, Column(column))))?;
    let gap = gap_after(term, last);
    (gap > 0).then_some((last, gap))
}

// Every character is its own, so the test finds the top row, the view's first row and the
// cursor's character cell again after the resize, also with text under the cursor and with wide characters.
#[test]
fn generated_resizes_keep_the_top_row_and_the_cursor_on_their_characters() {
    let mut random = Random(0x3C6E_F372_FE94_F82B);
    for case in 0..testing::cases(500, 5_000) {
        let start = size(4 + random.below(120) as u16, 4 + random.below(40) as u16);
        let mut next = 0;
        let mut output = String::new();
        for _ in 0..random.below(40) {
            for _ in 0..random.below(200) {
                next += 1;
                output.push(if random.one_in(3) {
                    wide(next)
                } else {
                    narrow(next % 6_400)
                });
            }
            output.push_str("\r\n");
            if next > 5_000 {
                break;
            }
        }
        // Clears the rows from one of the screen on, and puts the cursor on a row above.
        let used = 1 + random.below(usize::from(start.lines) - 1);
        let row = 1 + random.below(used);
        let column = 1 + random.below(usize::from(start.columns));
        let saved = 1 + random.below(used);
        let _ = write!(
            output,
            "\x1b[{};1H\x1b[J\x1b[{saved};{column}H\x1b7\x1b[{row};{column}H",
            used + 1
        );
        // A small scrollback drops the oldest rows.
        let scrollback = if random.one_in(3) { 20 } else { SCROLLBACK };
        let mut shown = Shown::with_scrollback(scrollback, start, &output);
        for _ in 0..=random.below(3) {
            let before = shown.scrolled_back(random.below(5) as i32 - 2);
            let grid = before.term.grid();
            let cursor = grid.cursor.point;
            let used = (0..grid.screen_lines() as i32)
                .rfind(|&line| line <= cursor.line.0 || !grid[Line(line)].is_clear())
                .map_or(0, |last| last as usize + 1);
            let view = Line(-(grid.display_offset() as i32));
            let top = character_at(&before.term, Point::new(Line(0), Column(0)));
            let first_in_view = character_at(&before.term, Point::new(view, Column(0)));
            // A cursor that waits at the right edge is after the character, not on it.
            let under =
                character_at(&before.term, cursor).filter(|_| !grid.cursor.input_needs_wrap);
            let saved = &grid.saved_cursor;
            let under_saved =
                character_at(&before.term, saved.point).filter(|_| !saved.input_needs_wrap);
            let gap = gap_before_cursor(&before.term);
            let from = (grid.columns(), grid.screen_lines());

            let to = generated_size(&mut random);
            let (enter, leave) = if random.one_in(3) {
                (ENTER_ALTERNATE, LEAVE_ALTERNATE)
            } else {
                ("", "")
            };
            shown = before
                .after(enter)
                .resized(to.columns, to.lines)
                .after(leave);
            // A full screen, before the resize or once its lines have changed, follows alacritty.
            if used >= from.1.min(usize::from(to.lines)) {
                continue;
            }
            let grid = shown.term.grid();
            let name = format!(
                "case {case}: {from:?} to {}x{}, cursor {cursor:?}, view {view:?}, {used} rows in use, {:?}",
                to.columns,
                to.lines,
                shown.rows()
            );
            let row_after = |c: Option<char>| c.and_then(|c| row_of(&shown.term, c));
            if let Some(row) = row_after(top) {
                let bottom = grid.bottommost_line();
                let is_full = !grid[bottom].is_clear() || grid.cursor.point.line == bottom;
                assert!(
                    row == 0 || row < 0 && is_full,
                    "{name}: the top row is on row {row}"
                );
            }
            if let Some(row) = row_after(first_in_view).filter(|_| view < 0) {
                assert_eq!(
                    grid.display_offset() as i32,
                    (-row).max(0),
                    "{name}: the view's first row is on row {row}"
                );
            }
            // A program that enters the alternate screen saves the cursor.
            if enter.is_empty() && row_after(under_saved).is_some_and(|row| row >= 0) {
                assert_eq!(
                    character_at(&shown.term, grid.saved_cursor.point),
                    under_saved,
                    "{name}: the saved cursor"
                );
            }
            if let Some((last, gap)) = gap
                && row_after(Some(last)).is_some()
                && grid.cursor.point.line > 0
            {
                assert_eq!(gap_after(&shown.term, last), gap, "{name}: the blanks");
            }
            if row_after(under).is_some_and(|row| row >= 0) {
                assert_eq!(
                    character_at(&shown.term, grid.cursor.point),
                    under,
                    "{name}"
                );
            }
        }
    }
}

/// Output of lines of any length, some with wide characters and some without a line end, with
/// `clear` among them.
fn generated_output(random: &mut Random) -> String {
    (0..random.below(60))
        .map(|_| match random.below(10) {
            0 => "\x1b[H\x1b[2J".to_owned(),
            1 => "\r\n".to_owned(),
            _ => {
                let line: String = (0..random.below(200))
                    .map(|i| {
                        if random.one_in(15) {
                            '日'
                        } else {
                            char::from(b'a' + (i % 26) as u8)
                        }
                    })
                    .collect();
                let end = if random.one_in(5) { "" } else { "\r\n" };
                format!("{line}{end}")
            }
        })
        .collect()
}

fn generated_size(random: &mut Random) -> Size {
    size(4 + random.below(120) as u16, 2 + random.below(40) as u16)
}

/// The text of every row from the first of the scrollback down to the last row with text.
fn rows_from_the_top(term: &Term<VoidListener>) -> Vec<String> {
    let grid = term.grid();
    let mut rows: Vec<String> = (grid.topmost_line().0..grid.screen_lines() as i32)
        .map(|line| {
            let row = &grid[Line(line)];
            let text: String = (0..grid.columns()).map(|c| row[Column(c)].c).collect();
            text.trim_end().to_owned()
        })
        .collect();
    let kept = rows
        .iter()
        .rposition(|row| !row.is_empty())
        .map_or(0, |last| last + 1);
    rows.truncate(kept);
    rows
}

// The screen moves only between the scrollback and the empty rows under the cursor, so a
// resize keeps every row of text, as alacritty's reflow does. Where the cursor lands can differ
// from alacritty's, because alacritty's wider grid can move the cursor of a line without an end
// to a row of its own when rows lie under the cursor, and not when the cursor is on the last row
// (`docs/facts.md`, alacritty_terminal).
#[test]
fn generated_resizes_keep_every_row_of_text_and_the_cursor_on_the_screen() {
    let mut random = Random(0xBB67_AE85_84CA_A73B);
    for case in 0..testing::cases(200, 3_000) {
        let start = generated_size(&mut random);
        let output = generated_output(&mut random);
        let mut shown = Shown::printing(start, &output);
        let mut alacritty = new_term(start, SCROLLBACK, VoidListener);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        parser.advance(&mut alacritty, output.as_bytes());
        for _ in 0..=random.below(3) {
            let size = generated_size(&mut random);
            // A program such as vim may show the alternate screen during the resize.
            let (enter, leave) = if random.one_in(3) {
                (ENTER_ALTERNATE, LEAVE_ALTERNATE)
            } else {
                ("", "")
            };
            shown = shown
                .scrolled_back(random.below(5) as i32)
                .after(enter)
                .resized(size.columns, size.lines)
                .after(leave);
            parser.advance(&mut alacritty, enter.as_bytes());
            alacritty.resize(size);
            parser.advance(&mut alacritty, leave.as_bytes());
            let cursor = shown.term.grid().cursor.point.line.0;
            assert!(
                (0..i32::from(size.lines)).contains(&cursor),
                "case {case}: the cursor is on row {cursor} of {}",
                size.lines
            );
            assert_eq!(
                rows_from_the_top(&shown.term),
                rows_from_the_top(&alacritty),
                "case {case}: {output:?}"
            );
        }
    }
}
