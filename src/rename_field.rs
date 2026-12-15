//! The one-line field that edits a terminal's title in place of its title. This module is in
//! the shell. The field is a `text_field`, Enter confirms, and Esc or moving the keyboard
//! elsewhere cancels.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Subscription,
    Window, div, prelude::*,
};
use gpui_kit::component::input::{Enter, Escape, InputState};

use crate::look;
use crate::text_field;

/// What the rename field asks of the window.
pub(crate) enum RenameEvent {
    Confirm(String),
    Cancel,
}

/// The field over a terminal's title while it is renamed.
pub(crate) struct RenameField {
    input: Entity<InputState>,
    _blur: Subscription,
}

impl EventEmitter<RenameEvent> for RenameField {}

impl RenameField {
    /// A field that holds `text`, all of it selected so typing replaces it, and has the
    /// keyboard.
    pub(crate) fn new(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = text_field::new(text, "", window, cx);
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        let focus_handle = input.read(cx).focus_handle(cx);
        let blur = cx.on_blur(&focus_handle, window, |_, _, cx| {
            cx.emit(RenameEvent::Cancel);
        });
        RenameField { input, _blur: blur }
    }

    /// Kit's field, which holds the text.
    #[cfg(all(test, unix))]
    pub(crate) fn input(&self) -> &Entity<InputState> {
        &self.input
    }
}

/// The field's focus is its text input's, which takes the keys.
impl Focusable for RenameField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for RenameField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx);
        div()
            .debug_selector(|| "rename-field".into())
            // The field lets Enter and Esc go on to the element around it.
            .on_action(cx.listener(|this, _: &Enter, _, cx| {
                let text = this.input.read(cx).value().to_string();
                cx.emit(RenameEvent::Confirm(text));
            }))
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(RenameEvent::Cancel)))
            .map(text_field::with_field_events)
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .text_color(look::hsla(theme.foreground))
            .child(text_field::input(&self.input, window, cx))
    }
}
