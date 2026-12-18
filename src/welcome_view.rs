//! The welcome box over the window, from `docs/design.md`, section "Welcome". This module is in
//! the shell. The view shows the rows of `welcome` and takes the keys of the palette, and emits
//! the action row that runs, which the window carries out after it closes the box.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, SharedString,
    Subscription, Window, div, prelude::*, px,
};

use crate::actions::PALETTE_CONTEXT;
use crate::claude_notifications::{self, ClaudeNotifications};
use crate::command::Platform;
use crate::list_view::{
    ListEmitter, chosen_on_click, row, unselectable_row, with_label_and_key, with_list_keys,
};
use crate::look::{
    self, CONFIRMATION_WIDTH, CapsOn, LIST_PADDING, PART_GAP, QUERY_PADDING_BOTTOM,
    QUERY_PADDING_TOP, QUERY_PADDING_X, WELCOME_HEADING_WEIGHT, WELCOME_SPACE,
};
use crate::settings;
use crate::welcome::{self, ActionRow, HEADING, HOLD, KeyRow, NOTE, Welcome};

/// What the welcome asks of the window.
pub(crate) enum WelcomeEvent {
    Run(ActionRow),
    Dismiss,
}

/// The welcome box over the window.
pub(crate) struct WelcomeView {
    welcome: Welcome,
    focus_handle: FocusHandle,
    /// Adds or removes the offer of Claude Code's notifications when a read of its settings
    /// file or a "Turn on" changes it.
    _claude_notifications: Subscription,
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl WelcomeView {
    pub(crate) fn new(cx: &mut Context<Self>) -> WelcomeView {
        // The first launch shows the welcome before the read of Claude Code's settings file
        // ends.
        let claude_notifications =
            cx.observe_global::<ClaudeNotifications>(|view: &mut Self, cx| {
                let welcome = std::mem::take(&mut view.welcome);
                view.welcome = welcome.offering(claude_notifications::is_offered(cx));
                cx.notify();
            });
        WelcomeView {
            welcome: Welcome::new(claude_notifications::is_offered(cx)),
            focus_handle: cx.focus_handle(),
            _claude_notifications: claude_notifications,
        }
    }

    /// The rows to read, with the keys of the config file as it is now.
    pub(crate) fn key_rows(cx: &App) -> Vec<KeyRow> {
        welcome::key_rows(settings::config(cx), Platform::current())
    }

    /// The action rows and the selection. Only the window tests read them, and those don't run
    /// on Windows.
    #[cfg(all(test, unix))]
    pub(crate) fn welcome(&self) -> &Welcome {
        &self.welcome
    }
}

impl ListEmitter for WelcomeView {
    type List = Welcome;
    type Event = WelcomeEvent;

    fn list_mut(&mut self) -> &mut Welcome {
        &mut self.welcome
    }

    fn chosen(&self, action_row: ActionRow) -> WelcomeEvent {
        WelcomeEvent::Run(action_row)
    }

    fn dismissed(&self) -> WelcomeEvent {
        WelcomeEvent::Dismiss
    }
}

impl Focusable for WelcomeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let config = settings::config(cx);
        let platform = Platform::current();
        let key_rows = Self::key_rows(cx)
            .into_iter()
            .enumerate()
            .map(|(index, key_row)| {
                unselectable_row(("welcome-key", index), cx)
                    .debug_selector(move || format!("welcome-key-{index}"))
                    .child(
                        div()
                            .debug_selector(move || format!("welcome-key-label-{index}"))
                            .min_w_0()
                            .truncate()
                            .child(key_row.label),
                    )
                    .child(
                        div()
                            .debug_selector(move || format!("welcome-keys-{index}"))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(PART_GAP))
                            .when(key_row.held, |keys| {
                                keys.child(div().text_color(look::hsla(theme.dim)).child(HOLD))
                            })
                            .children(
                                key_row
                                    .keys
                                    .iter()
                                    .map(|key| look::key_caps(key, CapsOn::Surface, cx)),
                            ),
                    )
            });
        let selected = self.welcome.selected_index();
        let action_rows = self
            .welcome
            .action_rows()
            .iter()
            .enumerate()
            .map(|(index, &action_row)| {
                let key = action_row
                    .command()
                    .and_then(|command| config.key_label(command, platform));
                row(
                    ("welcome-action", index),
                    selected == Some(index),
                    &theme,
                    cx,
                )
                .debug_selector(move || format!("welcome-action-{index}"))
                .map(|row| chosen_on_click(row, action_row, cx))
                .map(|row| {
                    let label = div()
                        .debug_selector(move || format!("welcome-action-label-{index}"))
                        .child(action_row.label());
                    with_label_and_key(row, label, key.as_ref(), cx)
                })
            })
            .collect::<Vec<_>>();
        let note = unselectable_row("welcome-note", cx)
            .debug_selector(|| "welcome-note".into())
            .text_color(look::hsla(theme.dim))
            .child(
                div()
                    .debug_selector(|| "welcome-note-text".into())
                    .child(SharedString::new_static(NOTE)),
            );
        let space = || div().h(px(WELCOME_SPACE));
        look::label_text(look::box_over_grid(cx), cx)
            .debug_selector(|| "welcome-box".into())
            .key_context(PALETTE_CONTEXT)
            .track_focus(&self.focus_handle)
            .map(|welcome| with_list_keys(welcome, cx))
            .w(px(look::scaled(CONFIRMATION_WIDTH, cx)))
            .max_w_full()
            .flex()
            .flex_col()
            .child(
                // The heading starts where the rows' text starts.
                div()
                    .px(px(QUERY_PADDING_X))
                    .pt(px(QUERY_PADDING_TOP))
                    .pb(px(QUERY_PADDING_BOTTOM))
                    .font_weight(WELCOME_HEADING_WEIGHT)
                    .child(
                        div()
                            .debug_selector(|| "welcome-heading".into())
                            .child(HEADING),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p(px(LIST_PADDING))
                    .children(key_rows)
                    .child(space())
                    .children(action_rows)
                    .child(space())
                    .child(note),
            )
    }
}
