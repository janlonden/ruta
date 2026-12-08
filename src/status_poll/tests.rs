//! The tests of a round of the status poll, with what a fake process probe answers.

use std::time::{Duration, Instant};

use super::*;
use crate::config::NOTIFY_AFTER;
use crate::grid::GridSize;
use crate::process_probe::Foreground;
use crate::shell_integration::ExitStatus;
use crate::status::{Ending, Mark};

/// Two started terminals side by side, the second one focused.
fn two_started() -> (Arrangement, TerminalId, TerminalId) {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, first) = arrangement.open().unwrap();
    let (arrangement, second) = arrangement.open().unwrap();
    let arrangement = arrangement
        .started(first, "zsh", None)
        .unwrap()
        .started(second, "zsh", None)
        .unwrap();
    (arrangement, first, second)
}

/// What the fake probe answers for terminal `id`: `command` in the foreground, with its
/// program in `/usr/bin`, and the folder `/home/jan`.
fn probed(id: TerminalId, command: Option<&str>) -> Probed {
    Probed {
        id,
        answer: Answer {
            foreground: command.map(|name| Foreground {
                name: name.into(),
                pid: 100 + id.0 as u32,
                program: Some(format!("/usr/bin/{name}").into()),
            }),
            folder: Some("/home/jan".into()),
        },
        last_ended: None,
    }
}

/// The round `seconds` after `start`, with the default threshold of the ended mark.
fn at(start: Instant, seconds: u64) -> Round {
    Round {
        now: start + Duration::from_secs(seconds),
        notify_after: NOTIFY_AFTER,
    }
}

/// Takes a round of each of `rounds`, the seconds after `start` and what it found, in an
/// active window that reads no session files, and gives the changes of each.
fn rounds(
    arrangement: &Arrangement,
    start: Instant,
    rounds: &[(u64, Vec<Probed>)],
) -> Vec<Changes> {
    let mut arrangement = arrangement.clone();
    let mut poll = StatusPoll::default();
    rounds
        .iter()
        .map(|(seconds, probed)| {
            let round = at(start, *seconds);
            let (next, changes) = poll
                .clone()
                .take_round(&arrangement, probed, None, true, round);
            poll = next;
            if let Some(changed) = &changes.arrangement {
                arrangement = changed.clone();
            }
            changes
        })
        .collect()
}

fn title_and_mark(changes: &Changes, id: TerminalId) -> (&str, Mark) {
    let status = changes.arrangement.as_ref().unwrap().status(id).unwrap();
    (status.title(), status.mark())
}

#[test]
fn a_command_that_starts_and_ends_titles_and_marks_its_terminal_while_it_runs() {
    let (arrangement, first, second) = two_started();
    let changes = rounds(
        &arrangement,
        Instant::now(),
        &[
            (0, vec![probed(first, Some("make")), probed(second, None)]),
            (1, vec![probed(first, None), probed(second, None)]),
            (2, vec![probed(first, None), probed(second, None)]),
        ],
    );
    assert_eq!(title_and_mark(&changes[0], first), ("make", Mark::Running));
    assert_eq!(title_and_mark(&changes[1], first), ("zsh", Mark::Idle));
    assert_eq!(changes[2].arrangement, None);
}

#[test]
fn a_long_command_that_fails_in_a_terminal_without_the_focus_gets_the_red_ended_mark() {
    let (arrangement, first, _) = two_started();
    let start = Instant::now();
    let failed = Probed {
        last_ended: Some(EndedCommand {
            at: start + Duration::from_secs(60),
            run_time: Some(Duration::from_secs(60)),
            exit_status: ExitStatus::Failed(1),
        }),
        ..probed(first, None)
    };
    let changes = rounds(
        &arrangement,
        start,
        &[(0, vec![probed(first, Some("make"))]), (60, vec![failed])],
    );
    assert_eq!(
        title_and_mark(&changes[1], first),
        ("make", Mark::Ended(Ending::Failed))
    );
}

#[test]
fn claude_code_starts_once_when_a_terminal_gets_it_in_its_foreground() {
    let (arrangement, first, second) = two_started();
    let started = |changes: &[Changes]| -> Vec<bool> {
        changes
            .iter()
            .map(|changes| changes.claude_code_started)
            .collect()
    };
    let changes = rounds(
        &arrangement,
        Instant::now(),
        &[
            (0, vec![probed(first, Some("make"))]),
            (1, vec![probed(first, Some("claude"))]),
            (2, vec![probed(first, Some("claude"))]),
        ],
    );
    assert_eq!(started(&changes), [false, true, false]);

    // macOS names Claude Code's process after its version, and its program file says what it
    // is.
    let mut versioned = probed(second, Some("2.1.3"));
    versioned.answer.foreground.as_mut().unwrap().program =
        Some("/Users/jan/.local/share/claude/versions/2.1.3".into());
    let changes = rounds(&arrangement, Instant::now(), &[(0, vec![versioned])]);
    assert_eq!(started(&changes), [true]);
}

#[test]
fn a_folder_that_changed_since_the_last_round_asks_for_a_save() {
    let (arrangement, first, second) = two_started();
    let in_folder = |id, folder: &str| Probed {
        answer: Answer {
            folder: Some(folder.into()),
            ..Answer::default()
        },
        ..probed(id, None)
    };
    let changes = rounds(
        &arrangement,
        Instant::now(),
        &[
            (0, vec![in_folder(first, "/home/jan")]),
            (1, vec![in_folder(first, "/home/jan")]),
            (2, vec![in_folder(first, "/tmp")]),
            (3, vec![in_folder(first, "/tmp"), in_folder(second, "/srv")]),
        ],
    );
    let saves: Vec<bool> = changes.iter().map(|changes| changes.save).collect();
    // A new terminal starts its own save when it joins the arrangement.
    assert_eq!(saves, [false, false, true, false]);
}

#[test]
fn the_shell_host_hears_of_a_terminals_claude_code_session_only_when_it_changes() {
    let (arrangement, first, second) = two_started();
    let session = SessionId::new("4f1c-a2");
    let probed = [probed(first, Some("claude")), probed(second, None)];
    let take = |poll: StatusPoll, sessions: Option<Vec<(TerminalId, Option<SessionId>)>>| {
        poll.take_round(&arrangement, &probed, sessions, true, at(Instant::now(), 0))
    };
    let read = vec![(first, session.clone()), (second, None)];

    let (poll, changes) = take(StatusPoll::default(), Some(read.clone()));
    assert_eq!(changes.sessions, read);
    assert_eq!(poll.claude_session(first), session.as_ref());
    let (poll, changes) = take(poll, Some(read.clone()));
    assert_eq!(changes.sessions, []);
    // A window that reads no session files tells nothing and forgets nothing.
    let (poll, changes) = take(poll, None);
    assert_eq!(changes.sessions, []);
    assert_eq!(poll.claude_session(first), session.as_ref());

    let (poll, changes) = take(poll, Some(vec![(first, None), (second, None)]));
    assert_eq!(changes.sessions, [(first, None)]);
    assert_eq!(poll.claude_session(first), None);
}
