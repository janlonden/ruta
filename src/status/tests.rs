//! Tests of a terminal's title and mark.

use std::time::{Duration, Instant};

use super::*;
use crate::config::NOTIFY_AFTER;
use crate::shell_integration::{EndedCommand, ExitStatus};

/// A poll that finds only the command in the foreground, as from a shell that prints no
/// OSC 133 marks, in a terminal without the focus.
trait Update {
    fn update(&self, command: Option<&str>) -> Option<Status>;
}

impl Update for Status {
    fn update(&self, command: Option<&str>) -> Option<Status> {
        let round = Round {
            now: Instant::now(),
            notify_after: NOTIFY_AFTER,
        };
        self.poll(found(command, None), Place::InActiveWindow, round)
    }
}

#[test]
fn an_idle_terminal_is_titled_with_the_shells_name() {
    let status = Status::new("zsh");
    assert_eq!(status.title(), "zsh");
    assert_eq!(status.mark(), Mark::Idle);
}

#[test]
fn a_running_terminal_is_titled_with_the_command_in_the_foreground() {
    let status = Status::new("zsh");
    let status = status.update(Some("node")).unwrap();
    assert_eq!(status.title(), "node");
    assert_eq!(status.mark(), Mark::Running);

    assert_eq!(status.update(Some("node")), None);
    let status = status.update(None).unwrap();
    assert_eq!(status.title(), "zsh");
    assert_eq!(status.mark(), Mark::Idle);
}

#[test]
fn a_rename_overrides_the_title_until_it_is_cleared() {
    let status = Status::new("zsh");
    let status = status.rename("api server");
    let status = status.update(Some("node")).unwrap();
    assert_eq!(status.title(), "api server");
    assert_eq!(status.mark(), Mark::Running);
    assert_eq!(status.name(), Some("api server"));

    let status = status.rename("  ");
    assert_eq!(status.title(), "node");
    assert_eq!(status.name(), None);
}

#[test]
fn a_title_the_program_sets_wins_over_the_command_and_a_rename_wins_over_it() {
    let status = Status::new("zsh").update(Some("vim")).unwrap();
    let status = status.set_program_title(Some("notes.md")).unwrap();
    assert_eq!(status.title(), "notes.md");
    assert_eq!(status.mark(), Mark::Running);

    let status = status.rename("docs");
    assert_eq!(status.title(), "docs");
    let status = status.rename("");
    assert_eq!(status.title(), "notes.md");
}

#[test]
fn a_reset_or_an_empty_title_from_the_program_brings_back_the_command() {
    let status = Status::new("zsh").update(Some("ssh")).unwrap();
    let titled = status.set_program_title(Some("user@host")).unwrap();
    assert_eq!(titled.set_program_title(None).unwrap().title(), "ssh");
    assert_eq!(titled.set_program_title(Some("")).unwrap().title(), "ssh");
}

#[test]
fn the_same_title_from_the_program_again_changes_nothing() {
    let titled = Status::new("zsh")
        .set_program_title(Some("user@host"))
        .unwrap();
    assert_eq!(titled.set_program_title(Some("user@host")), None);
    assert_eq!(titled.set_program_title(Some("user@host\x07")), None);
    assert_eq!(Status::new("zsh").set_program_title(None), None);
}

#[test]
fn a_title_from_the_program_loses_its_control_characters_and_stops_at_200_characters() {
    let status = Status::new("zsh");
    let titled = status
        .set_program_title(Some("a\tb\x1b[31mc\u{7f}d\ne"))
        .unwrap();
    assert_eq!(titled.title(), "ab[31mcde");
    let long = "é".repeat(250);
    let titled = status.set_program_title(Some(&long)).unwrap();
    assert_eq!(titled.title(), "é".repeat(200));
    let titled = titled.set_program_title(Some("\x07\x1b")).unwrap();
    assert_eq!(titled.title(), "zsh");
}

