//! Tests of the terminal file: when the shell host writes it, on a clock that the test moves,
//! its format, its name, the dim line of the restored text and which files a launch leaves
//! over.

use std::fmt::Write;
use std::time::{Duration, Instant, SystemTime};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use super::super::parsed::{Delivery, ParsedTerminal};
use super::*;
use crate::terminal_size::Size;

fn seconds(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

#[test]
fn a_terminal_whose_file_has_all_its_output_is_not_due_on_the_clock() {
    let now = Instant::now();
    assert!(!is_due(None, Occasion::At(now), QUIET));
    assert!(!is_due(None, Occasion::At(now + seconds(60.0)), QUIET));
}

#[test]
fn a_terminal_is_not_due_while_its_output_keeps_arriving() {
    let start = Instant::now();
    // Output every 2 seconds for a minute, checked a moment before each next output.
    for step in 0..30 {
        let last_output = start + seconds(2.0) * step;
        let check = last_output + seconds(1.9);
        assert!(
            !is_due(Some(last_output), Occasion::At(check), QUIET),
            "step {step}"
        );
    }
}

#[test]
fn a_terminal_is_due_5_seconds_after_its_output_stops() {
    let last_output = Instant::now();
    assert!(!is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(4.99)),
        QUIET
    ));
    assert!(is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(5.0)),
        QUIET
    ));
    assert!(is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(60.0)),
        QUIET
    ));
}

#[test]
fn the_signal_of_a_logout_makes_every_terminal_due_at_once() {
    let start = Instant::now();
    let now = start + seconds(10.0);
    let terminals = [
        Some(now),
        Some(start + seconds(9.0)),
        None,
        Some(start + seconds(5.1)),
    ];
    let due: Vec<bool> = terminals
        .iter()
        .map(|&last_output| is_due(last_output, Occasion::SessionEnds, QUIET))
        .collect();
    assert_eq!(due, [true, true, true, true]);
}

#[test]
fn the_next_write_is_5_seconds_after_the_oldest_unwritten_output() {
    let start = Instant::now();
    let terminals = [None, Some(start + seconds(3.0)), Some(start + seconds(1.0))];
    assert_eq!(next_due(terminals, QUIET), Some(start + seconds(6.0)));
    assert_eq!(next_due([None, None], QUIET), None);
}

#[test]
fn a_file_reads_back_with_its_text_and_the_time_it_was_saved() {
    let file = TerminalFile {
        saved: SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_125_721),
        text: b"\x1b[0;31mred\x1b[0m\r\n{\"not\":\"a header\"}\n\xff end".to_vec(),
        claude_session: None,
    };
    assert_eq!(TerminalFile::decode(&file.encode()), Some(file));
}

#[test]
fn a_file_reads_back_with_the_claude_code_session_of_its_terminal() {
    let file = TerminalFile {
        claude_session: SessionId::new("83dbcdc2-77e6-4905-acf2-3eb2563223cd"),
        ..saved_at(DECEMBER_4, b"text")
    };
    assert_eq!(TerminalFile::decode(&file.encode()), Some(file));
}

#[test]
fn a_file_without_a_claude_code_session_or_with_one_a_shell_would_misread_resumes_none() {
    for header in [
        r#"{"saved":1796398950}"#,
        r#"{"saved":1796398950,"claude_session":null}"#,
        r#"{"saved":1796398950,"claude_session":"a; rm -rf ~"}"#,
    ] {
        let bytes = format!("{header}\ntext");
        let file = TerminalFile::decode(bytes.as_bytes()).unwrap();
        assert_eq!(file.claude_session, None, "{header}");
        assert_eq!(file.text, b"text");
    }
}

#[test]
fn a_file_without_a_header_reads_as_nothing() {
    for bytes in [
        &b""[..],
        b"text with no header",
        b"{\"saved\":1}",
        b"not json\ntext",
    ] {
        assert_eq!(
            TerminalFile::decode(bytes),
            None,
            "{}",
            String::from_utf8_lossy(bytes)
        );
    }
}

#[test]
fn a_saved_time_past_the_clocks_range_reads_as_nothing_or_restores_without_a_panic() {
    // The largest `u64`, the largest `i64`, and a time past the range of Windows' clock.
    for saved in [
        "18446744073709551615",
        "9223372036854775807",
        "10000000000000",
    ] {
        let bytes = format!("{{\"saved\":{saved}}}\ntext");
        if let Some(file) = TerminalFile::decode(bytes.as_bytes()) {
            assert!(file.restored_text(3600).starts_with(b"text\r\n"), "{saved}");
        }
    }
}

#[test]
fn a_files_name_tells_the_shell_hosts_and_their_shells_apart() {
    assert_eq!(file_name(HostId(0xabc), ShellId(7)), "0000000000000abc-7");
    assert_ne!(
        file_name(HostId(1), ShellId(2)),
        file_name(HostId(2), ShellId(2))
    );
}

