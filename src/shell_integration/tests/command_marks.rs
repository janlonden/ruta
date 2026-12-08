use super::*;

use std::time::{Duration, Instant};

fn marks(reads: &[&[u8]]) -> Vec<CommandMark> {
    let mut sequences = Sequences::keeping(COMMAND_MARK_NUMBERS);
    reads
        .iter()
        .flat_map(|read| read.iter())
        .filter_map(|&byte| sequences.step(byte).and_then(command_mark))
        .collect()
}

#[test]
fn a_d_mark_with_a_nonzero_code_reports_a_failed_command() {
    assert_eq!(
        marks(&[b"\x1b]133;D;1\x07"]),
        [CommandMark::CommandEnd(ExitStatus::Failed(1))]
    );
}

#[test]
fn each_mark_is_reported_in_the_order_of_the_output() {
    assert_eq!(
        marks(&[b"\x1b]133;A\x07$ \x1b]133;B\x07false\r\n\x1b]133;C\x07\x1b]133;D;1\x07"]),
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
        marks(&[b"\x1b]133;D;0\x07"]),
        [CommandMark::CommandEnd(ExitStatus::Clean)]
    );
}

#[test]
fn a_d_mark_without_a_code_reports_an_unknown_exit_status() {
    assert_eq!(
        marks(&[b"\x1b]133;D\x07\x1b]133;D;\x07\x1b]133;D;aid=7\x07"]),
        [CommandMark::CommandEnd(ExitStatus::Unknown); 3]
    );
}

#[test]
fn options_after_a_mark_or_its_code_are_left_out() {
    assert_eq!(
        marks(&[b"\x1b]133;A;cl=m;aid=7\x07\x1b]133;D;130;aid=7\x07"]),
        [
            CommandMark::PromptStart,
            CommandMark::CommandEnd(ExitStatus::Failed(130)),
        ]
    );
}

#[test]
fn a_negative_code_from_powershell_reports_a_failed_command() {
    assert_eq!(
        marks(&[b"\x1b]133;D;-1073741510\x07"]),
        [CommandMark::CommandEnd(ExitStatus::Failed(-1_073_741_510))]
    );
}

#[test]
fn a_mark_ends_at_a_bell_or_at_a_string_terminator() {
    assert_eq!(
        marks(&[b"\x1b]133;D;2\x07\x1b]133;D;3\x1b\\"]),
        [
            CommandMark::CommandEnd(ExitStatus::Failed(2)),
            CommandMark::CommandEnd(ExitStatus::Failed(3)),
        ]
    );
}

#[test]
fn a_mark_split_across_two_reads_is_reported_wherever_the_split_falls() {
    let output: &[u8] = b"out\x1b]133;C\x07text\x1b]133;D;1\x1b\\$ ";
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            marks(&[first, second]),
            [
                CommandMark::CommandStart,
                CommandMark::CommandEnd(ExitStatus::Failed(1)),
            ],
            "split at {split}"
        );
    }
}

#[test]
fn a_mark_longer_than_the_scanner_keeps_reports_nothing_and_the_next_one_still_reports() {
    let long = format!("\x1b]133;D;1;{}\x07", "a".repeat(100_000));
    assert_eq!(
        marks(&[long.as_bytes(), b"\x1b]133;D;2\x07"]),
        [CommandMark::CommandEnd(ExitStatus::Failed(2))]
    );
}

#[test]
fn other_sequences_unknown_marks_and_plain_text_report_nothing() {
    assert_eq!(
        marks(&[
            b"\x1b]0;133;D;1\x07\x1b]133;E;ls\x07\x1b]133;Ax\x07\x1b]133;\x07",
            b"\x1b]1337;D;1\x07133;D;1 \x1b]7;file:///tmp\x07\x1b[1m",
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
