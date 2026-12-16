//! The confirmation before a running command or a terminal ends, the question of Claude Code's
//! bell and the dialog of "About Ruta", drawn in the window. This module is in the shell. GPUI
//! on Linux has no system dialog, and its own replacement answers only to the mouse and ignores
//! Ruta's font, so `install` puts this view in its place.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, PromptButton,
    PromptLevel, PromptResponse, Render, SharedString, Window, div, prelude::*, px,
};

use crate::confirmation::Answers;
use crate::list_view::{ListView, chosen_on_click, take_key};
use crate::look::{
    self, ANSWER_GAP, ANSWERS_TOP, CONFIRMATION_GAP, CONFIRMATION_MESSAGE_WEIGHT,
    CONFIRMATION_PADDING, CONFIRMATION_WIDTH, ENTRY_CORNER_RADIUS, ROW_HEIGHT, ROW_PADDING,
};

/// Asks before an action that ends a running command or a terminal, with `answer` and Cancel
/// as the answers. The future gives `true` when the user picks `answer`. GPUI marks the answer named
/// Cancel, and Escape picks it.
pub(crate) fn ask_before_ending(
    message: &str,
    detail: Option<&str>,
    answer: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    let picked = window.prompt(
        PromptLevel::Warning,
        message,
        detail,
        &[answer, "Cancel"],
        cx,
    );
    async move { picked.await == Ok(0) }
}

/// Makes every `Window::prompt` show a confirmation view.
pub fn install(cx: &mut App) {
    cx.set_prompt_builder(|_, message, detail, answers, handle, window, cx| {
        let view = cx.new(|cx| ConfirmationView {
            message: message.to_string().into(),
            detail: detail.map(|detail| detail.to_string().into()),
            answers: Answers::new(
                answers.len(),
                answers.iter().position(PromptButton::is_cancel),
            ),
            labels: answers
                .iter()
                .map(|answer| answer.label().clone())
                .collect(),
            focus_handle: cx.focus_handle(),
        });
        handle.with_view(view, window, cx)
    });
}

struct ConfirmationView {
    message: SharedString,
    detail: Option<SharedString>,
    answers: Answers,
    labels: Vec<SharedString>,
    focus_handle: FocusHandle,
}

impl EventEmitter<PromptResponse> for ConfirmationView {}

impl Focusable for ConfirmationView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ListView for ConfirmationView {
    type List = Answers;
    type Event = PromptResponse;

    fn list_mut(&mut self) -> &mut Answers {
        &mut self.answers
    }

    fn chosen(&self, answer: usize) -> PromptResponse {
        PromptResponse(answer)
    }

    fn dismissed(&self) -> PromptResponse {
        PromptResponse(self.answers.cancel())
    }
}

impl ConfirmationView {
    /// The confirmation has no key context of the palette, so it reads the keys by name.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.answers.key(&event.keystroke.key) else {
            return;
        };
        take_key(self, key, cx);
        // An answer ends the confirmation, and its key must not reach the window under it.
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for ConfirmationView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        // The selected answer has a faint fill, and the others are dim.
        let fill = look::selection(&theme, theme.box_background);
        let selected = self.answers.selected();
        let answers = self.labels.iter().enumerate().map(|(index, label)| {
            div()
                .id(index)
                .debug_selector(move || format!("answer-{index}"))
                .h(px(look::scaled(ROW_HEIGHT, cx)))
                .px(px(ROW_PADDING))
                .flex()
                .items_center()
                .rounded(px(ENTRY_CORNER_RADIUS))
                .cursor_pointer()
                .text_color(look::hsla(theme.dim))
                .when(index == selected, |answer| {
                    answer.bg(fill).text_color(look::hsla(theme.foreground))
                })
                .map(|answer| chosen_on_click(answer, index, cx))
                .child(label.clone())
        });
        let confirmation = look::box_over_grid(cx)
            .key_context("Confirmation")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .w(px(look::scaled(CONFIRMATION_WIDTH, cx)))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(CONFIRMATION_GAP))
            .p(px(CONFIRMATION_PADDING))
            .child(
                div()
                    .font_weight(CONFIRMATION_MESSAGE_WEIGHT)
                    .child(self.message.clone()),
            )
            .children(
                self.detail
                    .clone()
                    .map(|detail| div().text_color(look::hsla(theme.dim)).child(detail)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(ANSWER_GAP))
                    .pt(px(ANSWERS_TOP))
                    .children(answers),
            );
        // The confirmation is drawn apart from the window's own view, so it sets the font
        // itself. It covers the window, so a click can't take the keyboard away from it.
        div()
            .id("confirmation")
            .occlude()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .map(|root| look::root_text(root, cx))
            .child(confirmation)
    }
}

#[cfg(test)]
mod tests;
