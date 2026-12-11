//! The notification sequences OSC 9, OSC 777 and OSC 99 (`docs/design.md`, Notifications).
//! The framing of the sequences in reads of output is in `output_reader`'s tests.

use super::*;

/// The notification texts that `sequences` finish in order, each a complete OSC sequence
/// given without its introducer and its end.
fn texts(sequences: &[&[u8]]) -> Vec<NotificationText> {
    let mut notifications = Notifications::default();
    sequences
        .iter()
        .filter_map(|&sequence| notifications.take(Sequence::Whole(sequence)))
        .collect()
}

fn text(title: &str, body: &str) -> NotificationText {
    NotificationText {
        title: title.to_string(),
        body: body.to_string(),
    }
}

#[test]
fn osc_9_gives_the_body() {
    assert_eq!(
        texts(&[b"9;Claude: waiting", b"9;build done"]),
        [text("", "Claude: waiting"), text("", "build done")]
    );
}

#[test]
fn osc_777_gives_the_title_and_the_body() {
    assert_eq!(
        texts(&[
            b"777;notify;Claude Code;Waiting for you",
            b"777;notify;Gemini;Done; all tests pass",
        ]),
        [
            text("Claude Code", "Waiting for you"),
            text("Gemini", "Done; all tests pass"),
        ]
    );
}

#[test]
fn osc_99_without_parts_gives_the_title() {
    assert_eq!(
        texts(&[b"99;;Hello", b"99;i=7:p=body;Waiting"]),
        [text("Hello", ""), text("", "Waiting")]
    );
}

#[test]
fn the_osc_99_parts_of_one_id_make_one_notification_once_a_part_without_d_0_arrives() {
    // Claude Code's kitty channel writes these three parts.
    let parts: [&[u8]; 3] = [
        b"99;i=1:d=0:p=title;Claude Code",
        b"99;i=1:p=body;Waiting for you",
        b"99;i=1:d=1:a=focus;",
    ];
    assert_eq!(texts(&parts), [text("Claude Code", "Waiting for you")]);
}

#[test]
fn osc_99_parts_of_one_kind_join_and_other_ids_wait_apart() {
    assert_eq!(
        texts(&[
            b"99;i=a:d=0;Build ",
            b"99;i=b:d=0;Other",
            b"99;i=a:d=0;done",
            b"99;i=a:p=body;in 3 s",
            b"99;i=b:p=body;second",
        ]),
        [text("Build done", "in 3 s"), text("Other", "second")]
    );
}

#[test]
fn osc_9_with_a_number_and_a_semicolon_is_a_conemu_command_and_gives_nothing() {
    assert_eq!(
        texts(&[b"9;4;1;50", b"9;9;\"C:\\Users\\jan\"", b"9;12;x",]),
        []
    );
}

#[test]
fn other_sequences_and_an_osc_99_part_with_no_text_give_nothing() {
    assert_eq!(
        texts(&[
            b"0;vim",
            b"7;file:///tmp",
            b"777;precmd",
            b"99;i=1:d=1:a=focus;",
        ]),
        []
    );
}

#[test]
fn an_osc_99_part_in_base64_adds_nothing_wherever_its_e_1_stands_in_the_metadata() {
    assert_eq!(
        texts(&[
            b"99;i=6:e=1:p=body;SGVsbG8=",
            b"99;i=7:p=title:e=1;SGVsbG8="
        ]),
        []
    );
}

#[test]
fn an_empty_title_or_body_stays_empty_for_the_window_to_fill() {
    assert_eq!(
        texts(&[b"777;notify;;Body", b"777;notify;Title", b"9;"]),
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
        texts(&[b"777;notify;Ti\x08tle\x7f;Bo\x05dy\x01\n"]),
        [text("Title", "Body")]
    );
}

#[test]
fn the_title_stops_at_200_characters_and_the_body_at_1000() {
    let sequence = format!("777;notify;{};{}", "å".repeat(300), "b".repeat(2000));
    assert_eq!(
        texts(&[sequence.as_bytes()]),
        [text(&"å".repeat(200), &"b".repeat(1000))]
    );
    let parts = format!("99;i=1:d=0;{0}", "t".repeat(150));
    let last = format!("99;i=1;{}", "t".repeat(150));
    assert_eq!(
        texts(&[parts.as_bytes(), last.as_bytes()]),
        [text(&"t".repeat(200), "")]
    );
}

/// The framing keeps the first 16 KiB of a sequence, which holds a title and a body at their
/// limits.
#[test]
fn a_sequence_that_the_framing_cut_gives_its_title_and_body_cut_to_their_limits() {
    let body = "b".repeat(100_000);
    let osc_777 = format!("777;notify;{};{body}", "å".repeat(300));
    let osc_9 = format!("9;{body}");
    let cut = |sequence: &str| -> Option<NotificationText> {
        Notifications::default().take(Sequence::Cut(&sequence.as_bytes()[..16 * 1024]))
    };
    assert_eq!(
        cut(&osc_777),
        Some(text(&"å".repeat(200), &"b".repeat(1000)))
    );
    assert_eq!(cut(&osc_9), Some(text("", &"b".repeat(1000))));
}

/// The shell host keeps no text, because it only sets the attention mark at the next connect,
/// and it finds a notification in each sequence where the window finds one.
#[test]
fn the_shell_host_finds_a_notification_in_the_sequences_where_the_window_finds_one() {
    let sequences: [(&[u8], bool); 11] = [
        (b"9;build done", true),
        (b"9;", true),
        (b"9;4;1;50", false),
        (b"777;notify;;", true),
        (b"777;precmd", false),
        (b"99;i=1:d=1:a=focus;", false),
        (b"99;i=2:d=0:p=title;Claude Code", false),
        (b"99;i=2:d=1:a=focus;", true),
        (b"99;i=3;\x01\x7f\xc2\x85", false),
        (b"99;i=4:e=1;SGVsbG8=", false),
        (b"99;i=5;\xff", true),
    ];
    let mut window = Notifications::<NotificationText>::default();
    let mut shell_host = Notifications::<AnyText>::default();
    for (sequence, finishes) in sequences {
        assert_eq!(
            window.take(Sequence::Whole(sequence)).is_some(),
            finishes,
            "the window, {sequence:?}"
        );
        assert_eq!(
            shell_host.take(Sequence::Whole(sequence)).is_some(),
            finishes,
            "the shell host, {sequence:?}"
        );
    }
}
