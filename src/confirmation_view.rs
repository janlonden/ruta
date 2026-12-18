//! The confirmation before a running command or a terminal ends, the question of Claude Code's
//! bell and the dialog of "About Ruta", drawn in the window. This module is in the shell. GPUI
//! on Linux has no system dialog, and its own replacement answers only to the mouse and ignores
//! Ruta's font, so `install` puts this view in its place.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, PromptButton,
    PromptLevel, PromptResponse, Render, SharedString, Window, div, prelude::*, px,
};

use crate::confirmation::Answers;
use crate::list_view::{ListEmitter, chosen_on_click, take_key, with_selected_fill};
use crate::look::{
    self, ANSWER_GAP, CONFIRMATION_GAP, CONFIRMATION_MESSAGE_WEIGHT, CONFIRMATION_WIDTH,
    LIST_PADDING, QUERY_PADDING_BOTTOM, QUERY_PADDING_TOP, QUERY_PADDING_X, ROW_HEIGHT,
    ROW_PADDING, SHEET_MARGIN,
};
use crate::window::{at_list_place, grid_insets};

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

impl ListEmitter for ConfirmationView {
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        // The selected answer has a faint fill, and the others are dim.
        let selected = self.answers.selected();
        let answers = self.labels.iter().enumerate().map(|(index, label)| {
            div()
                .id(index)
                .debug_selector(move || format!("answer-{index}"))
                .h(px(look::scaled(ROW_HEIGHT, cx)))
                .px(px(ROW_PADDING))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(look::hsla(theme.dim))
                .map(|answer| with_selected_fill(answer, index == selected, &theme))
                .when(index == selected, |answer| {
                    answer.text_color(look::hsla(theme.foreground))
                })
                .map(|answer| chosen_on_click(answer, index, cx))
                .child(
                    div()
                        .debug_selector(move || format!("answer-label-{index}"))
                        .child(label.clone()),
                )
        });
        // The message starts as far inside the box as the welcome's heading, and the answers
        // lie as far inside it as the rows of a list (`docs/design.md`, Look).
        let confirmation = look::label_text(look::box_over_grid(cx), cx)
            .debug_selector(|| "confirmation-box".into())
            .key_context("Confirmation")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .w(px(look::scaled(CONFIRMATION_WIDTH, cx)))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .child(
                // In a short window the message scrolls, and the answers stay in sight.
                div()
                    .id("confirmation-text")
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(CONFIRMATION_GAP))
                    .px(px(QUERY_PADDING_X))
                    .pt(px(QUERY_PADDING_TOP))
                    .pb(px(QUERY_PADDING_BOTTOM))
                    .child(
                        div()
                            .debug_selector(|| "confirmation-message".into())
                            .font_weight(CONFIRMATION_MESSAGE_WEIGHT)
                            .child(self.message.clone()),
                    )
                    .children(self.detail.clone().map(|detail| {
                        div()
                            .debug_selector(|| "confirmation-detail".into())
                            .text_color(look::hsla(theme.dim))
                            .child(detail)
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap(px(ANSWER_GAP))
                    .p(px(LIST_PADDING))
                    .children(answers),
            );
        // The confirmation is drawn apart from the window's own view, so it sets the font
        // itself. It covers the window, so a click can't take the keyboard away from it. It
        // lies where the file search lies, and ends at least the sheet's margin above the window's
        // bottom edge (`docs/design.md`, Look).
        at_list_place(div(), grid_insets(window, cx))
            .pb(px(SHEET_MARGIN))
            .items_start()
            .id("confirmation")
            .occlude()
            .size_full()
            .map(|root| look::root_text(root, cx))
            .child(confirmation)
    }
}

#[cfg(test)]
mod tests;
