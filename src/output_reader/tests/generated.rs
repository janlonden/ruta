//! Tests of many generated inputs for the OSC sequences that the output reader frames: the
//! notification sequences, the folder reports and the OSC 133 marks (`docs/design.md`,
//! Notifications and Terminal features). The inputs are valid sequences with near-valid
//! changes, split into reads at random places.

use alacritty_terminal::event::VoidListener;

use super::*;
use crate::notification_sequence::NotificationText;
use crate::osc::{Sequence, Sequences};
use crate::shell_integration::command_mark;
use crate::testing::{self, Random, near_valid, reads};

/// Texts that a program puts in a field, with letters of more than one byte, `%` escapes and
/// separators of the protocols.
const TEXTS: &[&str] = &[
    "",
    "Done",
    "Build finished",
    "ä",
    "日本語",
    "🦀 crab",
    "a%20b",
    "%2",
    "%zz",
    "a;b",
    "k=v:x",
    "C:\\Users\\jan",
    "/tmp/a b",
];

/// A valid OSC sequence of a kind that Ruta reads or hands on to vte.
fn valid_sequence(random: &mut Random) -> Vec<u8> {
    let text = random.pick(TEXTS).unwrap_or_default();
    let end = random.pick(&["\x07", "\x1b\\"]).unwrap_or_default();
    let body = match random.below(11) {
        0 => format!("9;{text}"),
        1 => format!("9;{};{text}", random.below(12)),
        2 => format!("9;9;\"{text}\""),
        3 => format!(
            "777;notify;{text};{}",
            random.pick(TEXTS).unwrap_or_default()
        ),
        4 => {
            // Kitty's protocol takes the keys of the metadata in any order.
            let mut keys = [
                format!("i={}", random.below(3)),
                format!("d={}", random.below(2)),
                format!(
                    "p={}",
                    random
                        .pick(&["title", "body", "close", "icon"])
                        .unwrap_or_default()
                ),
                format!("e={}", random.below(2)),
            ];
            keys.rotate_left(random.below(4));
            keys.swap(random.below(4), random.below(4));
            format!("99;{};{text}", keys.join(":"))
        }
        5 => format!(
            "133;{}",
            random.pick(&["A", "B", "C", "D"]).unwrap_or_default()
        ),
        6 => format!("133;D;{}", random.below(300)),
        7 => format!("7;file://host/{text}"),
        8 => format!("{};{text}", random.pick(&["0", "2"]).unwrap_or_default()),
        9 => format!("8;;https://example.com/{text}"),
        _ => format!("1337;SetUserVar={text}"),
    };
    format!("\x1b]{body}{end}").into_bytes()
}

/// A program's output with one to four OSC sequences, most of them changed, and text between
/// them.
fn output(random: &mut Random) -> Vec<u8> {
    (0..=random.below(4))
        .flat_map(|_| {
            let valid = valid_sequence(random);
            let sequence = if random.one_in(4) {
                valid
            } else {
                near_valid(random, &valid)
            };
            let text = random.pick(TEXTS).unwrap_or_default().as_bytes();
            [sequence, text.to_vec()].concat()
        })
        .collect()
}

/// What `reader` makes of `reads`, read into a terminal and its images in order.
fn read_all(mut reader: OutputReader, reads: &[&[u8]]) -> Framed {
    let mut term = new_term(SIZE, 10, VoidListener);
    let mut images = Images::new(SIZE, images::no_files);
    reads
        .iter()
        .map(|read| reader.read(&mut term, &mut images, read).framed)
        .fold(Framed::default(), |all, read| Framed {
            marks: [all.marks, read.marks].concat(),
            notifications: all
                .notifications
                .into_iter()
                .chain(read.notification)
                .collect(),
            folders: all.folders.into_iter().chain(read.folder).collect(),
        })
}

