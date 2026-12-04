//! Tests of each terminal's title and mark in the arrangement, and of what a change asks of
//! the window.

use super::*;
use crate::arrangement::titles::Effects;
use crate::status::Mark;

/// Two started terminals side by side, the second one focused.
fn two_started() -> (Arrangement, TerminalId, TerminalId) {
    let (arrangement, first) = arrangement().open().unwrap();
    let (arrangement, second) = arrangement.open().unwrap();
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
    let (arrangement, id) = arrangement().open().unwrap();
    assert_eq!(arrangement.status(id), None);
    let started = arrangement.started(id, "zsh", Some("api")).unwrap();
    assert_eq!(title(&started, id), "api");
    assert_eq!(arrangement.started(TerminalId(9), "zsh", None), None);
}

#[test]
fn a_terminal_that_starts_in_the_minimized_bar_gets_the_ended_mark_when_its_command_ends() {
    let (arrangement, first) = arrangement().open().unwrap();
    let (arrangement, second) = arrangement.open().unwrap();
    let minimized = arrangement.minimize(second, None).unwrap();
    let started = minimized
        .started(first, "zsh", None)
        .unwrap()
        .started(second, "zsh", None)
        .unwrap();
    let running = started
        .poll(&[
            (first, Some("sleep".into())),
            (second, Some("sleep".into())),
        ])
        .unwrap();
    let ended = running.poll(&[(first, None), (second, None)]).unwrap();
    assert_eq!(ended.status(first).unwrap().mark(), Mark::Idle);
    assert_eq!(ended.status(second).unwrap().mark(), Mark::Ended);
}

#[test]
fn minimizing_takes_the_command_typed_after_the_last_poll() {
    let (arrangement, _, second) = two_started();
    let minimized = arrangement.minimize(second, Some("vim")).unwrap();
    assert_eq!(minimized.minimized_terminals()[0].title, "vim");
    let ended = minimized.poll(&[(second, None)]).unwrap();
    assert_eq!(ended.minimized_terminals()[0].mark, Mark::Ended);
    let restored = ended.restore(second).unwrap();
    assert_eq!(restored.status(second).unwrap().mark(), Mark::Idle);
}

#[test]
fn a_poll_that_changes_no_title_or_mark_changes_nothing() {
    let (arrangement, first, _) = two_started();
    assert_eq!(arrangement.poll(&[(first, None)]), None);
    assert_eq!(
        arrangement.poll(&[(TerminalId(9), Some("vim".into()))]),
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
    let seen = rung.see_focused().unwrap();
    assert_eq!(seen.status(second).unwrap().mark(), Mark::Idle);
    assert_eq!(seen.effects_since(&rung).dismissed, [second]);
    assert_eq!(seen.see_focused(), None);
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
    let restored = rung.restore(first).unwrap();
    assert_eq!(restored.effects_since(&rung).dismissed, []);
    let seen = restored.see_focused().unwrap();
    assert_eq!(seen.effects_since(&restored).dismissed, [first]);
}

#[test]
fn showing_a_terminal_focuses_it_and_restores_it_from_the_minimized_bar() {
    let (arrangement, first, _) = two_started();
    let shown = arrangement.show(first).unwrap();
    assert_eq!(shown.focused(), Some(first));
    let minimized = arrangement.minimize(first, None).unwrap();
    let restored = minimized.show(first).unwrap();
    assert_eq!(restored.focused(), Some(first));
    assert_eq!(restored.minimized_terminals().len(), 0);
    assert_eq!(arrangement.show(TerminalId(9)), None);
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
    let (split, _) = arrangement.open().unwrap();
    assert!(saves(&split, &arrangement));
}
