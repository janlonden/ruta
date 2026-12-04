//! Tests of the keys that pick a confirmation's answer, and of the question before ending
//! commands.

use super::*;
use crate::list::Reply;

#[test]
fn enter_escape_tab_and_the_arrow_keys_are_the_keys_of_a_confirmation() {
    let answers = Answers::new(2, Some(1));
    assert_eq!(answers.key("enter"), Some(Key::Confirm));
    assert_eq!(answers.key("escape"), Some(Key::Dismiss));
    assert_eq!(answers.key("left"), Some(Key::Previous));
    assert_eq!(answers.key("up"), Some(Key::Previous));
    assert_eq!(answers.key("right"), Some(Key::Next));
    assert_eq!(answers.key("down"), Some(Key::Next));
    assert_eq!(answers.key("tab"), Some(Key::Next));
    assert_eq!(answers.key("a"), None);
}

#[test]
fn a_confirmation_without_answers_takes_no_key() {
    assert_eq!(Answers::new(0, None).key("enter"), None);
}

#[test]
fn enter_picks_the_selected_answer() {
    let answers = Answers::new(2, Some(1));
    assert_eq!(answers.clone().take(Key::Confirm).1, Reply::Chosen(0));
    let (answers, _) = answers.take(Key::Next);
    assert_eq!(answers.take(Key::Confirm).1, Reply::Chosen(1));
}

#[test]
fn the_selection_wraps_around_both_ends() {
    let (answers, _) = Answers::new(3, None).take(Key::Previous);
    assert_eq!(answers.selected(), 2);
    let (answers, _) = answers.take(Key::Next);
    assert_eq!(answers.selected(), 0);
}

#[test]
fn escape_picks_the_answer_named_cancel() {
    assert_eq!(Answers::new(3, Some(1)).cancel(), 1);
}

#[test]
fn without_a_cancel_answer_escape_picks_the_last_one() {
    assert_eq!(Answers::new(3, None).cancel(), 2);
}

#[test]
fn the_question_counts_the_running_commands() {
    assert_eq!(ending_commands(0, "Quitting"), None);
    assert_eq!(
        ending_commands(1, "Quitting"),
        Some(("A command is running.".into(), "Quitting ends it.".into()))
    );
    assert_eq!(
        ending_commands(3, "Restarting"),
        Some((
            "3 commands are running.".into(),
            "Restarting ends them.".into()
        ))
    );
}

#[test]
fn the_question_before_a_restart_counts_the_terminals_it_ends() {
    assert_eq!(restart_ending_terminals(0), None);
    assert_eq!(
        restart_ending_terminals(1),
        Some("Restarting ends 1 terminal.".into())
    );
    assert_eq!(
        restart_ending_terminals(3),
        Some("Restarting ends 3 terminals.".into())
    );
}
