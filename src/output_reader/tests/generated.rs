//! Tests of many generated inputs for the OSC sequences that the output reader frames: the
//! notification sequences, the folder reports and the OSC 133 marks (`docs/design.md`,
//! Notifications and Terminal features). The inputs are valid sequences with near-valid
//! changes, split into reads at random places.

use super::*;
use crate::notification_sequence::NotificationText;
use crate::osc::{Sequence, Sequences};
use crate::shell_integration::{CommandMark, command_mark};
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

/// The marks that the framing finds in `output`, in order, each with the length of `output`
/// up to its end.
fn marks(output: &[u8]) -> Vec<(usize, CommandMark)> {
    let mut sequences = Sequences::keeping(COMMAND_MARK_NUMBERS);
    let mut rest = output.iter();
    std::iter::from_fn(|| {
        let mark = command_mark(sequences.next_in(&mut rest)?);
        Some((output.len() - rest.len(), mark))
    })
    .filter_map(|(end, mark)| Some((end, mark?)))
    .collect()
}

/// Whether `commands`, after a read that ended `mark` and no other, tells of that mark.
fn tells_of(commands: MarkedCommands, mark: CommandMark) -> bool {
    let MarkedCommands { report, started } = commands;
    match mark {
        CommandMark::PromptStart | CommandMark::CommandLineStart => {
            report.is_at_prompt() && !started
        }
        CommandMark::CommandStart => report.command_start().is_some() && started,
        CommandMark::CommandEnd(exit_status) => {
            let ended = report.last_ended().map(|ended| ended.exit_status);
            ended == Some(exit_status) && report.command_start().is_none() && !started
        }
    }
}

/// What the shell host makes of `bytes`, with no bell heard, so that only a notification asks
/// for attention.
fn read_without_bells<'a>(
    terminal: &mut Terminal<ShellHostRole>,
    bytes: &'a [u8],
) -> ShellHostRead<'a> {
    let Terminal {
        reader,
        term,
        images,
        ..
    } = terminal;
    reader.read(term, images, bytes, || false)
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
    let now = Instant::now();
    for case in 0..testing::cases(300, 5_000) {
        let output = output(&mut random);
        let reads = reads(&mut random, &output);

        let whole = Terminal::of_a_window().read_at(&output, now);
        let mut terminal = Terminal::of_a_window();
        let split: Vec<WindowRead> = reads
            .iter()
            .map(|read| terminal.read_at(read, now))
            .collect();
        assert_eq!(
            split
                .iter()
                .rev()
                .find_map(|read| read.commands)
                .map(|commands| commands.report),
            whole.commands.map(|commands| commands.report),
            "case {case}: {output:?}"
        );
        let notifications: Vec<&NotificationText> = split
            .iter()
            .filter_map(|read| read.notification.as_ref())
            .collect();
        assert_eq!(
            notifications.first().copied(),
            whole.notification.as_ref(),
            "case {case}: {output:?}"
        );
        for text in notifications {
            check_text(text, case);
        }

        // Reads that each end at the end of a mark show every mark in a report of its own.
        let mut terminal = Terminal::of_a_window();
        let mut rest = 0;
        for (end, mark) in marks(&output) {
            let commands = terminal.read_at(&output[rest..end], now).commands;
            assert!(
                commands.is_some_and(|commands| tells_of(commands, mark)),
                "case {case}, {mark:?}: {output:?}"
            );
            rest = end;
        }
        assert_eq!(
            terminal.read_at(&output[rest..], now).commands,
            None,
            "case {case}: {output:?}"
        );

        let whole = read_without_bells(&mut Terminal::of_the_shell_host(), &output);
        let mut terminal = Terminal::of_the_shell_host();
        let split: Vec<ShellHostRead> = reads
            .iter()
            .map(|read| read_without_bells(&mut terminal, read))
            .collect();
        assert_eq!(
            split.iter().any(|read| read.attention),
            whole.attention,
            "case {case}: {output:?}"
        );
        assert_eq!(
            split.iter().rev().find_map(|read| read.folder.as_ref()),
            whole.folder.as_ref(),
            "case {case}: {output:?}"
        );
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
        let mut rest = output.iter();
        while let Some(sequence) = sequences.next_in(&mut rest) {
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
