use super::*;

/// Whether each sequence that `output` ends is cut, and how many bytes it holds.
fn ends(output: &[u8]) -> Vec<(bool, usize)> {
    let mut sequences = Sequences::default();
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
    let output = format!("\x1b]{}\x07\x1b]9;x\x1b\\", "a".repeat(100_000));
    let output = output.as_bytes();
    assert_eq!(ends(output), [(true, 16 * 1024), (false, 3)]);
}
