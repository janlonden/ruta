use super::*;

/// The numbers that the tests keep, which are the notification sequences' numbers.
const KEPT: &[&[u8]] = &[b"9", b"777", b"99"];

/// Whether each sequence that `output` ends is cut, and how many bytes it holds.
fn ends(output: &[u8]) -> Vec<(bool, usize)> {
    let mut sequences = Sequences::keeping(KEPT);
    output
        .iter()
        .filter_map(|&byte| {
            sequences.step(byte).map(|sequence| match sequence {
                Sequence::Whole(bytes) => (false, bytes.len()),
                Sequence::Cut(bytes) => (true, bytes.len()),
            })
        })
        .collect()
}

#[test]
fn a_sequence_longer_than_16_kib_ends_cut_to_its_first_16_kib_and_the_next_one_is_whole() {
    let output = format!("\x1b]9;{}\x07\x1b]9;x\x1b\\", "a".repeat(100_000));
    let output = output.as_bytes();
    assert_eq!(ends(output), [(true, 16 * 1024), (false, 3)]);
}

#[test]
fn a_sequence_of_a_number_that_the_scanner_does_not_keep_ends_nothing() {
    let output = format!(
        "\x1b]1337;File=inline=1:{}\x07\x1b]90;x\x07\x1b]7770;x\x1b\\\x1b]2;title\x07\x1b]99;x\x07",
        "A".repeat(100_000)
    );
    assert_eq!(ends(output.as_bytes()), [(false, 4)]);
}

/// An inline image of iTerm2 is an OSC 1337 sequence of megabytes, and every byte of it passes
/// through the scanner, so the scanner copies none of it.
#[test]
fn the_scanner_keeps_no_byte_of_a_sequence_of_another_number() {
    let mut sequences = Sequences::keeping(KEPT);
    let output = format!("\x1b]1337;File=inline=1:{}", "A".repeat(100_000));
    for &byte in output.as_bytes() {
        assert_eq!(sequences.step(byte), None);
    }
    assert_eq!(sequences.sequence, b"");
}
