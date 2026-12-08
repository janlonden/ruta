//! Tests of the escape sequences that rebuild a terminal: each test parses output into the
//! shell host's terminal, parses its state into a new one, and compares the two.

use std::fmt::Write;

use alacritty_terminal::grid::{Dimensions, Grid};
use alacritty_terminal::index::Column;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::color::COUNT;

use super::super::parsed::{Delivery, ParsedTerminal};
use crate::terminal_size::Size;

/// The two sizes that each round trip runs at.
const SIZES: [Size; 2] = [
    Size {
        columns: 80,
        lines: 24,
        cell_width: 8,
        cell_height: 16,
    },
    Size {
        columns: 132,
        lines: 43,
        cell_width: 8,
        cell_height: 16,
    },
];

/// Lines enough to fill a scrollback beyond the screen at both sizes, each with its own
/// colors and styles, and one long line that wraps.
fn scrollback() -> String {
    let styles = [
        "1",
        "2",
        "3",
        "4",
        "4:2",
        "4:3",
        "4:4",
        "4:5",
        "7",
        "8",
        "9",
        "31",
        "42",
        "93",
        "104",
        "38;5;208",
        "48;5;17",
        "38;2;1;2;3",
        "48;2;250;128;0",
        "4;58;2;9;8;7",
        "4;58;5;99",
    ];
    let mut text = (0..120).fold(String::new(), |mut text, n| {
        let style = styles[n % styles.len()];
        // Writing into a `String` can't fail.
        let _ = write!(text, "plain {n} \x1b[{style}mstyled {n}\x1b[0m end\r\n");
        text
    });
    text.push_str(&"long line that wraps ".repeat(20));
    text.push_str("\r\nwide 漢字 and e\u{301} combined\r\n");
    text.push_str("\x1b]8;id=docs;https://example.com/a;b\x1b\\a link\x1b]8;;\x1b\\ after\r\n");
    text.push_str("\x1b[44m\x1b[K\x1b[0m\r\n");
    text
}

/// Parses `bytes` into a terminal of `size`, parses its state into a new terminal of the same
/// size, and checks that the two are the same.
fn assert_round_trip(bytes: &str) {
    for size in SIZES {
        let mut original = ParsedTerminal::new(size, crate::config::SCROLLBACK_LINES);
        original.advance(bytes.as_bytes(), Delivery::Sent);
        let replay = original.take_replay();
        // A state leaves the terminal as it was.
        let again = original.take_replay();
        assert_eq!(
            String::from_utf8_lossy(&again.state),
            String::from_utf8_lossy(&replay.state),
            "a second state at {size:?}"
        );
        let mut rebuilt = ParsedTerminal::new(size, crate::config::SCROLLBACK_LINES);
        rebuilt.advance(&replay.state, Delivery::Sent);
        assert_same(&mut original, &mut rebuilt, size);
    }
}

fn assert_same(original: &mut ParsedTerminal, rebuilt: &mut ParsedTerminal, size: Size) {
    assert_eq!(original.title(), rebuilt.title(), "the title at {size:?}");
    let (original, rebuilt) = (original.term_mut(), rebuilt.term_mut());
    assert_eq!(original.mode(), rebuilt.mode(), "the modes at {size:?}");
    assert_eq!(
        original.cursor_style(),
        rebuilt.cursor_style(),
        "the cursor style at {size:?}"
    );
    let colors = |term: &alacritty_terminal::Term<_>| {
        (0..COUNT)
            .map(|index| term.colors()[index])
            .collect::<Vec<_>>()
    };
    assert_eq!(colors(original), colors(rebuilt), "the colors at {size:?}");
    assert_same_grid(original.grid(), rebuilt.grid(), size);
    if original.mode().contains(TermMode::ALT_SCREEN) {
        original.swap_alt();
        rebuilt.swap_alt();
        assert_eq!(
            original.mode(),
            rebuilt.mode(),
            "the modes of the normal screen at {size:?}"
        );
        assert_same_grid(original.grid(), rebuilt.grid(), size);
    }
}

fn assert_same_grid(original: &Grid<Cell>, rebuilt: &Grid<Cell>, size: Size) {
    assert_eq!(
        original.history_size(),
        rebuilt.history_size(),
        "the scrollback at {size:?}"
    );
    for line in original.topmost_line().0..=original.bottommost_line().0 {
        let line = alacritty_terminal::index::Line(line);
        for column in 0..original.columns() {
            assert_eq!(
                original[line][Column(column)],
                rebuilt[line][Column(column)],
                "line {} column {column} at {size:?}",
                line.0
            );
        }
    }
    assert_eq!(original.cursor, rebuilt.cursor, "the cursor at {size:?}");
    assert_eq!(
        original.saved_cursor, rebuilt.saved_cursor,
        "the saved cursor at {size:?}"
    );
}

#[test]
fn a_screen_with_scrollback_colors_and_modes_comes_back_whole() {
    let mut bytes = scrollback();
    // A title, a palette color, the foreground and background, bracketed paste, the mouse
    // modes, focus reports, the Kitty keyboard flags, a cursor shape, a saved cursor, a cursor
    // position and the style that the next output gets.
    bytes.push_str("\x1b]2;a title\x07\x1b]4;3;rgb:12/34/56\x07\x1b]10;rgb:ff/ee/dd\x07");
    bytes.push_str("\x1b]11;rgb:01/02/03\x07\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[?1004h");
    bytes.push_str("\x1b[>5u\x1b[5 q\x1b[3;7H\x1b[1;35m\x1b7\x1b[5;10H\x1b[3;32;48;5;200m");
    bytes.push_str("\x1b[?1h\x1b=\x1b[?25l");
    assert_round_trip(&bytes);
}

