//! The tests of a round of the status poll, with what a fake process probe answers.

use std::time::{Duration, Instant};

use super::*;
use crate::config::NOTIFY_AFTER;
use crate::grid::{CellShape, GridSize};
use crate::process_probe::Foreground;
use crate::shell_integration::{CommandMark, CommandReport, ExitStatus};
use crate::status::{Ending, Mark};

/// Two started terminals side by side, the second one focused.
fn two_started() -> (Arrangement, TerminalId, TerminalId) {
    let arrangement = Arrangement::new(GridSize::new(24, 12).unwrap());
    let (arrangement, first) = arrangement.open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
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
        command_start: None,
        last_ended: None,
        reported_folder: None,
        at_prompt: false,
    }
}

/// The round `seconds` after `start`, with the default threshold of the ended mark.
fn at(start: Instant, seconds: u64) -> Round {
    Round {
        now: start + Duration::from_secs(seconds),
        notify_after: NOTIFY_AFTER,
    }
}

/// Takes a round of each of `rounds`, the seconds after `start` at which the probe asked and
/// the round ran, and what it found, in an active window that reads no session files, and
/// gives the changes of each.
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
            let (next, changes) =
                poll.clone()
                    .take_round(&arrangement, probed, round.now, None, true, round);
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
fn claude_code_that_a_minimize_took_before_any_round_still_starts() {
    // The user typed `claude` and Enter, then minimized the terminal within half a second.
    let (arrangement, first, _) = two_started();
    let minimized = arrangement.minimize(first, Some("claude")).unwrap();
    let changes = rounds(
        &minimized,
        Instant::now(),
        &[
            (0, vec![probed(first, Some("claude"))]),
            (1, vec![probed(first, Some("claude"))]),
        ],
    );
    let started: Vec<bool> = changes
        .iter()
        .map(|changes| changes.claude_code_started)
        .collect();
    assert_eq!(started, [true, false]);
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
        let round = at(Instant::now(), 0);
        poll.take_round(&arrangement, &probed, round.now, sessions, true, round)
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

/// What the fake probe answers for terminal `id`, whose shell waits at its prompt in `folder`
/// and reported `reported` last through shell integration.
fn idle_in(id: TerminalId, folder: &str, reported: Option<&str>) -> Probed {
    Probed {
        answer: Answer {
            folder: Some(folder.into()),
            ..Answer::default()
        },
        reported_folder: reported.map(PathBuf::from),
        at_prompt: true,
        ..probed(id, None)
    }
}

/// The poll after one round whose probe asked at `asked` and found `probed`.
fn after_round(arrangement: &Arrangement, probed: &[Probed], asked: Instant) -> StatusPoll {
    let round = at(asked, 0);
    StatusPoll::default()
        .take_round(arrangement, probed, asked, None, true, round)
        .0
}

#[test]
fn the_folder_poll_rests_for_a_shell_that_is_idle_in_the_folder_it_reported() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let poll = after_round(
        &arrangement,
        &[
            idle_in(first, "/home/jan", Some("/home/jan")),
            idle_in(second, "/home/jan", None),
        ],
        asked,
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
        ..probed(first, Some("vim"))
    };
    // A shell that replaced itself with one that reports nothing, or a report of a remote
    // shell, leaves the reported folder behind.
    let elsewhere = idle_in(second, "/tmp", Some("/home/jan"));
    let poll = after_round(&arrangement, &[running, elsewhere], asked);
    let report = CommandReport::default();
    assert!(!poll.folder_poll_rests(first, report));
    assert!(!poll.folder_poll_rests(second, report));
}

#[test]
fn the_folder_poll_runs_for_a_shell_that_reports_its_folder_without_marks() {
    let (arrangement, first, _) = two_started();
    let asked = Instant::now();
    // nu's prompt prints OSC 7 and no OSC 133 mark, so nothing tells when a command starts.
    let unmarked = Probed {
        at_prompt: false,
        ..idle_in(first, "/home/jan", Some("/home/jan"))
    };
    let poll = after_round(&arrangement, &[unmarked], asked);
    assert!(!poll.folder_poll_rests(first, CommandReport::default()));
}

#[test]
fn a_command_that_starts_after_the_probe_asked_ends_the_rest_until_the_next_round() {
    let (arrangement, first, _) = two_started();
    let start = Instant::now();
    let asked = start + Duration::from_secs(1);
    let poll = after_round(
        &arrangement,
        &[idle_in(first, "/home/jan", Some("/home/jan"))],
        asked,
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
                idle_in(first, "/home/jan", None),
                idle_in(second, "/srv", None),
            ],
        )],
    );
    assert_eq!(changes[0].focused_folder, Some(PathBuf::from("/srv")));
}

/// What the fake probe answers for terminal `id`, whose shell's last mark was `A`, with
/// `command` in the foreground.
fn at_prompt(id: TerminalId, command: Option<&str>) -> Probed {
    Probed {
        at_prompt: true,
        ..probed(id, command)
    }
}

