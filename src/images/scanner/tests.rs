//! Tests of the scanner that splits a terminal's output into bytes for vte and the strings
//! that carry images.

use super::*;

/// The pieces of `reads`, scanned one after another, with neighbouring bytes joined.
fn pieces(reads: &[&[u8]]) -> Vec<Piece<'static>> {
    let mut scanner = Scanner::default();
    let mut pieces: Vec<Piece<'static>> = Vec::new();
    let longest = LONGEST_STRING;
    for read in reads {
        scanner.scan(read, longest, |piece| match (pieces.last_mut(), piece) {
            (Some(Piece::Bytes(last)), Piece::Bytes(bytes)) => {
                let joined = [*last, bytes].concat();
                *last = Box::leak(joined.into_boxed_slice());
            }
            (_, Piece::Bytes(bytes)) => pieces.push(Piece::Bytes(Box::leak(bytes.into()))),
            (_, Piece::String(kind, string)) => pieces.push(Piece::String(kind, string)),
        });
    }
    pieces
}

#[test]
fn output_without_a_string_goes_to_vte_whole() {
    let output: &[u8] = b"ls\r\n\x1b[31mred\x1b[0m";
    assert!(Scanner::default().passes(output));
    assert_eq!(pieces(&[output]), vec![Piece::Bytes(output)]);
}

#[test]
fn a_graphics_command_leaves_the_bytes_around_it_for_vte() {
    assert_eq!(
        pieces(&[b"a\x1b_Ga=T;AAAA\x1b\\b"]),
        vec![
            Piece::Bytes(b"a"),
            Piece::String(Kind::Apc, b"Ga=T;AAAA".to_vec()),
            Piece::Bytes(b"b"),
        ]
    );
}

#[test]
fn a_command_split_across_reads_at_every_byte_is_found_once() {
    let output: &[u8] = b"x\x1b[1m\x1b_Gi=1;QUJD\x1b\\y";
    for split in 1..output.len() {
        assert_eq!(
            pieces(&[&output[..split], &output[split..]]),
            vec![
                Piece::Bytes(b"x\x1b[1m"),
                Piece::String(Kind::Apc, b"Gi=1;QUJD".to_vec()),
                Piece::Bytes(b"y"),
            ],
            "split at {split}"
        );
    }
}

#[test]
fn an_application_command_of_another_program_goes_to_vte() {
    assert_eq!(
        pieces(&[b"\x1b_", b"tmux;x\x1b\\"]),
        vec![Piece::Bytes(b"\x1b_tmux;x\x1b\\")]
    );
}

#[test]
fn an_escape_inside_a_command_ends_it_unfinished_and_starts_a_sequence() {
    assert_eq!(
        pieces(&[b"\x1b_Gi=1\x1b[2Jz"]),
        vec![Piece::Bytes(b"\x1b[2Jz")]
    );
}

#[test]
fn an_inline_file_of_iterm2_ending_in_a_bell_is_a_string_and_the_bytes_around_it_go_to_vte() {
    assert_eq!(
        pieces(&[b"a\x1b]1337;File=inline=1:QUJD\x07b"]),
        vec![
            Piece::Bytes(b"a"),
            Piece::String(Kind::Osc, b"1337;File=inline=1:QUJD".to_vec()),
            Piece::Bytes(b"b"),
        ]
    );
    assert_eq!(
        pieces(&[b"\x1b]1337;File=:QUJD\x1b\\"]),
        vec![Piece::String(Kind::Osc, b"1337;File=:QUJD".to_vec())]
    );
}

#[test]
fn an_inline_file_split_across_reads_at_every_byte_is_found_once() {
    let output: &[u8] = b"x\x1b]0;t\x07\x1b]1337;File=inline=1:QUJD\x07y";
    for split in 1..output.len() {
        assert_eq!(
            pieces(&[&output[..split], &output[split..]]),
            vec![
                Piece::Bytes(b"x\x1b]0;t\x07"),
                Piece::String(Kind::Osc, b"1337;File=inline=1:QUJD".to_vec()),
                Piece::Bytes(b"y"),
            ],
            "split at {split}"
        );
    }
}

#[test]
fn other_operating_system_commands_go_to_vte_unchanged_also_split_at_every_byte() {
    let outputs: [&[u8]; 4] = [
        b"\x1b]0;title\x07",
        b"\x1b]133;A\x1b\\",
        b"\x1b]10;?\x07",
        b"\x1b]1337;SetUserVar=a=b\x07",
    ];
    for output in outputs {
        assert!(Scanner::default().passes(output), "{output:?} passes");
        for split in 1..output.len() {
            assert_eq!(
                pieces(&[&output[..split], &output[split..]]),
                vec![Piece::Bytes(output)],
                "{output:?} split at {split}"
            );
        }
    }
}

#[test]
fn a_bell_ends_only_an_operating_system_command() {
    assert_eq!(
        pieces(&[b"\x1b_Ga=T;\x07AAAA\x1b\\"]),
        vec![Piece::String(Kind::Apc, b"Ga=T;\x07AAAA".to_vec())]
    );
}
