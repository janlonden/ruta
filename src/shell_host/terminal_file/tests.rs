//! Tests of the rule that decides when the shell host writes a terminal's file, on a clock that
//! the test moves.

use std::time::{Duration, Instant, SystemTime};

use super::*;

fn seconds(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

#[test]
fn a_terminal_whose_file_has_all_its_output_is_never_due() {
    let now = Instant::now();
    assert!(!is_due(None, Occasion::At(now)));
    assert!(!is_due(None, Occasion::SessionEnds));
}

#[test]
fn a_terminal_is_not_due_while_its_output_keeps_arriving() {
    let start = Instant::now();
    // Output every 2 seconds for a minute, checked a moment before each next output.
    for step in 0..30 {
        let last_output = start + seconds(2.0) * step;
        let check = last_output + seconds(1.9);
        assert!(
            !is_due(Some(last_output), Occasion::At(check)),
            "step {step}"
        );
    }
}

#[test]
fn a_terminal_is_due_5_seconds_after_its_output_stops() {
    let last_output = Instant::now();
    assert!(!is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(4.99))
    ));
    assert!(is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(5.0))
    ));
    assert!(is_due(
        Some(last_output),
        Occasion::At(last_output + seconds(60.0))
    ));
}

#[test]
fn the_signal_of_a_logout_makes_every_terminal_with_unwritten_output_due_at_once() {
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
        .map(|&last_output| is_due(last_output, Occasion::SessionEnds))
        .collect();
    assert_eq!(due, [true, true, false, true]);
}

#[test]
fn the_next_write_is_5_seconds_after_the_oldest_unwritten_output() {
    let start = Instant::now();
    let terminals = [None, Some(start + seconds(3.0)), Some(start + seconds(1.0))];
    assert_eq!(next_due(terminals), Some(start + seconds(6.0)));
    assert_eq!(next_due([None, None]), None);
}

#[test]
fn a_file_reads_back_with_its_text_and_the_time_it_was_saved() {
    let file = TerminalFile {
        saved: SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_125_721),
        text: b"\x1b[0;31mred\x1b[0m\r\n{\"not\":\"a header\"}\n\xff end".to_vec(),
    };
    assert_eq!(TerminalFile::decode(&file.encode()), Some(file));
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
fn a_files_name_tells_the_shell_hosts_and_their_shells_apart() {
    assert_eq!(file_name(HostId(0xabc), ShellId(7)), "0000000000000abc-7");
    assert_ne!(
        file_name(HostId(1), ShellId(2)),
        file_name(HostId(2), ShellId(2))
    );
}
