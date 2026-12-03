//! These tests ask through `Window::prompt`, as closing a terminal and quitting do, and
//! answer with the keyboard.

use futures::channel::oneshot;
use gpui::{PromptLevel, TestAppContext, VisualTestContext, div};

use super::*;

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn ask(cx: &mut TestAppContext) -> (oneshot::Receiver<usize>, VisualTestContext) {
    ask_with(&["Quit", "Cancel"], cx)
}

/// Asks with `answers`, as "About Ruta" asks with "OK" alone.
fn ask_with(
    answers: &[&str],
    cx: &mut TestAppContext,
) -> (oneshot::Receiver<usize>, VisualTestContext) {
    cx.update(install);
    let window = cx.add_window(|_, _| Blank);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let answer = window
        .update(&mut cx, |_, window, cx| {
            window.prompt(
                PromptLevel::Warning,
                "A command is running.",
                Some("Quitting ends it."),
                answers,
                cx,
            )
        })
        .unwrap();
    cx.run_until_parked();
    (answer, cx)
}

#[gpui::test]
fn enter_picks_the_first_answer(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    assert_eq!(answer.try_recv(), Ok(None));
    cx.simulate_keystrokes("enter");
    assert_eq!(answer.try_recv(), Ok(Some(0)));
}

#[gpui::test]
fn escape_picks_cancel(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    cx.simulate_keystrokes("escape");
    assert_eq!(answer.try_recv(), Ok(Some(1)));
}

#[gpui::test]
fn an_arrow_key_moves_to_the_next_answer(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    cx.simulate_keystrokes("right enter");
    assert_eq!(answer.try_recv(), Ok(Some(1)));
}

#[gpui::test]
fn tab_and_the_arrow_keys_wrap_around(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    cx.simulate_keystrokes("tab tab left enter");
    assert_eq!(answer.try_recv(), Ok(Some(1)));
}

#[gpui::test]
fn a_click_on_a_button_picks_its_answer(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    let cancel = cx.debug_bounds("answer-1").unwrap();
    cx.simulate_click(cancel.center(), gpui::Modifiers::default());
    assert_eq!(answer.try_recv(), Ok(Some(1)));
}

#[gpui::test]
fn a_click_on_the_first_button_picks_it(cx: &mut TestAppContext) {
    let (mut answer, mut cx) = ask(cx);
    let first = cx.debug_bounds("answer-0").unwrap();
    cx.simulate_click(first.center(), gpui::Modifiers::default());
    assert_eq!(answer.try_recv(), Ok(Some(0)));
}

#[gpui::test]
fn enter_and_escape_close_a_confirmation_with_one_answer(cx: &mut TestAppContext) {
    for key in ["enter", "escape"] {
        let (mut answer, mut cx) = ask_with(&["OK"], cx);
        cx.simulate_keystrokes(key);
        assert_eq!(answer.try_recv(), Ok(Some(0)), "{key}");
    }
}
