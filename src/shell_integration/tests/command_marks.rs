use super::*;

use std::time::{Duration, Instant};

/// The marks of complete OSC sequences, each given without its introducer and its end.
fn marks(sequences: &[&[u8]]) -> Vec<CommandMark> {
    sequences
        .iter()
        .filter_map(|&sequence| command_mark(Sequence::Whole(sequence)))
        .collect()
}

#[test]
fn each_kind_of_mark_is_reported() {
    assert_eq!(
        marks(&[b"133;A", b"133;B", b"133;C", b"133;D;1"]),
        [
            CommandMark::PromptStart,
            CommandMark::CommandLineStart,
            CommandMark::CommandStart,
            CommandMark::CommandEnd(ExitStatus::Failed(1)),
        ]
    );
}

#[test]
fn a_d_mark_with_code_0_reports_a_clean_exit() {
    assert_eq!(
        marks(&[b"133;D;0"]),
        [CommandMark::CommandEnd(ExitStatus::Clean)]
    );
}

#[test]
fn a_d_mark_without_a_code_reports_an_unknown_exit_status() {
    assert_eq!(
        marks(&[b"133;D", b"133;D;", b"133;D;aid=7"]),
        [CommandMark::CommandEnd(ExitStatus::Unknown); 3]
    );
}

#[test]
fn options_after_a_mark_or_its_code_are_left_out() {
    assert_eq!(
        marks(&[b"133;A;cl=m;aid=7", b"133;D;130;aid=7"]),
        [
            CommandMark::PromptStart,
            CommandMark::CommandEnd(ExitStatus::Failed(130)),
        ]
    );
}

#[test]
fn a_negative_code_from_powershell_reports_a_failed_command() {
    assert_eq!(
        marks(&[b"133;D;-1073741510"]),
        [CommandMark::CommandEnd(ExitStatus::Failed(-1_073_741_510))]
    );
}

#[test]
fn a_mark_that_the_framing_cut_reports_nothing() {
    let long = format!("133;D;1;{}", "a".repeat(100_000));
    assert_eq!(command_mark(Sequence::Cut(long.as_bytes())), None);
}

#[test]
fn other_sequences_and_unknown_marks_report_nothing() {
    assert_eq!(
        marks(&[
            b"0;133;D;1",
            b"133;E;ls",
            b"133;Ax",
            b"133;",
            b"1337;D;1",
            b"7;file:///tmp",
        ]),
        []
    );
}

fn report(marks: &[(CommandMark, u64)]) -> CommandReport {
    let start = Instant::now();
    marks
        .iter()
        .fold(CommandReport::default(), |report, &(mark, second)| {
            report.after(mark, start + Duration::from_secs(second))
        })
}

#[test]
fn a_terminal_without_marks_has_an_unknown_exit_status_and_no_command() {
    let report = CommandReport::default();
    assert_eq!(report.last_ended(), None);
    // No command runs, so a D mark that arrives first has no run time.
    let ended = report.after(CommandMark::CommandEnd(ExitStatus::Clean), Instant::now());
    assert_eq!(
        ended.last_ended().map(|command| command.run_time),
        Some(None)
    );
}

#[test]
fn a_command_runs_from_its_c_mark_to_its_d_mark_and_keeps_the_exit_status() {
    let running = report(&[(CommandMark::CommandStart, 2)]);
    assert_eq!(running.last_ended(), None);
    let ended = report(&[
        (CommandMark::CommandStart, 2),
        (CommandMark::CommandEnd(ExitStatus::Failed(1)), 9),
        (CommandMark::PromptStart, 9),
        (CommandMark::CommandLineStart, 9),
    ]);
    assert_eq!(
        ended
            .last_ended()
            .map(|command| (command.exit_status, command.run_time)),
        Some((ExitStatus::Failed(1), Some(Duration::from_secs(7))))
    );
}

#[test]
fn a_d_mark_without_a_c_mark_sets_the_exit_status_without_a_run_time() {
    let ended = report(&[
        (CommandMark::CommandStart, 1),
        (CommandMark::CommandEnd(ExitStatus::Failed(2)), 3),
        (CommandMark::CommandEnd(ExitStatus::Clean), 4),
    ]);
    // The second D mark ended no command that ran, so the C mark counts only for the first.
    assert_eq!(
        ended
            .last_ended()
            .map(|command| (command.exit_status, command.run_time)),
        Some((ExitStatus::Clean, None))
    );
}

#[test]
fn a_shell_waits_at_its_prompt_from_its_a_or_b_mark_until_its_next_c_or_d_mark() {
    assert!(!CommandReport::default().is_at_prompt());
    let prompt = [
        (CommandMark::CommandEnd(ExitStatus::Clean), 1),
        (CommandMark::PromptStart, 1),
    ];
    assert!(report(&prompt).is_at_prompt());
    assert!(report(&[prompt[1], (CommandMark::CommandLineStart, 1)]).is_at_prompt());
    assert!(!report(&[prompt[1], (CommandMark::CommandStart, 2)]).is_at_prompt());
    // A D mark without the A mark that follows it leaves the shell between a command and its
    // prompt.
    assert!(!report(&prompt[..1]).is_at_prompt());
}
