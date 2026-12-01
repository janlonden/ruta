//! Tests of a terminal's title and mark.

use super::*;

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
    assert_eq!(status.mark(), Mark::Ended);
    // The title keeps naming the command that ended, so the bar says what stopped.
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
    assert_eq!(status.mark(), Mark::Ended);
    assert_eq!(status.title(), "make");
}

#[test]
fn minimizing_takes_the_command_that_started_after_the_last_poll() {
    let status = Status::new("zsh").minimize_with(Some("vim"));
    assert_eq!(status.title(), "vim");
    assert_eq!(status.mark(), Mark::Running);
    let status = status.update(None).unwrap();
    assert_eq!(status.mark(), Mark::Ended);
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
    assert_eq!(ended.mark(), Mark::Ended);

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
