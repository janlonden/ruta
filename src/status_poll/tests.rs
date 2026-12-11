//! The tests of a round of the status poll, with what a fake process probe answers.

use std::time::{Duration, Instant};

use super::*;
use crate::config::NOTIFY_AFTER;
use crate::grid::GridSize;
use crate::process_probe::Foreground;
use crate::shell_integration::{CommandMark, CommandReport, ExitStatus};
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
        reported_folder: None,
        at_prompt: false,
        asked: Instant::now(),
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

/// What the fake probe answers for terminal `id`, whose shell is idle in `folder` and
/// reported `reported` last through shell integration, asked at `asked`.
fn idle_in(id: TerminalId, folder: &str, reported: Option<&str>, asked: Instant) -> Probed {
    Probed {
        answer: Answer {
            folder: Some(folder.into()),
            ..Answer::default()
        },
        reported_folder: reported.map(PathBuf::from),
        asked,
        ..probed(id, None)
    }
}

/// The poll after one round that found `probed`.
fn after_round(arrangement: &Arrangement, probed: &[Probed]) -> StatusPoll {
    let round = at(Instant::now(), 0);
    StatusPoll::default()
        .take_round(arrangement, probed, None, true, round)
        .0
}

#[test]
fn the_folder_poll_rests_for_a_shell_that_is_idle_in_the_folder_it_reported() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let poll = after_round(
        &arrangement,
        &[
            idle_in(first, "/home/jan", Some("/home/jan"), asked),
            idle_in(second, "/home/jan", None, asked),
        ],
    );
    let report = CommandReport::default();
    assert!(poll.folder_poll_rests(first, report));
    // A shell that reported no folder may have changed it without a word.
    assert!(!poll.folder_poll_rests(second, report));
}

#[test]
fn the_folder_poll_runs_for_a_running_command_and_for_a_shell_away_from_its_reported_folder() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let running = Probed {
        reported_folder: Some("/home/jan".into()),
        asked,
        ..probed(first, Some("vim"))
    };
    // A shell that replaced itself with one that reports nothing, or a report of a remote
    // shell, leaves the reported folder behind.
    let elsewhere = idle_in(second, "/tmp", Some("/home/jan"), asked);
    let poll = after_round(&arrangement, &[running, elsewhere]);
    let report = CommandReport::default();
    assert!(!poll.folder_poll_rests(first, report));
    assert!(!poll.folder_poll_rests(second, report));
}

#[test]
fn a_command_that_starts_after_the_probe_asked_ends_the_rest_until_the_next_round() {
    let (arrangement, first, _) = two_started();
    let start = Instant::now();
    let asked = start + Duration::from_secs(1);
    let poll = after_round(
        &arrangement,
        &[idle_in(first, "/home/jan", Some("/home/jan"), asked)],
    );
    let before = CommandReport::default()
        .after(CommandMark::CommandStart, start)
        .after(CommandMark::CommandEnd(ExitStatus::Clean), asked);
    assert!(poll.folder_poll_rests(first, before));
    let started = before.after(CommandMark::CommandStart, asked + Duration::from_millis(1));
    assert!(!poll.folder_poll_rests(first, started));
    // A shell that prints a D mark after each prompt, as some prompts do, still started the
    // command after the probe.
    let ended_twice = started
        .after(
            CommandMark::CommandEnd(ExitStatus::Clean),
            asked + Duration::from_millis(2),
        )
        .after(
            CommandMark::CommandEnd(ExitStatus::Clean),
            asked + Duration::from_millis(3),
        );
    assert!(!poll.folder_poll_rests(first, ended_twice));
}

#[test]
fn a_round_moves_the_sidebar_to_the_focused_terminals_folder() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let changes = rounds(
        &arrangement,
        asked,
        &[(
            0,
            vec![
                idle_in(first, "/home/jan", None, asked),
                idle_in(second, "/srv", None, asked),
            ],
        )],
    );
    assert_eq!(changes[0].focused_folder, Some(PathBuf::from("/srv")));
}

/// What the fake probe answers for terminal `id`, whose shell's last mark was `A`, with
/// `command` in the foreground, asked at `asked`.
fn at_prompt(id: TerminalId, command: Option<&str>, asked: Instant) -> Probed {
    Probed {
        at_prompt: true,
        asked,
        ..probed(id, command)
    }
}

#[test]
fn the_rounds_rest_once_one_finds_every_shell_idle_at_its_prompt() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let rests = |probed: &[Probed]| after_round(&arrangement, probed).rests();
    assert!(rests(&[
        at_prompt(first, None, asked),
        at_prompt(second, None, asked)
    ]));
    assert!(!rests(&[
        at_prompt(first, None, asked),
        at_prompt(second, Some("vim"), asked)
    ]));
    // A shell that printed no mark, or whose last mark started a command, may run a command
    // without a word.
    assert!(!rests(&[
        at_prompt(first, None, asked),
        probed(second, None)
    ]));
}

#[test]
fn input_or_output_after_the_probe_asked_ends_the_rest() {
    let (arrangement, first, _) = two_started();
    let asked = Instant::now();
    let poll = after_round(&arrangement, &[at_prompt(first, None, asked)]);
    let before = asked.checked_sub(Duration::from_millis(1)).unwrap();
    // The prompt that the round found was output too.
    let poll = poll.after_input_or_output(before);
    assert!(poll.rests());
    let poll = poll.after_input_or_output(asked + Duration::from_millis(1));
    assert!(!poll.rests());
    // Input or output between the probe's question and the round keeps the rounds going.
    let (poll, _) = poll.take_round(
        &arrangement,
        &[at_prompt(first, None, asked)],
        None,
        true,
        at(asked, 0),
    );
    assert!(!poll.rests());
}

#[test]
fn a_notification_that_waits_for_the_next_round_keeps_the_rounds_going() {
    let (arrangement, first, _) = two_started();
    let start = Instant::now();
    let mut poll = StatusPoll::default();
    let mut arrangement = arrangement;
    let mut rests = Vec::new();
    // The command ends without a D mark, so its notification waits a round for one.
    for (seconds, command) in [(0, Some("make")), (60, None), (61, None)] {
        let round = at(start, seconds);
        let probed = at_prompt(first, command, round.now);
        let (next, changes) = poll.take_round(&arrangement, &[probed], None, true, round);
        poll = next;
        arrangement = changes.arrangement.unwrap_or(arrangement);
        rests.push(poll.rests());
    }
    assert_eq!(rests, [false, false, true]);
}
