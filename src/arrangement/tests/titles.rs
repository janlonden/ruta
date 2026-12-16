//! Tests of each terminal's title and mark in the arrangement, and of what a change asks of
//! the window.

use std::time::{Duration, Instant};

use super::*;
use crate::arrangement::titles::Effects;
use crate::config::NOTIFY_AFTER;
use crate::grid::Direction;
use crate::shell_integration::{EndedCommand, ExitStatus};
use crate::status::{EndedNotification, Ending, Found, Mark, Round};

/// Two started terminals side by side, the second one focused.
fn two_started() -> (Arrangement, TerminalId, TerminalId) {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement
        .started(first, "zsh", None)
        .unwrap()
        .started(second, "zsh", None)
        .unwrap();
    (arrangement, first, second)
}

fn title(arrangement: &Arrangement, id: TerminalId) -> &str {
    arrangement.status(id).unwrap().title()
}

#[test]
fn a_terminal_has_no_title_until_its_shell_starts() {
    let (arrangement, id) = arrangement().open(CellShape::SQUARE).unwrap();
    assert_eq!(arrangement.status(id), None);
    let started = arrangement.started(id, "zsh", Some("api")).unwrap();
    assert_eq!(title(&started, id), "api");
    assert_eq!(arrangement.started(TerminalId(9), "zsh", None), None);
}

#[test]
fn a_terminal_that_starts_in_the_minimized_bar_gets_the_ended_mark_when_its_command_ends() {
    let (arrangement, first) = arrangement().open(CellShape::SQUARE).unwrap();
    let (arrangement, second) = arrangement.open(CellShape::SQUARE).unwrap();
    let minimized = arrangement.minimize(second, None).unwrap();
    let started = minimized
        .started(first, "zsh", None)
        .unwrap()
        .started(second, "zsh", None)
        .unwrap();
    let running =
        poll_commands(&started, &[(first, Some("sleep")), (second, Some("sleep"))]).unwrap();
    let ended = poll_commands(&running, &[(first, None), (second, None)]).unwrap();
    assert_eq!(ended.status(first).unwrap().mark(), Mark::Idle);
    assert_eq!(
        ended.status(second).unwrap().mark(),
        Mark::Ended(Ending::Finished)
    );
}

#[test]
fn minimizing_takes_the_command_typed_after_the_last_poll() {
    let (arrangement, _, second) = two_started();
    let minimized = arrangement.minimize(second, Some("vim")).unwrap();
    assert_eq!(minimized.minimized_terminals()[0].title, "vim");
    let ended = poll_commands(&minimized, &[(second, None)]).unwrap();
    assert_eq!(
        ended.minimized_terminals()[0].mark,
        Mark::Ended(Ending::Finished)
    );
    let restored = ended.restore(second, CellShape::SQUARE).unwrap();
    assert_eq!(restored.status(second).unwrap().mark(), Mark::Idle);
}

#[test]
fn a_poll_that_changes_no_title_or_mark_changes_nothing() {
    let (arrangement, first, _) = two_started();
    assert_eq!(poll_commands(&arrangement, &[(first, None)]), None);
    assert_eq!(
        poll_commands(&arrangement, &[(TerminalId(9), Some("vim"))]),
        None
    );
}

#[test]
fn the_window_takes_the_focused_terminals_title() {
    let (arrangement, first, second) = two_started();
    let renamed = arrangement.rename(first, "api").unwrap();
    assert_eq!(renamed.window_title(), Some("zsh"));
    assert_eq!(renamed.focus(first).unwrap().window_title(), Some("api"));
    let empty = arrangement.close(first).unwrap().close(second).unwrap();
    assert_eq!(empty.window_title(), None);
}

#[test]
fn a_title_that_a_minimized_program_sets_changes_the_minimized_titles() {
    let (arrangement, first, second) = two_started();
    let minimized = arrangement.minimize(second, None).unwrap();
    assert!(
        minimized
            .effects_since(&arrangement)
            .minimized_titles_changed
    );
    let titled = minimized.set_program_title(second, Some("remote")).unwrap();
    assert!(titled.effects_since(&minimized).minimized_titles_changed);
    let on_grid = titled.set_program_title(first, Some("vim")).unwrap();
    assert_eq!(on_grid.effects_since(&titled), Effects::default());
}

#[test]
fn a_bell_in_the_focused_terminal_of_the_active_window_gives_no_mark() {
    let (arrangement, _, second) = two_started();
    assert_eq!(arrangement.ring(second, true), None);
}