#[test]
fn a_rename_drops_the_spaces_around_it() {
    let status = Status::new("zsh");
    let status = status.rename("  logs ");
    assert_eq!(status.title(), "logs");
}

#[test]
fn a_command_that_ends_while_minimized_gets_the_ended_mark_until_restored() {
    let status = Status::new("zsh");
    let status = status.update(Some("bun")).unwrap();
    let status = status.minimize();
    assert_eq!(status.mark(), Mark::Running);

    let status = status.update(None).unwrap();
    assert_eq!(status.mark(), Mark::Ended(Ending::Finished));
    // The title keeps naming the command that ended, so the Shelf says what stopped.
    assert_eq!(status.title(), "bun");

    let status = status.restore();
    assert_eq!(status.mark(), Mark::Idle);
    assert_eq!(status.title(), "zsh");
}

#[test]
fn a_command_that_ends_in_the_grid_gets_no_ended_mark() {
    let status = Status::new("zsh");
    let status = status.update(Some("bun")).unwrap();
    let status = status.update(None).unwrap();
    let status = status.minimize();
    assert_eq!(status.mark(), Mark::Idle);
}

#[test]
fn a_command_that_starts_and_ends_while_minimized_gets_the_ended_mark() {
    // A command typed just before minimizing may show up only at the next update.
    let status = Status::new("zsh");
    let status = status.minimize();
    let status = status.update(Some("make")).unwrap();
    let status = status.update(None).unwrap();
    assert_eq!(status.mark(), Mark::Ended(Ending::Finished));
    assert_eq!(status.title(), "make");
}

#[test]
fn minimizing_takes_the_command_that_started_after_the_last_poll() {
    let status = Status::new("zsh").minimize_with(Some("vim"));
    assert_eq!(status.title(), "vim");
    assert_eq!(status.mark(), Mark::Running);
    let status = status.update(None).unwrap();
    assert_eq!(status.mark(), Mark::Ended(Ending::Finished));
}

#[test]
fn minimizing_with_the_command_the_last_poll_saw_keeps_the_status_otherwise() {
    let status = Status::new("zsh").update(Some("vim")).unwrap();
    assert_eq!(status.minimize_with(Some("vim")), status.minimize());
}

/// The status after a bell at `place`, which gives the terminal the attention mark.
fn rung(status: &Status, place: Place) -> Status {
    status.ring(place).unwrap().status
}

#[test]
fn a_bell_in_another_terminal_of_the_active_window_gives_the_mark_and_posts_nothing() {
    let bell = Status::new("zsh").ring(Place::InActiveWindow).unwrap();
    assert!(!bell.notifies);
    assert_eq!(bell.status.mark(), Mark::Attention);
    assert!(bell.status.has_attention());

    let status = bell.status.see().unwrap();
    assert_eq!(status.mark(), Mark::Idle);
    assert!(!status.has_attention());
    assert_eq!(status.see(), None);
}

#[test]
fn a_bell_in_a_window_that_isnt_active_gives_the_mark_and_posts_a_notification() {
    let bell = Status::new("zsh").ring(Place::InInactiveWindow).unwrap();
    assert!(bell.notifies);
    assert_eq!(bell.status.mark(), Mark::Attention);
}

#[test]
fn a_bell_in_the_focused_terminal_of_the_active_window_gives_no_mark() {
    let status = Status::new("zsh");
    assert_eq!(status.ring(Place::Focused), None);
}

#[test]
fn a_second_bell_while_the_attention_mark_is_on_changes_nothing() {
    let status = rung(&Status::new("zsh"), Place::InInactiveWindow);
    assert_eq!(status.ring(Place::InInactiveWindow), None);
    assert_eq!(status.ring(Place::InActiveWindow), None);
    assert_eq!(status.ring(Place::Focused), None);
}