/// Fails the test unless the notification follows "Notifications" of `docs/design.md`: no
/// control character, and the title and the body within their lengths.
fn check_text(text: &NotificationText, case: usize) {
    for (part, length) in [(&text.title, 200), (&text.body, 1000)] {
        assert!(
            part.chars().count() <= length,
            "a part of {} characters is longer than {length} in case {case}",
            part.chars().count()
        );
        assert!(
            !part.chars().any(char::is_control),
            "{part:?} holds a control character in case {case}"
        );
    }
}

#[test]
fn generated_osc_sequences_give_the_same_report_in_any_reads_and_keep_their_rules() {
    let mut random = Random(0x6A09_E667_F3BC_C908);
    for case in 0..testing::cases(300, 5_000) {
        let output = output(&mut random);
        let reads = reads(&mut random, &output);
        for reader in [OutputReader::window, OutputReader::shell_host] {
            let whole = read_all(reader(), &[&output]);
            // The terminal's parse of the reads is the whole read's, so only the framing counts.
            let split = framed(reader(), &reads);
            assert_eq!(split.marks, whole.marks, "case {case}: {output:?}");
            assert_eq!(
                split.notifications.first(),
                whole.notifications.first(),
                "case {case}: {output:?}"
            );
            assert_eq!(
                split.folders.last(),
                whole.folders.last(),
                "case {case}: {output:?}"
            );
            for notification in [whole.notifications, split.notifications].concat() {
                match notification {
                    Notification::Text(text) => check_text(&text, case),
                    Notification::AsBell => {}
                }
            }
        }
    }
}

/// Whether the text of an OSC 9 sequence starts with a number and a semicolon, which makes it a
/// terminal command and no notification.
fn is_conemu_command(text: &[u8]) -> bool {
    let digits = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    digits > 0 && text.get(digits) == Some(&b';')
}

#[test]
fn each_generated_osc_sequence_keeps_the_rules_of_its_kind() {
    let mut random = Random(0xBB67_AE85_84CA_A73B);
    let numbers = [NOTIFICATION_NUMBERS, FOLDER_NUMBERS, COMMAND_MARK_NUMBERS].concat();
    for case in 0..testing::cases(300, 5_000) {
        let output = output(&mut random);
        let mut sequences = Sequences::keeping(&numbers);
        for &byte in &output {
            let Some(sequence) = sequences.step(byte) else {
                continue;
            };
            let (Sequence::Whole(bytes) | Sequence::Cut(bytes)) = sequence;
            assert!(
                bytes.len() <= 16 * 1024,
                "case {case} kept {} bytes",
                bytes.len()
            );
            let notification = Notifications::<NotificationText>::default().take(sequence);
            if let Some(text) = &notification {
                check_text(text, case);
            }
            // "A folder report or an OSC 133 mark longer than that reports nothing."
            if let Sequence::Cut(_) = sequence {
                assert_eq!(folder(sequence), None, "case {case}: {output:?}");
                assert_eq!(command_mark(sequence), None, "case {case}: {output:?}");
            }
            // "Ruta doesn't decode a base64 payload (`e=1`), so it adds nothing either."
            if let (Sequence::Whole(_), [b'9', b'9', b';', rest @ ..]) = (sequence, bytes) {
                let metadata = rest.split(|&byte| byte == b';').next().unwrap_or_default();
                let encoding = metadata
                    .split(|&byte| byte == b':')
                    .rev()
                    .find_map(|pair| pair.strip_prefix(b"e="));
                if encoding == Some(b"1") {
                    assert_eq!(notification, None, "case {case}: {output:?}");
                }
            }
            // "OSC 9 followed by a number and a semicolon ... is a ConEmu command and posts
            // nothing."
            if let [b'9', b';', text @ ..] = bytes
                && is_conemu_command(text)
            {
                assert_eq!(notification, None, "case {case}: {output:?}");
            }
            // "Ruta keeps the first 16 KiB of a sequence, so a longer one still posts."
            if let (Sequence::Cut(_), [b'9', b';', text @ ..]) = (sequence, bytes)
                && !is_conemu_command(text)
                && String::from_utf8_lossy(text)
                    .chars()
                    .any(|letter| !letter.is_control())
            {
                assert!(notification.is_some(), "case {case}: {output:?}");
            }
        }
    }
}
