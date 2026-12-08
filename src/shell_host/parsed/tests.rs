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
        let mut terminal = ParsedTerminal::new(SIZE, crate::config::SCROLLBACK_LINES);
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