#[test]
fn the_mark_is_the_first_of_ended_attention_running_and_idle() {
    let running = Status::new("zsh").update(Some("claude")).unwrap();
    assert_eq!(running.mark(), Mark::Running);

    let waiting = rung(&running, Place::InActiveWindow);
    assert_eq!(waiting.mark(), Mark::Attention);

    let ended = waiting.minimize().update(None).unwrap();
    assert_eq!(ended.mark(), Mark::Ended(Ending::Finished));

    let restored = ended.restore();
    assert_eq!(restored.mark(), Mark::Attention);
    assert_eq!(restored.see().unwrap().mark(), Mark::Idle);
}

#[test]
fn a_bell_in_a_minimized_terminal_keeps_the_mark_until_it_is_restored_and_seen() {
    let status = rung(&Status::new("zsh").minimize(), Place::InActiveWindow);
    assert_eq!(status.mark(), Mark::Attention);

    let status = status.update(Some("make")).unwrap();
    assert_eq!(status.mark(), Mark::Attention);
    let status = status.restore();
    assert_eq!(status.mark(), Mark::Attention);

    assert_eq!(status.see().unwrap().mark(), Mark::Running);
}

/// The instants of a test's rounds of the poll, counted in seconds from its start.
struct Clock(Instant);

impl Clock {
    fn new() -> Clock {
        Clock(Instant::now())
    }

    fn at(&self, seconds: f32) -> Instant {
        self.0 + Duration::from_secs_f32(seconds)
    }

    /// A round at `seconds` with the default threshold.
    fn round(&self, seconds: f32) -> Round {
        self.round_with(seconds, NOTIFY_AFTER)
    }

    fn round_with(&self, seconds: f32, notify_after: Duration) -> Round {
        Round {
            now: self.at(seconds),
            notify_after,
        }
    }

    /// A `D` mark with `exit_status` that arrived at `seconds`, after a `C` mark that arrived
    /// at `started`, if any.
    fn reported(
        &self,
        started: Option<f32>,
        seconds: f32,
        exit_status: ExitStatus,
    ) -> EndedCommand {
        EndedCommand {
            at: self.at(seconds),
            run_time: started.map(|started| Duration::from_secs_f32(seconds - started)),
            exit_status,
        }
    }
}

/// What a round found: the command in the foreground and the last `D` mark.
fn found(command: Option<&str>, last_ended: Option<EndedCommand>) -> Found<'_> {
    Found {
        command,
        command_start: None,
        last_ended,
    }
}

/// The status after `round` finds `found` in a terminal at `place`, also when nothing
/// changed.
fn polled(status: &Status, found: Found, place: Place, round: Round) -> Status {
    status
        .poll(found, place, round)
        .unwrap_or_else(|| status.clone())
}

/// The status of a terminal at `place` after `command` ran from 0 seconds to `seconds` and
/// its shell reported `exit_status` with `C` and `D` marks.
fn after_command(
    status: &Status,
    command: &str,
    seconds: f32,
    exit_status: ExitStatus,
    place: Place,
    clock: &Clock,
) -> Status {
    let running = polled(status, found(Some(command), None), place, clock.round(0.));
    let report = clock.reported(Some(0.), seconds, exit_status);
    polled(
        &running,
        found(None, Some(report)),
        place,
        clock.round(seconds),
    )
}