#[test]
fn a_bell_in_another_terminal_of_the_active_window_gives_the_mark_and_posts_nothing() {
    let (arrangement, first, _) = two_started();
    let rung = arrangement.ring(first, true).unwrap();
    assert!(!rung.notifies);
    assert_eq!(
        rung.arrangement.status(first).unwrap().mark(),
        Mark::Attention
    );
    assert_eq!(rung.arrangement.ring(first, true), None);
}

#[test]
fn a_bell_in_a_window_that_isnt_active_posts_a_notification_also_from_the_focused_terminal() {
    let (arrangement, _, second) = two_started();
    let rung = arrangement.ring(second, false).unwrap();
    assert!(rung.notifies);
    assert_eq!(
        rung.arrangement.with_attention().collect::<Vec<_>>(),
        [second]
    );
}

#[test]
fn seeing_the_focused_terminal_removes_its_mark_and_its_notification() {
    let (arrangement, _, second) = two_started();
    let rung = arrangement.ring(second, false).unwrap().arrangement;
    let seen = rung.see_focused(true).unwrap();
    assert_eq!(seen.status(second).unwrap().mark(), Mark::Idle);
    assert_eq!(seen.effects_since(&rung).dismissed, [second]);
    assert_eq!(seen.see_focused(true), None);
}

#[test]
fn the_focused_terminal_keeps_its_marks_while_its_window_isnt_active() {
    let (arrangement, _, second) = two_started();
    let rung = arrangement.ring(second, false).unwrap().arrangement;
    assert_eq!(rung.see_focused(false), None);
    let ended = after_command(&arrangement, second, 30, ExitStatus::Failed(1), false);
    assert_eq!(ended.see_focused(false), None);
}

#[test]
fn closing_a_terminal_with_the_attention_mark_removes_its_notification() {
    let (arrangement, first, _) = two_started();
    let rung = arrangement.ring(first, true).unwrap().arrangement;
    let closed = rung.close(first).unwrap();
    assert_eq!(closed.status(first), None);
    assert_eq!(closed.effects_since(&rung).dismissed, [first]);
}

#[test]
fn a_minimized_terminal_keeps_the_attention_mark_until_it_is_restored_and_seen() {
    let (arrangement, first, _) = two_started();
    let minimized = arrangement.minimize(first, None).unwrap();
    let rung = minimized.ring(first, true).unwrap().arrangement;
    assert_eq!(rung.minimized_terminals()[0].mark, Mark::Attention);
    let restored = rung.restore(first, CellShape::SQUARE).unwrap();
    assert_eq!(restored.effects_since(&rung).dismissed, []);
    let seen = restored.see_focused(true).unwrap();
    assert_eq!(seen.effects_since(&restored).dismissed, [first]);
}

#[test]
fn showing_a_terminal_focuses_it_and_restores_it_from_the_minimized_bar() {
    let (arrangement, first, _) = two_started();
    let shown = arrangement.show(first, CellShape::SQUARE).unwrap();
    assert_eq!(shown.focused(), Some(first));
    let minimized = arrangement.minimize(first, None).unwrap();
    let restored = minimized.show(first, CellShape::SQUARE).unwrap();
    assert_eq!(restored.focused(), Some(first));
    assert_eq!(restored.minimized_terminals().len(), 0);
    assert_eq!(arrangement.show(TerminalId(9), CellShape::SQUARE), None);
}

#[test]
fn a_change_saves_only_when_a_launch_would_restore_something_else() {
    let (arrangement, first, second) = two_started();
    let saves = |after: &Arrangement, before: &Arrangement| after.effects_since(before).saves;

    let titled = arrangement.set_program_title(first, Some("vim")).unwrap();
    assert!(!saves(&titled, &arrangement));
    let zoomed = arrangement.toggle_zoom().unwrap();
    assert!(!saves(&zoomed, &arrangement));

    let renamed = arrangement.rename(first, "api").unwrap();
    assert!(saves(&renamed, &arrangement));
    let focused = arrangement.focus(first).unwrap();
    assert!(saves(&focused, &arrangement));
    let minimized = arrangement.minimize(second, None).unwrap();
    assert!(saves(&minimized, &arrangement));
    let (split, _) = arrangement.open(CellShape::SQUARE).unwrap();
    assert!(saves(&split, &arrangement));
}

#[test]
fn a_focus_key_moves_the_focus() {
    let (arrangement, first, _) = two_started();
    let moved = arrangement.focus_towards(Direction::Left).unwrap();
    assert_eq!(moved.focused(), Some(first));
    assert!(moved.effects_since(&arrangement).focus_moved);
}