#[test]
fn the_rounds_rest_once_one_finds_every_shell_idle_at_its_prompt() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let rests = |probed: &[Probed]| after_round(&arrangement, probed, asked).rests();
    assert!(rests(&[at_prompt(first, None), at_prompt(second, None)]));
    assert!(!rests(&[
        at_prompt(first, None),
        at_prompt(second, Some("vim"))
    ]));
    // A shell that printed no mark, or whose last mark started a command, may run a command
    // without a word.
    assert!(!rests(&[at_prompt(first, None), probed(second, None)]));
}

#[test]
fn input_or_output_after_the_probe_asked_ends_the_rest() {
    let (arrangement, first, _) = two_started();
    let asked = Instant::now();
    let poll = after_round(&arrangement, &[at_prompt(first, None)], asked);
    let before = asked.checked_sub(Duration::from_millis(1)).unwrap();
    // The prompt that the round found was output too.
    let poll = poll.after_input_or_output(before);
    assert!(poll.rests());
    let poll = poll.after_input_or_output(asked + Duration::from_millis(1));
    assert!(!poll.rests());
    // Input or output between the probe's question and the round keeps the rounds going.
    let (poll, _) = poll.take_round(
        &arrangement,
        &[at_prompt(first, None)],
        asked,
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
        let probed = at_prompt(first, command);
        let (next, changes) =
            poll.take_round(&arrangement, &[probed], round.now, None, true, round);
        poll = next;
        arrangement = changes.arrangement.unwrap_or(arrangement);
        rests.push(poll.rests());
    }
    assert_eq!(rests, [false, false, true]);
}

/// The wait of the polls after one round that found `probed`, with the status round due after
/// `until_round` and a folder interval of 100 ms.
fn wait_after(arrangement: &Arrangement, probed: &[Probed], until_round: Duration) -> Wait {
    let focused = arrangement.focused().unwrap();
    let report = CommandReport::default().after(CommandMark::PromptStart, Instant::now());
    after_round(arrangement, probed, Instant::now()).wait(
        Some((focused, report)),
        until_round,
        Duration::from_millis(100),
    )
}

/// What the fake probe answers for terminal `id`, whose shell waits at its prompt in the
/// folder it reported.
fn resting(id: TerminalId) -> Probed {
    idle_in(id, "/home/jan", Some("/home/jan"))
}

#[test]
fn while_both_polls_rest_only_a_wake_ends_the_wait() {
    let (arrangement, first, second) = two_started();
    let wait = wait_after(
        &arrangement,
        &[resting(first), resting(second)],
        Duration::from_millis(300),
    );
    assert_eq!(wait, Wait::Wake);
}

#[test]
fn while_only_the_folder_poll_rests_a_wake_or_the_status_round_ends_the_wait() {
    let (arrangement, first, second) = two_started();
    let wait = wait_after(
        &arrangement,
        &[probed(first, Some("vim")), resting(second)],
        Duration::from_millis(300),
    );
    assert_eq!(wait, Wait::WakeOrTimer(Duration::from_millis(300)));
}

#[test]
fn while_the_folder_poll_runs_it_ticks_each_folder_interval_until_the_status_round() {
    let (arrangement, first, second) = two_started();
    let running = [probed(first, Some("vim")), probed(second, None)];
    let wait = |probed: &[Probed], until_round| wait_after(&arrangement, probed, until_round);
    assert_eq!(
        wait(&running, Duration::from_millis(300)),
        Wait::Timer(Duration::from_millis(100))
    );
    assert_eq!(
        wait(&running, Duration::from_millis(30)),
        Wait::Timer(Duration::from_millis(30))
    );
    // While the status rounds rest, the folder poll ticks on past the round's time.
    let at_prompts = [at_prompt(first, None), at_prompt(second, None)];
    assert_eq!(
        wait(&at_prompts, Duration::ZERO),
        Wait::Timer(Duration::from_millis(100))
    );
}

#[test]
fn a_status_round_is_due_once_its_time_has_come_unless_the_rounds_rest() {
    let (arrangement, first, second) = two_started();
    let asked = Instant::now();
    let running = after_round(&arrangement, &[probed(first, Some("vim"))], asked);
    assert!(!running.is_round_due(Duration::from_millis(1)));
    assert!(running.is_round_due(Duration::ZERO));
    let resting = after_round(
        &arrangement,
        &[at_prompt(first, None), at_prompt(second, None)],
        asked,
    );
    assert!(!resting.is_round_due(Duration::ZERO));
}

#[test]
fn a_round_rests_only_when_no_input_or_output_arrived_since_the_round_before_it_asked() {
    let (arrangement, first, _) = two_started();
    let start = Instant::now();
    let seconds = |seconds: u64| start + Duration::from_secs(seconds);
    let take = |poll: StatusPoll, asked: Instant| {
        poll.take_round(
            &arrangement,
            &[at_prompt(first, None)],
            asked,
            None,
            true,
            at(start, 0),
        )
        .0
    };
    let poll = take(StatusPoll::default(), seconds(0));
    assert!(poll.rests());
    // A key after a long rest: the round that it starts may ask before the shell has read it.
    let poll = take(poll.after_input_or_output(seconds(60)), seconds(61));
    assert!(!poll.rests());
    let poll = take(poll, seconds(62));
    assert!(poll.rests());
}