#[test]
fn a_command_that_ran_the_threshold_ends_in_the_grid_with_the_mark_and_a_notification() {
    let clock = Clock::new();
    let status = Status::new("zsh");
    let failed = after_command(
        &status,
        "cargo",
        10.,
        ExitStatus::Failed(101),
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(failed.mark(), Mark::Ended(Ending::Failed));
    // The title names the command that ended while the mark is on.
    assert_eq!(failed.title(), "cargo");
    let notification = failed.ended_notification().unwrap();
    assert_eq!(notification.title, "cargo");
    assert_eq!(notification.body, "Failed with exit code 101");

    let clean = after_command(
        &status,
        "make",
        12.,
        ExitStatus::Clean,
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(clean.mark(), Mark::Ended(Ending::Finished));
    assert_eq!(clean.ended_notification().unwrap().body, "Finished");
}

#[test]
fn a_command_shorter_than_the_threshold_ends_in_the_grid_without_a_mark() {
    let clock = Clock::new();
    let status = after_command(
        &Status::new("zsh"),
        "make",
        9.,
        ExitStatus::Failed(2),
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(status.mark(), Mark::Idle);
    assert_eq!(status.title(), "zsh");
    assert_eq!(status.ended_notification(), None);
}

#[test]
fn a_long_command_in_the_focused_terminal_of_the_active_window_gets_no_mark() {
    let clock = Clock::new();
    let status = after_command(
        &Status::new("zsh"),
        "make",
        60.,
        ExitStatus::Failed(2),
        Place::Focused,
        &clock,
    );
    assert_eq!(status.mark(), Mark::Idle);
    assert_eq!(status.ended_notification(), None);
}

#[test]
fn a_long_command_in_the_focused_terminal_of_a_window_that_isnt_active_gets_the_mark() {
    let clock = Clock::new();
    let status = after_command(
        &Status::new("zsh"),
        "make",
        60.,
        ExitStatus::Clean,
        Place::InInactiveWindow,
        &clock,
    );
    assert_eq!(status.mark(), Mark::Ended(Ending::Finished));
    assert!(status.ended_notification().is_some());
}

#[test]
fn a_minimized_terminal_gets_the_mark_for_every_command_and_notifies_for_a_long_one() {
    let clock = Clock::new();
    let minimized = Status::new("zsh").minimize();
    let short = after_command(
        &minimized,
        "ls",
        1.,
        ExitStatus::Failed(1),
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(short.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(short.ended_notification(), None);

    let long = after_command(
        &minimized,
        "make",
        10.,
        ExitStatus::Clean,
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(long.mark(), Mark::Ended(Ending::Finished));
    assert!(long.ended_notification().is_some());
}

#[test]
fn a_threshold_of_0_gives_no_mark_in_the_grid_and_no_notification() {
    let clock = Clock::new();
    let after = |status: &Status| {
        let running = polled(
            status,
            found(Some("make"), None),
            Place::InActiveWindow,
            clock.round_with(0., Duration::ZERO),
        );
        let report = clock.reported(Some(0.), 600., ExitStatus::Failed(2));
        polled(
            &running,
            found(None, Some(report)),
            Place::InActiveWindow,
            clock.round_with(600., Duration::ZERO),
        )
    };
    let in_grid = after(&Status::new("zsh"));
    assert_eq!(in_grid.mark(), Mark::Idle);

    let minimized = after(&Status::new("zsh").minimize());
    assert_eq!(minimized.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(minimized.ended_notification(), None);
}

#[test]
fn without_marks_the_run_time_counts_between_the_polls_and_the_exit_status_is_unknown() {
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let status = Status::new("sh");
    let running = polled(&status, found(Some("sleep"), None), place, clock.round(0.));
    let still = polled(&running, found(Some("sleep"), None), place, clock.round(5.));
    let ended = polled(&still, found(None, None), place, clock.round(10.));
    assert_eq!(ended.mark(), Mark::Ended(Ending::Finished));
    // The notification waits one round for a D mark.
    assert_eq!(ended.ended_notification(), None);
    let next = polled(&ended, found(None, None), place, clock.round(10.5));
    assert_eq!(next.ended_notification().unwrap().body, "Finished");
    assert_eq!(next.poll(found(None, None), place, clock.round(11.)), None);

    let short = polled(&running, found(None, None), place, clock.round(9.5));
    assert_eq!(short.mark(), Mark::Idle);
}

#[test]
fn a_d_mark_that_arrives_after_the_poll_saw_the_command_end_gives_its_exit_status() {
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let running = polled(
        &Status::new("zsh"),
        found(Some("make"), None),
        place,
        clock.round(0.),
    );
    let ended = polled(&running, found(None, None), place, clock.round(20.));
    assert_eq!(ended.mark(), Mark::Ended(Ending::Finished));
    assert_eq!(ended.ended_notification(), None);

    let report = clock.reported(Some(0.1), 20.1, ExitStatus::Failed(2));
    let reported = polled(&ended, found(None, Some(report)), place, clock.round(20.5));
    assert_eq!(reported.mark(), Mark::Ended(Ending::Failed));
    let notification = reported.ended_notification().unwrap();
    assert_eq!(notification.body, "Failed with exit code 2");

    // The same report at the next poll changes nothing.
    assert_eq!(
        reported.poll(found(None, Some(report)), place, clock.round(21.)),
        None
    );
}

#[test]
fn a_d_mark_that_arrives_while_a_command_runs_doesnt_end_it() {
    // A shell inside ssh prints its own marks, and the terminal runs ssh the whole time.
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let ssh = polled(
        &Status::new("zsh"),
        found(Some("ssh"), None),
        place,
        clock.round(0.),
    );
    let remote = clock.reported(Some(5.), 20., ExitStatus::Failed(1));
    let still = polled(
        &ssh,
        found(Some("ssh"), Some(remote)),
        place,
        clock.round(20.),
    );
    assert_eq!(still.mark(), Mark::Running);

    // The local shell's mark at ssh's end carries ssh's exit code.
    let local = clock.reported(Some(0.), 30., ExitStatus::Clean);
    let ended = polled(&still, found(None, Some(local)), place, clock.round(30.));
    assert_eq!(ended.mark(), Mark::Ended(Ending::Finished));
    assert_eq!(ended.title(), "ssh");
}

#[test]
fn ssh_that_ends_before_its_local_d_mark_arrives_gets_the_local_exit_status() {
    // The remote shell prints a D mark after the last round that saw ssh running, and the
    // user types `exit` within one round. The round that sees ssh gone finds the remote D
    // mark, and the local shell's D mark arrives after it. The remote D mark cleared the
    // local shell's C mark, so the local D mark has no run time. The local shell's C mark of
    // ssh, if it printed one, changes nothing.
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    for command_start in [None, Some(clock.at(0.))] {
        let ssh = polled(
            &Status::new("zsh"),
            Found {
                command_start,
                ..found(Some("ssh"), None)
            },
            place,
            clock.round(0.),
        );
        let remote = clock.reported(Some(5.), 20., ExitStatus::Failed(1));
        let gone = polled(&ssh, found(None, Some(remote)), place, clock.round(20.3));
        let local = clock.reported(None, 20.4, ExitStatus::Clean);
        let ended = polled(&gone, found(None, Some(local)), place, clock.round(20.8));
        assert_eq!(ended.mark(), Mark::Ended(Ending::Finished));
        assert_eq!(ended.title(), "ssh");
        assert_eq!(ended.ended_notification().unwrap().body, "Finished");
    }
}

#[test]
fn a_command_whose_c_mark_arrives_within_one_round_after_the_poll_saw_it_keeps_its_exit_status() {
    // The round that first saw the command ran a few ms before the shell's C mark reached
    // the window. A C mark later than one round after it comes from a shell inside the
    // command.
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let after_c_mark_at = |started: f32| {
        let sleep = polled(
            &Status::new("bash"),
            found(Some("sleep"), None),
            place,
            clock.round(0.),
        );
        let report = clock.reported(Some(started), 29.9, ExitStatus::Failed(1));
        let ended = polled(&sleep, found(None, Some(report)), place, clock.round(30.));
        polled(&ended, found(None, Some(report)), place, clock.round(30.5))
    };
    let raced = after_c_mark_at(0.014);
    assert_eq!(raced.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(
        raced.ended_notification().unwrap().body,
        "Failed with exit code 1"
    );

    let inside = after_c_mark_at(0.6);
    assert_eq!(inside.mark(), Mark::Ended(Ending::Finished));
}

#[test]
fn a_command_that_the_poll_first_sees_right_after_another_gets_the_exit_status_of_its_d_mark() {
    // The user typed `npm test` while `make` ran, and the shell started it within one round
    // of the end of `make`, so no round saw the shell idle between the two.
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let make = polled(
        &Status::new("zsh"),
        found(Some("make"), None),
        place,
        clock.round(0.),
    );
    let make_ended = clock.reported(Some(-1.), 0.2, ExitStatus::Clean);
    let npm = polled(
        &make,
        found(Some("npm"), Some(make_ended)),
        place,
        clock.round(0.5),
    );
    let npm_ended = clock.reported(Some(0.3), 29.9, ExitStatus::Failed(1));
    let ended = polled(&npm, found(None, Some(npm_ended)), place, clock.round(30.));
    assert_eq!(ended.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(
        ended.ended_notification().unwrap().body,
        "Failed with exit code 1"
    );
}

#[test]
fn ssh_that_ends_after_a_remote_c_mark_without_its_d_mark_gets_the_local_exit_status() {
    // The connection drops while a remote command runs, or the user types `exit` and the
    // remote shell prints a C mark and no D mark. The local shell's D mark then measures its
    // run time from the remote C mark.
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let after_ssh = |command_start| {
        let ssh = polled(
            &Status::new("zsh"),
            Found {
                command_start,
                ..found(Some("ssh"), None)
            },
            place,
            clock.round(0.1),
        );
        let remote = clock.reported(Some(5.), 6., ExitStatus::Clean);
        let still = polled(
            &ssh,
            found(Some("ssh"), Some(remote)),
            place,
            clock.round(6.5),
        );
        let local = clock.reported(Some(10.), 20.2, ExitStatus::Failed(255));
        let gone = polled(&still, found(None, Some(local)), place, clock.round(20.3));
        polled(&gone, found(None, Some(local)), place, clock.round(20.8))
    };
    let ended = after_ssh(Some(clock.at(0.)));
    assert_eq!(ended.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(
        ended.ended_notification().unwrap().body,
        "Failed with exit code 255"
    );

    // Behind a local shell that prints no marks, a remote shell's D mark counts for nothing.
    let unmarked = after_ssh(None);
    assert_eq!(unmarked.mark(), Mark::Ended(Ending::Finished));
    assert_eq!(unmarked.ended_notification().unwrap().body, "Finished");
}

#[test]
fn a_d_mark_without_a_command_that_ran_changes_no_mark() {
    // Some prompts print a D mark at every prompt, also after an empty line.
    let clock = Clock::new();
    let minimized = Status::new("zsh").minimize();
    let report = clock.reported(None, 3., ExitStatus::Failed(1));
    let status = polled(
        &minimized,
        found(None, Some(report)),
        Place::InActiveWindow,
        clock.round(3.),
    );
    assert_eq!(status.mark(), Mark::Idle);
}

#[test]
fn a_command_between_two_polls_that_its_shell_reported_marks_a_minimized_terminal() {
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let report = clock.reported(Some(0.1), 0.2, ExitStatus::Failed(1));
    let minimized = polled(
        &Status::new("zsh").minimize(),
        found(None, Some(report)),
        place,
        clock.round(0.5),
    );
    assert_eq!(minimized.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(minimized.ended_notification(), None);

    let in_grid = polled(
        &Status::new("zsh"),
        found(None, Some(report)),
        place,
        clock.round(0.5),
    );
    assert_eq!(in_grid.mark(), Mark::Idle);
}

#[test]
fn the_ended_mark_clears_when_the_terminal_is_seen_and_when_a_new_command_starts() {
    let clock = Clock::new();
    let place = Place::InActiveWindow;
    let ended = after_command(
        &Status::new("zsh"),
        "make",
        30.,
        ExitStatus::Failed(2),
        place,
        &clock,
    );
    let seen = ended.see().unwrap();
    assert_eq!(seen.mark(), Mark::Idle);
    assert_eq!(seen.ended_notification(), None);
    assert_eq!(seen.title(), "zsh");

    let started = polled(&ended, found(Some("vim"), None), place, clock.round(31.));
    assert_eq!(started.mark(), Mark::Running);
    assert_eq!(started.ended_notification(), None);
}

#[test]
fn the_notification_takes_the_title_the_terminal_showed_while_the_command_ran() {
    let clock = Clock::new();
    let status = Status::new("zsh").rename("api");
    let ended = after_command(
        &status,
        "node",
        30.,
        ExitStatus::Failed(1),
        Place::InInactiveWindow,
        &clock,
    );
    assert_eq!(ended.ended_notification().unwrap().title, "api");
}

#[test]
fn the_notification_keeps_the_title_of_the_run_when_the_shell_sets_its_prompt_title() {
    // fish titles the terminal "make ~/p" while make runs and "~/p" at its prompt, which it
    // prints before the round that sees make end.
    let clock = Clock::new();
    let place = Place::InInactiveWindow;
    let titled = Status::new("fish")
        .set_program_title(Some("make ~/p"))
        .unwrap();
    let make = polled(&titled, found(Some("make"), None), place, clock.round(0.));
    let prompt = make.set_program_title(Some("~/p")).unwrap();
    let report = clock.reported(Some(0.), 29.9, ExitStatus::Failed(2));
    let ended = polled(&prompt, found(None, Some(report)), place, clock.round(30.));
    assert_eq!(ended.ended_notification().unwrap().title, "make ~/p");
}

#[test]
fn the_ended_mark_titles_the_terminal_with_its_command_before_the_programs_title() {
    // fish sets the title "~/p" at its prompt, and a rename still wins over the command.
    let clock = Clock::new();
    let place = Place::InInactiveWindow;
    let titled = Status::new("fish").set_program_title(Some("~/p")).unwrap();
    let ended = after_command(&titled, "make", 30., ExitStatus::Failed(2), place, &clock);
    assert_eq!(ended.title(), "make");
    assert_eq!(ended.rename("build").title(), "build");
    assert_eq!(ended.see().unwrap().title(), "~/p");

    // A command that only its shell's marks reported has no name.
    let report = clock.reported(Some(0.1), 0.2, ExitStatus::Failed(1));
    let reported = polled(
        &titled.minimize(),
        found(None, Some(report)),
        place,
        clock.round(0.5),
    );
    assert_eq!(reported.mark(), Mark::Ended(Ending::Failed));
    assert_eq!(reported.title(), "~/p");
}

#[test]
fn the_notification_takes_a_title_the_program_set_while_it_ran() {
    let clock = Clock::new();
    let place = Place::InInactiveWindow;
    let vim = polled(
        &Status::new("zsh"),
        found(Some("vim"), None),
        place,
        clock.round(0.),
    );
    let titled = vim.set_program_title(Some("notes.md")).unwrap();
    let still = polled(&titled, found(Some("vim"), None), place, clock.round(5.));
    let ended = polled(&still, found(None, None), place, clock.round(30.));
    let next = polled(&ended, found(None, None), place, clock.round(30.5));
    assert_eq!(next.ended_notification().unwrap().title, "notes.md");
}

#[test]
fn the_ended_mark_of_a_failed_command_outranks_attention_too() {
    let clock = Clock::new();
    let waiting = rung(&Status::new("zsh"), Place::InActiveWindow);
    let ended = after_command(
        &waiting,
        "make",
        30.,
        ExitStatus::Failed(2),
        Place::InActiveWindow,
        &clock,
    );
    assert_eq!(ended.mark(), Mark::Ended(Ending::Failed));
    let seen = ended.see().unwrap();
    assert_eq!(seen.mark(), Mark::Idle);
    assert!(!seen.has_attention());
}
