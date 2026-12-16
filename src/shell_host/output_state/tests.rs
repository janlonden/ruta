//! Tests of what the state writer does with a read of a shell's output: the order of the
//! events that it sends, and what it keeps for the view.

use super::*;
use crate::shell_integration::ExitStatus;

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// An event that the state writer sent, without the ones that only redraw the pointer.
#[derive(Debug, PartialEq)]
enum Sent {
    Bell,
    Reply(String),
    Reported,
    Notification(String),
    Wakeup,
}

/// The events that wait in `events`, in the order they were sent.
// alacritty's Event has many variants that no test here sends.
#[allow(clippy::wildcard_enum_match_arm)]
fn sent(events: &mut UnboundedReceiver<FeedEvent>) -> Vec<Sent> {
    std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            FeedEvent::Terminal(Event::Bell) => Some(Sent::Bell),
            FeedEvent::Terminal(Event::PtyWrite(reply)) => Some(Sent::Reply(reply)),
            FeedEvent::Terminal(Event::Wakeup) => Some(Sent::Wakeup),
            FeedEvent::Terminal(_) => None,
            FeedEvent::Notification(text) => Some(Sent::Notification(text.body)),
            FeedEvent::Reported => Some(Sent::Reported),
        })
        .collect()
}

fn new_state() -> (OutputState, UnboundedReceiver<FeedEvent>) {
    OutputState::new(SIZE, crate::config::SCROLLBACK_LINES)
}

/// The exit status of the last command that ended.
fn exit_status(state: &OutputState) -> Option<ExitStatus> {
    state
        .command_report()
        .last_ended()
        .map(|ended| ended.exit_status)
}

/// The terminal answers its queries and rings while it parses. What the output reader found
/// follows, and the view draws last.
#[test]
fn the_events_of_a_read_follow_its_parse_in_one_order_and_the_view_draws_last() {
    let (state, mut events) = new_state();
    // The bell and the query for the cursor's place come last in the read, and their events
    // come first.
    state
        .state_writer()
        .write(b"\x1b]9;Done\x07\x1b]133;C\x07\x1b]133;D;1\x07\x1b_Ga=p,i=7\x1b\\\x07\x1b[6n");
    let events = sent(&mut events);
    let [
        Sent::Bell,
        Sent::Reply(cursor),
        Sent::Reported,
        Sent::Reply(image),
        Sent::Notification(text),
        Sent::Wakeup,
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert_eq!(cursor, "\x1b[1;1R");
    assert!(image.starts_with("\x1b_Gi=7;ENOENT"), "{image:?}");
    assert_eq!(text, "Done");
    assert_eq!(exit_status(&state), Some(ExitStatus::Failed(1)));
}

#[test]
fn only_a_mark_that_starts_a_command_tells_the_view_of_a_report() {
    let (state, mut events) = new_state();
    let mut writer = state.state_writer();
    writer.write(b"\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
    assert_eq!(sent(&mut events), [Sent::Wakeup]);
    assert!(state.command_report().is_at_prompt());
    writer.write(b"\x1b]133;C\x07");
    assert_eq!(sent(&mut events), [Sent::Reported, Sent::Wakeup]);
    assert!(state.command_report().command_start().is_some());
}

/// The terminal holds back the bytes of a synchronized update, and its bell with them. The
/// output reader finds the sequences in the same bytes at once.
#[test]
fn a_read_that_waits_in_a_synchronized_update_reports_and_posts_without_a_draw() {
    let (state, mut events) = new_state();
    let mut writer = state.state_writer();
    writer.write(b"\x1b[?2026h");
    assert_eq!(sent(&mut events), [Sent::Wakeup]);
    writer.write(b"text\x07\x1b]133;D;2\x07\x1b]9;Done\x07");
    assert_eq!(sent(&mut events), [Sent::Notification("Done".into())]);
    assert_eq!(exit_status(&state), Some(ExitStatus::Failed(2)));
    writer.end_sync();
    assert_eq!(sent(&mut events), [Sent::Bell, Sent::Wakeup]);
}

/// The state of the shell host's terminal comes from the shell host and not from the program,
/// so nothing in it reports, posts or gets a reply.
#[test]
fn the_state_that_rebuilds_the_terminal_rings_only_the_bell_that_no_window_received() {
    for (bell, expected) in [
        (true, vec![Sent::Bell, Sent::Wakeup]),
        (false, vec![Sent::Wakeup]),
    ] {
        let (state, mut events) = new_state();
        state.state_writer().replay(
            b"text\x1b]133;C\x07\x1b]9;Done\x07\x1b_Ga=p,i=7\x1b\\",
            bell,
        );
        assert_eq!(sent(&mut events), expected);
        assert_eq!(state.command_report(), CommandReport::default());
    }
}
