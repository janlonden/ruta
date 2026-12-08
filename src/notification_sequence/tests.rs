//! The notification sequences OSC 9, OSC 777 and OSC 99 (`docs/design.md`, Notifications).

use super::*;
use crate::osc::Sequences;

/// The notification texts that the reads finish, one per read at most.
fn texts(reads: &[&[u8]]) -> Vec<NotificationText> {
    let mut scanner = Scanner::default();
    reads
        .iter()
        .filter_map(|read| scanner.first(read))
        .collect()
}

/// The framing of the OSC sequences in reads of output and the notifications whose parts
/// wait, as the output reader keeps them.
struct Scanner<T> {
    sequences: Sequences,
    notifications: Notifications<T>,
}

impl<T> Default for Scanner<T> {
    fn default() -> Scanner<T> {
        Scanner {
            sequences: Sequences::keeping(NOTIFICATION_NUMBERS),
            notifications: Notifications::default(),
        }
    }
}

impl<T: KeptText> Scanner<T> {
    /// The first notification that `read` finishes.
    fn first(&mut self, read: &[u8]) -> Option<T> {
        read.iter().fold(None, |first, &byte| {
            let finished = self
                .sequences
                .step(byte)
                .and_then(|sequence| self.notifications.take(sequence));
            first.or(finished)
        })
    }
}

fn text(title: &str, body: &str) -> NotificationText {
    NotificationText {
        title: title.to_string(),
        body: body.to_string(),
    }
}

#[test]
fn osc_9_gives_the_body_with_either_end() {
    assert_eq!(
        texts(&[b"\x1b]9;Claude: waiting\x07", b"\x1b]9;build done\x1b\\"]),
        [text("", "Claude: waiting"), text("", "build done")]
    );
}

#[test]
fn osc_777_gives_the_title_and_the_body_with_either_end() {
    assert_eq!(
        texts(&[
            b"\x1b]777;notify;Claude Code;Waiting for you\x07",
            b"\x1b]777;notify;Gemini;Done; all tests pass\x1b\\",
        ]),
        [
            text("Claude Code", "Waiting for you"),
            text("Gemini", "Done; all tests pass"),
        ]
    );
}

#[test]
fn osc_99_without_parts_gives_the_title_with_either_end() {
    assert_eq!(
        texts(&[b"\x1b]99;;Hello\x07", b"\x1b]99;i=7:p=body;Waiting\x1b\\"]),
        [text("Hello", ""), text("", "Waiting")]
    );
}

#[test]
fn the_osc_99_parts_of_one_id_make_one_notification_once_a_part_without_d_0_arrives() {
    // Claude Code's kitty channel writes these three parts.
    let parts: [&[u8]; 3] = [
        b"\x1b]99;i=1:d=0:p=title;Claude Code\x1b\\",
        b"\x1b]99;i=1:p=body;Waiting for you\x1b\\",
        b"\x1b]99;i=1:d=1:a=focus;\x1b\\",
    ];
    assert_eq!(texts(&parts), [text("Claude Code", "Waiting for you")]);
}

#[test]
fn osc_99_parts_of_one_kind_join_and_other_ids_wait_apart() {
    assert_eq!(
        texts(&[
            b"\x1b]99;i=a:d=0;Build \x07\x1b]99;i=b:d=0;Other\x07",
            b"\x1b]99;i=a:d=0;done\x07\x1b]99;i=a:p=body;in 3 s\x07",
            b"\x1b]99;i=b:p=body;second\x07",
        ]),
        [text("Build done", "in 3 s"), text("Other", "second")]
    );
}

#[test]
fn a_sequence_split_across_two_reads_gives_its_notification_wherever_the_split_falls() {
    let output: &[u8] = b"text\x1b]777;notify;Title;Body\x1b\\$ ";
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            texts(&[first, second]),
            [text("Title", "Body")],
            "split at {split}"
        );
    }
}

#[test]
fn osc_9_with_a_number_and_a_semicolon_is_a_conemu_command_and_gives_nothing() {
    assert_eq!(
        texts(&[
            b"\x1b]9;4;1;50\x07",
            b"\x1b]9;9;\"C:\\Users\\jan\"\x1b\\",
            b"\x1b]9;12;x\x07",
        ]),
        []
    );
}

