//! The Search row of a terminal and of the Preview, from `docs/design.md`, sections "Find in
//! the scrollback" and "Sidebar": a text field, a note with the place of the current match or
//! that the query finds nothing, and a "close" label. This module is in the shell. It holds the
//! row's field and draws the row, and the view that shows the row finds the matches.

use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, MouseButton, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_kit::component::input::{self, Enter, InputEvent, InputState};

use crate::actions;
use crate::look::{self, BAR_ITEM_GAP};
use crate::text_field;

/// The Search row while it is open: its field and what it says about the matches.
pub(crate) struct SearchRow {
    input: Entity<InputState>,
    /// What the row says about the matches, made when they change and not on each paint.
    note: Option<SharedString>,
    _changes: Subscription,
}

impl SearchRow {
    /// A row with the keyboard in its empty field, which shows `placeholder`. Each change to
    /// the query calls `find` on the view that shows the row.
    pub(crate) fn open<V: 'static>(
        placeholder: &'static str,
        find: fn(&mut V, &str, &mut Context<V>),
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> SearchRow {
        let input = text_field::new("", placeholder, window, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        let changes = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let query = input.read(cx).value();
                find(this, &query, cx);
            }
        });
        SearchRow {
            input,
            note: None,
            _changes: changes,
        }
    }

    /// Selects the query and gives the field the keyboard, so typing replaces the query.
    pub(crate) fn select_query(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
    }

    /// Replaces what the row says about the matches.
    pub(crate) fn set_note(&mut self, note: Option<String>) {
        self.note = note.map(SharedString::from);
    }

    /// The focus handle of the row's field.
    pub(crate) fn field_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    /// The text in the row's field.
    #[cfg(all(test, unix))]
    pub(crate) fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// The note that the row draws, such as "3 of 17".
    #[cfg(all(test, unix))]
    pub(crate) fn note(&self) -> Option<String> {
        self.note.as_ref().map(ToString::to_string)
    }

    /// The row, which runs `step` on Enter and Shift+Enter and `close` on Esc and on a click of
    /// "close", on the view that shows it.
    pub(crate) fn render<V: 'static>(
        &self,
        step: fn(&mut V, &Enter, &mut Window, &mut Context<V>),
        close: fn(&mut V, &mut Window, &mut Context<V>),
        window: &Window,
        cx: &mut Context<V>,
    ) -> Div {
        let theme = look::theme(cx).clone();
        let field = self.field_handle(cx);
        // Kit's field binds Esc, so its binding names the key beside "close".
        let key = actions::shown_key(&input::Escape, &field, window);
        let close_label = look::action_label("close", key.as_ref(), &theme, cx)
            .id("search-row-close")
            .debug_selector(|| "search-row-close".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    close(this, window, cx);
                    cx.stop_propagation();
                }),
            );
        let note = self.note.clone().map(|note| {
            div()
                .debug_selector(|| "search-row-note".into())
                .flex_none()
                .text_color(look::hsla(theme.dim))
                .child(note)
        });
        div()
            .debug_selector(|| "search-row".into())
            // The field lets Enter and Esc go on to the element around it.
            .on_action(cx.listener(step))
            .on_action(cx.listener(move |this, _: &input::Escape, window, cx| {
                close(this, window, cx);
            }))
            .map(text_field::with_field_events)
            .flex_none()
            .h(px(look::title_row_height(cx)))
            .flex()
            .items_center()
            .gap(px(BAR_ITEM_GAP))
            .child(
                div()
                    .debug_selector(|| "search-row-field".into())
                    .flex_1()
                    .min_w_0()
                    .text_color(look::hsla(theme.foreground))
                    .child(text_field::input(&self.input, window, cx)),
            )
            .children(note)
            .child(close_label)
    }
}