#[test]
fn an_alternate_screen_comes_back_with_the_screen_and_scrollback_under_it() {
    let mut bytes = scrollback();
    // The normal screen's Kitty keyboard flags, which alacritty keeps apart from the
    // alternate screen's.
    bytes.push_str("\x1b[2;4H\x1b[1;31m\x1b[>3u");
    bytes.push_str("\x1b[?1049h\x1b[H\x1b[2J\x1b[44mtop of the program\x1b[0m");
    bytes.push_str("\x1b[10;20H\x1b[7mmiddle\x1b[0m\x1b[>1u\x1b[?1003h\x1b[?1006h\x1b[6;2H");
    assert_round_trip(&bytes);
}

#[test]
fn a_steady_block_that_a_program_set_comes_back_and_so_does_a_cursor_that_none_set() {
    // A steady block is also the cursor of a config file that sets none, and it still wins
    // over a later change of the file.
    assert_round_trip("plain\x1b[2 q");
    assert_round_trip("plain\x1b[2 q\x1b[0 q");
}

#[test]
fn a_cursor_after_the_last_column_still_waits_to_wrap() {
    let bytes = format!("{}\x1b[1;{}H\x1b[33mX", scrollback(), 200);
    assert_round_trip(&bytes);
}

#[test]
fn a_wide_character_in_the_last_column_wraps_as_it_did() {
    let mut bytes = scrollback();
    bytes.push_str(&"a".repeat(79));
    bytes.push_str("漢 after\r\n");
    bytes.push_str(&"b".repeat(131));
    bytes.push_str("字 after");
    assert_round_trip(&bytes);
}

/// The rows of `grid` from the top of its scrollback to its last row that isn't empty.
fn filled_rows(grid: &Grid<Cell>) -> Vec<Vec<Cell>> {
    let rows: Vec<Vec<Cell>> = (grid.topmost_line().0..=grid.bottommost_line().0)
        .map(|line| {
            let row = &grid[alacritty_terminal::index::Line(line)];
            (0..grid.columns())
                .map(|column| row[Column(column)].clone())
                .collect()
        })
        .collect();
    let filled = rows
        .iter()
        .rposition(|row| row.iter().any(|cell| *cell != Cell::default()))
        .map_or(0, |last| last + 1);
    rows[..filled].to_vec()
}

/// What a new terminal of `size` shows after it parses `text`.
fn parsed(text: &[u8], size: Size) -> ParsedTerminal {
    let mut terminal = ParsedTerminal::new(size, crate::config::SCROLLBACK_LINES);
    terminal.advance(text, Delivery::Sent);
    terminal
}

#[test]
fn the_saved_text_has_the_scrollback_and_the_screen_with_their_colors_and_no_modes() {
    let mut bytes = scrollback();
    bytes.push_str("\x1b]2;a title\x07\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[>5u\x1b[5 q");
    bytes.push_str("\x1b]8;;https://example.com\x1b\\\x1b[1;31mstyle and link left on");
    for size in SIZES {
        let mut original = parsed(bytes.as_bytes(), size);
        let mut shown = parsed(&original.text(), size);
        assert_eq!(
            filled_rows(shown.term_mut().grid()),
            filled_rows(original.term_mut().grid()),
            "at {size:?}"
        );
        assert_eq!(*shown.term_mut().mode(), TermMode::default(), "at {size:?}");
        assert_eq!(shown.title(), None, "at {size:?}");
        // What a new shell writes after the text has no style and no link.
        shown.advance(b"x", Delivery::Sent);
        let grid = shown.term_mut().grid();
        let cursor = grid.cursor.point;
        let written = &grid[cursor.line][cursor.column - 1];
        assert_eq!(
            (written.c, written.fg, written.bg, written.flags),
            (
                'x',
                Cell::default().fg,
                Cell::default().bg,
                Cell::default().flags
            ),
            "at {size:?}"
        );
        assert_eq!(written.hyperlink(), None, "at {size:?}");
    }
}

#[test]
fn the_saved_text_of_a_program_on_the_alternate_screen_ends_with_that_screen() {
    let mut bytes = scrollback();
    bytes.push_str("$ program\r\n\x1b[?1049h\x1b[H\x1b[2J\x1b[44mtop of the program\x1b[0m");
    bytes.push_str("\x1b[10;20H\x1b[7mmiddle\x1b[0m\x1b[6;2H");
    for size in SIZES {
        let mut original = parsed(bytes.as_bytes(), size);
        let text = original.text();
        // The text leaves the terminal as it was.
        assert_eq!(
            original.take_replay(),
            parsed(bytes.as_bytes(), size).take_replay(),
            "at {size:?}"
        );
        let mut shown = parsed(&text, size);
        let program = filled_rows(original.term_mut().grid());
        original.term_mut().swap_alt();
        let under = filled_rows(original.term_mut().grid());
        assert_eq!(
            filled_rows(shown.term_mut().grid()),
            [under, program].concat(),
            "at {size:?}"
        );
        assert!(
            !shown.term_mut().mode().contains(TermMode::ALT_SCREEN),
            "at {size:?}"
        );
    }
}

#[test]
fn the_saved_text_of_an_empty_terminal_is_empty() {
    assert_eq!(parsed(b"", SIZES[0]).text(), b"");
    assert_eq!(parsed(b"\r\n\r\n\x1b[31m", SIZES[0]).text(), b"");
}
