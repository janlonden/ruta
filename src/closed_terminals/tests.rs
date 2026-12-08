//! Tests of the closed terminals of a window: how many it keeps, the order of reopening and
//! what a reopened terminal shows above its new shell.

use std::time::{Duration, SystemTime};

use super::*;
use crate::grid::tests::rect;

/// 2026-12-04 15:42:30 UTC.
const DECEMBER_4: u64 = 1_796_398_950;

/// A terminal renamed `name` that closed at `DECEMBER_4` with `text`.
fn closed(name: &str, text: &[u8]) -> ClosedTerminal {
    ClosedTerminal {
        rect: rect(0, 0, 12, 12),
        grid: GridSize::new(24, 12).unwrap(),
        name: Some(name.to_string()),
        folder: PathBuf::from("/tmp"),
        text: text.to_vec(),
        claude_session: None,
        closed: SystemTime::UNIX_EPOCH + Duration::from_secs(DECEMBER_4),
    }
}

/// The renames of the terminals that reopening one after the other brings back.
fn reopened_in_order(mut closed_terminals: ClosedTerminals) -> Vec<String> {
    let mut names = Vec::new();
    while let Some((newest, rest)) = closed_terminals.take_newest() {
        names.push(newest.name.unwrap());
        closed_terminals = rest;
    }
    names
}

#[test]
fn reopening_brings_back_the_newest_closed_terminal_first() {
    let closed_terminals = ClosedTerminals::default()
        .with(closed("first", b""))
        .with(closed("second", b""))
        .with(closed("third", b""));
    assert_eq!(
        closed_terminals
            .newest()
            .and_then(|newest| newest.name.as_deref()),
        Some("third")
    );
    assert_eq!(
        reopened_in_order(closed_terminals),
        ["third", "second", "first"]
    );
}

#[test]
fn a_window_keeps_its_last_ten_closed_terminals() {
    let closed_terminals = (1..=12).fold(ClosedTerminals::default(), |kept, number| {
        kept.with(closed(&number.to_string(), b""))
    });
    let expected: Vec<String> = (3..=12).rev().map(|number| number.to_string()).collect();
    assert_eq!(reopened_in_order(closed_terminals), expected);
}

#[test]
fn a_window_with_no_closed_terminal_has_nothing_to_reopen() {
    assert_eq!(ClosedTerminals::default().newest(), None);
    assert!(ClosedTerminals::default().take_newest().is_none());
}

#[test]
fn a_reopened_terminal_shows_its_old_text_then_a_dim_line_with_the_local_time_of_the_close() {
    let terminal = closed("logs", b"\x1b[0;31m$ ls\x1b[0m\r\nsrc");
    assert_eq!(
        String::from_utf8(terminal.reopened_text(2 * 3600)).unwrap(),
        "\x1b[0;31m$ ls\x1b[0m\r\nsrc\r\n\x1b[90mReopened, closed at 17:42\x1b[0m\r\n"
    );
}

#[test]
fn a_reopened_terminal_without_text_shows_only_the_dim_line() {
    let terminal = closed("empty", b"");
    assert_eq!(
        String::from_utf8(terminal.reopened_text(-16 * 3600)).unwrap(),
        "\x1b[90mReopened, closed at 23:42\x1b[0m\r\n"
    );
}