#[test]
fn a_focused_terminal_that_leaves_moves_the_focus_and_another_one_leaves_it() {
    let (arrangement, first, second) = two_started();
    let focus_moved =
        |after: &Arrangement| -> bool { after.effects_since(&arrangement).focus_moved };

    let closed = arrangement.close(second).unwrap();
    assert_eq!(closed.focused(), Some(first));
    assert!(focus_moved(&closed));
    assert!(focus_moved(&arrangement.exit(second).unwrap()));
    assert!(focus_moved(&arrangement.minimize(second, None).unwrap()));

    assert!(!focus_moved(&arrangement.close(first).unwrap()));
    assert!(!focus_moved(&arrangement.exit(first).unwrap()));
    assert!(!focus_moved(&arrangement.minimize(first, None).unwrap()));
}

#[test]
fn the_last_terminal_on_the_grid_that_is_minimized_leaves_no_focus_which_is_a_move() {
    let (arrangement, id) = arrangement().open(CellShape::SQUARE).unwrap();
    let arrangement = arrangement.started(id, "zsh", None).unwrap();
    let minimized = arrangement.minimize(id, None).unwrap();
    assert_eq!(minimized.focused(), None);
    assert!(minimized.effects_since(&arrangement).focus_moved);
}

#[test]
fn a_restore_moves_the_focus_to_the_restored_terminal() {
    let (arrangement, first, second) = two_started();
    let minimized = arrangement.minimize(first, None).unwrap();
    assert_eq!(minimized.focused(), Some(second));
    let restored = minimized.restore(first, CellShape::SQUARE).unwrap();
    assert_eq!(restored.focused(), Some(first));
    assert!(restored.effects_since(&minimized).focus_moved);
    let shown = minimized.show(first, CellShape::SQUARE).unwrap();
    assert!(shown.effects_since(&minimized).focus_moved);
}

#[test]
fn a_change_that_leaves_the_focus_where_it_was_moves_no_focus() {
    let (arrangement, first, second) = two_started();
    let rung = arrangement.ring(first, true).unwrap().arrangement;
    let changes = [
        arrangement.focus(second).unwrap(),
        arrangement.show(second, CellShape::SQUARE).unwrap(),
        arrangement.toggle_zoom().unwrap(),
        arrangement.rename(second, "api").unwrap(),
        arrangement.set_program_title(first, Some("vim")).unwrap(),
        arrangement.resize(Direction::Left).unwrap(),
        arrangement.swap_towards(Direction::Left).unwrap(),
        arrangement.distribute_evenly(),
        poll_commands(&arrangement, &[(second, Some("sleep"))]).unwrap(),
        rung,
    ];
    for changed in changes {
        assert_eq!(changed.focused(), Some(second));
        assert!(!changed.effects_since(&arrangement).focus_moved);
    }
}

/// The arrangement after `command` ran in terminal `id` for `seconds` and ended with
/// `exit_status`, which its shell reported, in a window that is active when `window_active`.
fn after_command(
    arrangement: &Arrangement,
    id: TerminalId,
    seconds: u64,
    exit_status: ExitStatus,
    window_active: bool,
) -> Arrangement {
    let start = Instant::now();
    let round = |seconds: u64| Round {
        now: start + Duration::from_secs(seconds),
        notify_after: NOTIFY_AFTER,
    };
    let running = Found {
        command: Some("make"),
        command_start: None,
        last_ended: None,
    };
    let ended = Found {
        command: None,
        command_start: None,
        last_ended: Some(EndedCommand {
            at: start + Duration::from_secs(seconds),
            run_time: Some(Duration::from_secs(seconds)),
            exit_status,
        }),
    };
    let started = arrangement
        .poll(&[(id, running)], window_active, round(0))
        .unwrap_or_else(|| arrangement.clone());
    started
        .poll(&[(id, ended)], window_active, round(seconds))
        .unwrap_or(started)
}

#[test]
fn a_long_command_that_ends_in_a_terminal_without_the_focus_posts_a_notification() {
    let (arrangement, first, second) = two_started();
    let ended = after_command(&arrangement, first, 30, ExitStatus::Failed(1), true);
    assert_eq!(
        ended.status(first).unwrap().mark(),
        Mark::Ended(Ending::Failed)
    );
    let effects = ended.effects_since(&arrangement);
    assert_eq!(effects.posted_ended_notifications.len(), 1);
    assert_eq!(effects.posted_ended_notifications[0].0, first);
    assert_eq!(
        effects.posted_ended_notifications[0].1.body,
        "Failed with exit code 1"
    );

    // The focused terminal of the active window gets nothing.
    let focused = after_command(&arrangement, second, 30, ExitStatus::Failed(1), true);
    assert_eq!(focused.status(second).unwrap().mark(), Mark::Idle);
    assert_eq!(
        focused
            .effects_since(&arrangement)
            .posted_ended_notifications,
        []
    );

    // In a window that isn't active, the focused terminal gets the mark too.
    let inactive = after_command(&arrangement, second, 30, ExitStatus::Clean, false);
    assert_eq!(
        inactive.status(second).unwrap().mark(),
        Mark::Ended(Ending::Finished)
    );
    assert_eq!(
        inactive
            .effects_since(&arrangement)
            .posted_ended_notifications
            .len(),
        1
    );
}