/// The file of a terminal that the shell host saved at `seconds` since the Unix epoch.
fn saved_at(seconds: u64, text: &[u8]) -> TerminalFile {
    TerminalFile {
        saved: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
        text: text.to_vec(),
        claude_session: None,
    }
}

/// 2026-12-04 15:42:30 UTC.
const DECEMBER_4: u64 = 1_796_398_950;

#[test]
fn a_restored_terminal_shows_the_saved_text_then_a_dim_line_with_the_local_time_of_the_save() {
    let file = saved_at(DECEMBER_4, b"\x1b[0;31m$ ls\x1b[0m\r\nsrc");
    assert_eq!(
        String::from_utf8(file.restored_text(2 * 3600)).unwrap(),
        "\x1b[0;31m$ ls\x1b[0m\r\nsrc\r\n\x1b[90mRestored from 4 Dec 17:42\x1b[0m\r\n"
    );
}

#[test]
fn the_date_of_the_dim_line_follows_the_offset_across_midnight_a_leap_day_and_a_new_year() {
    // 2024-02-29 23:05 UTC and 1999-12-31 23:59 UTC.
    let leap_day = saved_at(1_709_247_900, b"");
    let new_years_eve = saved_at(946_684_740, b"");
    let line =
        |file: &TerminalFile, offset: i64| String::from_utf8(file.restored_text(offset)).unwrap();
    assert_eq!(
        line(&leap_day, 3600),
        "\x1b[90mRestored from 1 Mar 00:05\x1b[0m\r\n"
    );
    assert_eq!(
        line(&leap_day, -5 * 3600),
        "\x1b[90mRestored from 29 Feb 18:05\x1b[0m\r\n"
    );
    assert_eq!(
        line(&new_years_eve, 60),
        "\x1b[90mRestored from 1 Jan 00:00\x1b[0m\r\n"
    );
    assert_eq!(
        line(&new_years_eve, 0),
        "\x1b[90mRestored from 31 Dec 23:59\x1b[0m\r\n"
    );
}

#[test]
fn a_saved_text_too_long_for_one_frame_keeps_its_end_from_the_start_of_a_line() {
    let line = "0123456789".repeat(10);
    let lines = vec![line.as_str(); 60_000].join("\r\n");
    assert!(lines.len() > RESTORED_TEXT);
    let file = saved_at(DECEMBER_4, lines.as_bytes());
    let restored = file.restored_text(0);
    assert!(restored.len() <= RESTORED_TEXT + 100);
    assert!(restored.starts_with(line.as_bytes()));
    assert!(restored.ends_with(b"\x1b[90mRestored from 4 Dec 15:42\x1b[0m\r\n"));
}

#[test]
fn a_saved_text_too_long_for_one_frame_starts_with_the_style_and_the_link_of_its_first_line() {
    // Each line ends in the red and the link that the next line starts with, and colors of 24
    // bits in between make the text of 3,000 lines longer than a frame.
    let line = (0..80).fold(
        String::from("\x1b]8;id=docs;https://example.com\x1b\\\x1b[31mred "),
        |mut line, column| {
            // Writing into a `String` can't fail.
            let _ = write!(line, "\x1b[1;38;2;{column};0;0mx");
            line
        },
    ) + "\x1b[0;31m red\r\n";
    let size = Size {
        columns: 132,
        lines: 24,
        cell_width: 8,
        cell_height: 16,
    };
    let mut original = ParsedTerminal::new(size, crate::config::SCROLLBACK_LINES);
    original.advance(line.repeat(3_000).as_bytes(), Delivery::Sent);
    let text = original.text();
    assert!(text.len() > RESTORED_TEXT);

    let mut shown = ParsedTerminal::new(size, crate::config::SCROLLBACK_LINES);
    shown.advance(&above_new_shell(&text, ""), Delivery::Sent);
    let grid = shown.term_mut().grid();
    let first = &grid[Line(grid.topmost_line().0)][Column(0)];
    assert_eq!(
        (first.c, first.fg),
        ('r', Color::Named(NamedColor::Red)),
        "the first cell of the restored text"
    );
    assert_eq!(
        first.hyperlink().map(|link| link.uri().to_owned()),
        Some("https://example.com".to_owned()),
        "the link of the first cell of the restored text"
    );
}

#[test]
fn a_file_is_left_over_when_no_saved_window_names_it_and_the_connected_shell_host_has_not_its_number()
 {
    let host = HostId(0xabc);
    let named = ["0000000000000123-4".to_string()];
    for kept in [
        "0000000000000abc-7",
        "0000000000000abc-12.partial",
        "0000000000000123-4",
        "0000000000000123-4.partial",
    ] {
        assert!(!is_left_over(kept, &named, host), "{kept}");
    }
    for left_over in [
        "0000000000000def-7",
        "0000000000000def-7.partial",
        "0000000000000123-5",
        "0000000000000123-45",
        "0000000000000123-4.old",
        "0000000000000abc",
        "notes.txt",
        "",
    ] {
        assert!(is_left_over(left_over, &named, host), "{left_over}");
    }
}
