//! Tests of the bell that the shell host's parsed terminal records for the next connect.

use super::*;

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// A bell inside a synchronized update rings when the update ends. A connect that ends it
/// rings it in no window: the state carries no bell, and a window that received the bytes
/// holds them in its own update until a deadline after the shell host's. So the window that
/// connects counts it, as `docs/design.md` (Windows and quitting) asks for a bell that no
/// window received.
#[test]
fn a_bell_in_a_synchronized_update_that_a_connect_ends_sets_the_attention_mark() {
    for delivery in [Delivery::Sent, Delivery::Kept] {
        let mut terminal = ParsedTerminal::new(SIZE);
        terminal.advance(b"\x1b[?2026hbefore the bell\x07", delivery);
        assert!(
            terminal.take_replay().bell,
            "after output that was {delivery:?}"
        );
        assert!(
            !terminal.take_replay().bell,
            "at a second connect after {delivery:?}"
        );
    }
}

/// A notification sequence counts as a bell for the attention mark (`docs/design.md`,
/// Notifications), so one in output that no window received sets the mark at the next
/// connect. The replay carries no text, and the window posts what a bell posts.
#[test]
fn a_notification_sequence_that_no_window_received_sets_the_attention_mark_at_the_next_connect() {
    let mut terminal = ParsedTerminal::new(SIZE);
    terminal.advance(b"\x1b]777;notify;Claude", Delivery::Kept);
    terminal.advance(b" Code;Waiting\x07", Delivery::Kept);
    assert!(terminal.take_replay().bell);
    assert!(!terminal.take_replay().bell, "at a second connect");

    terminal.advance(b"\x1b]9;Done\x1b\\", Delivery::Sent);
    assert!(
        !terminal.take_replay().bell,
        "after output that a window received"
    );
}

/// The shell host sets the mark for the OSC 99 notifications that a window would post: once
/// the last part arrives, and only when a part had text.
#[test]
fn an_osc_99_notification_sets_the_attention_mark_once_its_last_part_with_text_arrives() {
    let mut terminal = ParsedTerminal::new(SIZE);
    terminal.advance(b"\x1b]99;i=1:d=1:a=focus;\x1b\\", Delivery::Kept);
    assert!(!terminal.take_replay().bell, "after a part without text");
    terminal.advance(b"\x1b]99;i=2:d=0:p=title;Claude Code\x1b\\", Delivery::Kept);
    assert!(!terminal.take_replay().bell, "while its parts wait");
    terminal.advance(b"\x1b]99;i=2:d=1:a=focus;\x1b\\", Delivery::Kept);
    assert!(terminal.take_replay().bell, "after its last part");
}