#[test]
fn the_notification_of_the_ended_mark_goes_when_the_terminal_is_seen_or_closes() {
    let (arrangement, first, second) = two_started();
    let ended = after_command(&arrangement, second, 30, ExitStatus::Failed(1), false);
    let seen = ended.see_focused(true).unwrap();
    assert_eq!(seen.status(second).unwrap().mark(), Mark::Idle);
    let effects = seen.effects_since(&ended);
    assert_eq!(effects.dismissed_ended_notifications, [second]);
    assert_eq!(effects.posted_ended_notifications, []);
    assert_eq!(effects.dismissed, []);

    let ended = after_command(&arrangement, first, 30, ExitStatus::Failed(1), true);
    let closed = ended.close(first).unwrap();
    assert_eq!(
        closed.effects_since(&ended).dismissed_ended_notifications,
        [first]
    );
    assert_eq!(closed.with_ended_notification().count(), 0);
}

/// The rounds of a poll of an active window that find `found` in terminal `id`, one per entry
/// of `rounds` at its second from `start`, with each arrangement after a round and the
/// notifications that the round posted.
fn rounds(
    arrangement: &Arrangement,
    id: TerminalId,
    start: Instant,
    rounds: &[(f32, Found)],
) -> Vec<(Arrangement, Vec<(TerminalId, EndedNotification)>)> {
    rounds
        .iter()
        .scan(arrangement.clone(), |before, &(seconds, found)| {
            let round = Round {
                now: start + Duration::from_secs_f32(seconds),
                notify_after: NOTIFY_AFTER,
            };
            let after = before
                .poll(&[(id, found)], true, round)
                .unwrap_or_else(|| before.clone());
            let posted = after.effects_since(before).posted_ended_notifications;
            *before = after.clone();
            Some((after, posted))
        })
        .collect()
}

/// What a round finds in an idle terminal whose shell reported a command with `C` and `D`
/// marks at `started` and `ended` seconds from `start`, with `exit_status`.
fn reported(start: Instant, started: f32, ended: f32, exit_status: ExitStatus) -> Found<'static> {
    Found {
        command: None,
        command_start: None,
        last_ended: Some(EndedCommand {
            at: start + Duration::from_secs_f32(ended),
            run_time: Some(Duration::from_secs_f32(ended - started)),
            exit_status,
        }),
    }
}

#[test]
fn a_d_mark_that_arrives_after_the_poll_saw_the_command_end_gives_one_notification() {
    let (arrangement, first, _) = two_started();
    let running = Found {
        command: Some("make"),
        command_start: None,
        last_ended: None,
    };
    let idle = Found {
        command: None,
        command_start: None,
        last_ended: None,
    };
    let start = Instant::now();
    let reported = reported(start, 0.1, 20.1, ExitStatus::Failed(2));
    let after = rounds(
        &arrangement,
        first,
        start,
        &[
            (0., running),
            (20., idle),
            (20.5, reported),
            (21., reported),
        ],
    );
    let posted: Vec<_> = after.iter().flat_map(|(_, posted)| posted).collect();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].1.body, "Failed with exit code 2");
    // The mark shows from the round that saw the command end.
    assert_eq!(
        after[1].0.status(first).unwrap().mark(),
        Mark::Ended(Ending::Finished)
    );
}

#[test]
fn without_a_d_mark_by_the_next_round_the_notification_posts_without_the_exit_status() {
    let (arrangement, first, _) = two_started();
    let running = Found {
        command: Some("make"),
        command_start: None,
        last_ended: None,
    };
    let idle = Found {
        command: None,
        command_start: None,
        last_ended: None,
    };
    let start = Instant::now();
    let late = reported(start, 0.1, 22., ExitStatus::Failed(2));
    let after = rounds(
        &arrangement,
        first,
        start,
        &[(0., running), (20., idle), (20.5, idle), (22.5, late)],
    );
    let posted: Vec<_> = after.iter().flat_map(|(_, posted)| posted).collect();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].1.body, "Finished");
    // A D mark that arrives later still colors the mark, and posts no second notification.
    assert_eq!(
        after[3].0.status(first).unwrap().mark(),
        Mark::Ended(Ending::Failed)
    );
}
