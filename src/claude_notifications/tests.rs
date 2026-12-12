//! Tests of the question that asks whether to turn on Claude Code's notifications in Ruta.

use super::*;

#[test]
fn esc_answers_not_now_and_return_answers_turn_on() {
    // macOS and Windows give Esc only to the cancel button, and Return to the first answer.
    let buttons = buttons();
    let cancel = buttons.iter().position(PromptButton::is_cancel);
    assert_eq!(cancel.and_then(Answer::at), Some(Answer::NotNow));
    assert_eq!(buttons[0], PromptButton::new("Turn on"));
}