#[test]
fn other_sequences_and_plain_text_give_nothing() {
    assert_eq!(
        texts(&[
            b"\x1b]0;vim\x07\x1b]7;file:///tmp\x07",
            b"\x1b]777;precmd\x07\x1b]99;i=1:d=1:a=focus;\x1b\\ ] 9;text",
        ]),
        []
    );
}

#[test]
fn an_empty_title_or_body_stays_empty_for_the_window_to_fill() {
    assert_eq!(
        texts(&[
            b"\x1b]777;notify;;Body\x07",
            b"\x1b]777;notify;Title\x07",
            b"\x1b]9;\x07"
        ]),
        [text("", "Body"), text("Title", ""), text("", "")]
    );
}

#[test]
fn an_empty_title_falls_back_to_the_terminals_title_and_an_empty_body_to_its_folder() {
    assert_eq!(
        text("", "Body").or_terminal("zsh", "~/code"),
        text("zsh", "Body")
    );
    assert_eq!(
        text("Title", "").or_terminal("zsh", "~/code"),
        text("Title", "~/code")
    );
    assert_eq!(
        text("Title", "Body").or_terminal("zsh", "~/code"),
        text("Title", "Body")
    );
}

#[test]
fn control_characters_drop_from_the_title_and_the_body() {
    assert_eq!(
        texts(&[b"\x1b]777;notify;Ti\x08tle\x7f;Bo\x05dy\x01\n\x07"]),
        [text("Title", "Body")]
    );
}

#[test]
fn the_title_stops_at_200_characters_and_the_body_at_1000() {
    let sequence = format!(
        "\x1b]777;notify;{};{}\x07",
        "å".repeat(300),
        "b".repeat(2000)
    );
    assert_eq!(
        texts(&[sequence.as_bytes()]),
        [text(&"å".repeat(200), &"b".repeat(1000))]
    );
    let parts = format!(
        "\x1b]99;i=1:d=0;{0}\x07\x1b]99;i=1;{0}\x07",
        "t".repeat(150)
    );
    assert_eq!(texts(&[parts.as_bytes()]), [text(&"t".repeat(200), "")]);
}

/// The scanner keeps the first 16 KiB of a sequence, which holds a title and a body at their
/// limits.
#[test]
fn a_sequence_longer_than_the_scanner_keeps_gives_its_title_and_body_cut_to_their_limits() {
    let body = "b".repeat(100_000);
    let osc_777 = format!("\x1b]777;notify;{};{body}\x07", "å".repeat(300));
    let osc_9 = format!("\x1b]9;{body}\x1b\\");
    assert_eq!(
        texts(&[osc_777.as_bytes(), osc_9.as_bytes(), b"\x1b]9;next\x07"]),
        [
            text(&"å".repeat(200), &"b".repeat(1000)),
            text("", &"b".repeat(1000)),
            text("", "next"),
        ]
    );
}

#[test]
fn a_read_with_two_sequences_gives_the_first() {
    assert_eq!(
        texts(&[b"\x1b]9;first\x07\x1b]9;second\x07"]),
        [text("", "first")]
    );
}

/// The shell host keeps no text, because it only sets the attention mark at the next connect,
/// and it finds a notification in each read where the window's scanner finds one.
#[test]
fn the_shell_host_finds_a_notification_in_the_reads_where_the_window_finds_one() {
    let reads: [(&[u8], bool); 12] = [
        (b"\x1b]9;build done\x07", true),
        (b"\x1b]9;\x07", true),
        (b"\x1b]9;4;1;50\x07", false),
        (b"\x1b]777;notify;;\x07", true),
        (b"\x1b]777;precmd\x07", false),
        (b"\x1b]99;i=1:d=1:a=focus;\x1b\\", false),
        (b"\x1b]99;i=2:d=0:p=title;Claude Code\x1b\\", false),
        (b"\x1b]99;i=2:d=1:a=focus;\x1b\\", true),
        (b"\x1b]99;i=3;\x01\x7f\xc2\x85\x07", false),
        (b"\x1b]99;i=4:e=1;SGVsbG8=\x07", false),
        (b"\x1b]99;i=5;\xff\x07", true),
        (b"plain text ] 9;x", false),
    ];
    let mut window = Scanner::<NotificationText>::default();
    let mut shell_host = Scanner::<AnyText>::default();
    for (read, finishes) in reads {
        assert_eq!(
            window.first(read).is_some(),
            finishes,
            "the window, {read:?}"
        );
        assert_eq!(
            shell_host.first(read).is_some(),
            finishes,
            "the shell host, {read:?}"
        );
    }
}
