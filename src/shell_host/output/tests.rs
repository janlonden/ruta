//! Tests of the output that the shell host keeps of a shell.

use super::*;

/// The output with a limit of `limit` bytes after `pushes`, each sent to a connected window.
fn pushed(limit: usize, pushes: &[&[u8]]) -> Output {
    pushes
        .iter()
        .fold(Output::with_limit(limit), |output, bytes| {
            output.push(bytes, Delivery::Sent)
        })
}

#[test]
fn output_under_the_limit_is_kept_whole() {
    let output = pushed(16, &[b"one\n", b"two"]);
    assert_eq!(output.kept(), b"one\ntwo");
}

#[test]
fn the_buffer_trims_at_a_line_break() {
    // 17 bytes over a limit of 16 must lose 1, and the first line break after it ends the cut.
    let output = pushed(16, &[b"first line\nsecond", b"\n"]);
    assert_eq!(output.kept(), b"second\n");
}

#[test]
fn a_line_break_just_before_the_bytes_that_stay_ends_the_cut() {
    // 9 bytes over a limit of 5 must lose 4, which end with the first line break.
    let output = pushed(5, &[b"abc\n", b"de\nfg"]);
    assert_eq!(output.kept(), b"de\nfg");
}

#[test]
fn the_buffer_never_splits_an_escape_sequence_that_ends_before_the_line_break() {
    // The limit falls inside the color sequence, and the cut goes on to the line break.
    let output = pushed(16, &[b"ab\x1b[31mred\x1b[0m\nkept"]);
    assert_eq!(output.kept(), b"kept");
}

#[test]
fn without_a_line_break_the_buffer_cuts_before_an_escape() {
    // Claude Code's default renderer moves the cursor and writes no line feed.
    let output = pushed(16, &[b"\x1b[2;1Hhello\x1b[3;1Hworld"]);
    assert_eq!(output.kept(), b"\x1b[3;1Hworld");
}

#[test]
fn the_cut_skips_an_escape_that_ends_a_string() {
    // `ESC \` ends the OSC that sets the title, so the cut goes on to the CSI after it.
    let output = pushed(16, &[b"\x1b]0;a title\x1b\\\x1b[Hab"]);
    assert_eq!(output.kept(), b"\x1b[Hab");
}

#[test]
fn bytes_with_neither_a_line_break_nor_an_escape_lose_whole_characters() {
    // Each `ä` is two bytes, and the limit falls inside the third one.
    let output = pushed(5, &["ääää".as_bytes()]);
    assert_eq!(output.kept(), "ää".as_bytes());
}

#[test]
fn the_buffer_holds_four_mebibytes() {
    let line = [[b'x'; 1023].as_slice(), b"\n"].concat();
    let output = (0..5000).fold(Output::default(), |output, _| {
        output.push(&line, Delivery::Sent)
    });
    assert_eq!(output.kept().len(), 4 * 1024 * 1024);
}

#[test]
fn the_byte_count_follows_what_the_window_received() {
    let output = Output::with_limit(16).push(b"seen", Delivery::Sent);
    assert_eq!(output.received(), 4);
    let output = output.push(b" unseen", Delivery::Kept);
    assert_eq!(output.received(), 4);
    let (output, replay) = output.replay();
    assert_eq!(replay.bytes, b"seen unseen");
    assert_eq!(replay.unreceived, 4);
    assert_eq!(output.received(), 11);
}

#[test]
fn a_replay_of_trimmed_output_starts_its_unreceived_bytes_after_the_trimmed_ones() {
    let output = Output::with_limit(8)
        .push(b"old\n", Delivery::Sent)
        .push(b"new\nmore", Delivery::Kept);
    let (_, replay) = output.replay();
    assert_eq!(replay.bytes, b"new\nmore");
    assert_eq!(replay.unreceived, 0);
}

#[test]
fn a_replay_of_output_the_window_received_has_nothing_unreceived() {
    let (_, replay) = pushed(16, &[b"all seen"]).replay();
    assert_eq!(replay.unreceived, replay.bytes.len());
}

#[test]
fn a_line_break_far_past_the_cut_doesnt_drop_the_output_before_it() {
    // Claude Code's frames start with an escape and hold no line feed. One line feed after
    // `SEARCH` bytes of them must not take every frame before it with the trim.
    let frame = [b"\x1b[H".as_slice(), &[b'x'; 61]].concat();
    let limit = 4 * SEARCH;
    let frames = vec![frame.as_slice(); limit / frame.len()];
    let output = pushed(limit, &frames).push(&[b"\n", frame.as_slice()].concat(), Delivery::Sent);
    // 65 bytes over the limit, and the first escape at or after them starts the third frame.
    assert_eq!(output.kept().len(), limit + 65 - 2 * frame.len());
    assert!(output.kept().starts_with(b"\x1b[H"));
}
