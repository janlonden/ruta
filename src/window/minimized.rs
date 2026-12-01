//! Minimizing and restoring terminals, their titles and marks, and the minimized bar, from
//! `docs/design.md`, sections "Titles and marks" and "Minimized terminals". This module is in
//! the shell.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    Subscription, Window, div, prelude::*, px, relative,
};

use super::RutaWindow;
use crate::actions::{MinimizeTerminal, RenameTerminal, RestoreMinimized, shown_key};
use crate::colors::Theme;
use crate::grid::TerminalId;
use crate::look::{
    self, BAR_ITEM_GAP, HEADER_HEIGHT, MARK_SIZE, MINIMIZED_BAR_MAX_WIDTH, MINIMIZED_BAR_PADDING,
    PADDING, PART_GAP,
};
use crate::rename_field::{RenameEvent, RenameField};
use crate::status::{Mark, MinimizedTerminal, Status};

/// How often the window asks each PTY for the command in the foreground. Nothing signals a
/// change of the foreground process group, so the window polls it.
pub(crate) const STATUS_INTERVAL: Duration = Duration::from_millis(500);

/// The field that edits a terminal's title, while it is open.
pub(super) struct Renaming {
    id: TerminalId,
    field: Entity<RenameField>,
    _done: Subscription,
}

impl RutaWindow {
    /// The title and mark of terminal `id`.
    pub(crate) fn status(&self, id: TerminalId) -> Option<&Status> {
        self.terminals.get(&id).map(|terminal| &terminal.status)
    }

    /// The minimized terminals in the order of the minimized bar. The palette restores one
    /// with `restore`.
    pub(crate) fn minimized_terminals(&self) -> Vec<MinimizedTerminal> {
        self.arrangement
            .minimized()
            .into_iter()
            .filter_map(|id| {
                let status = self.status(id)?;
                Some(MinimizedTerminal {
                    id,
                    title: status.title().to_string(),
                    mark: status.mark(),
                })
            })
            .collect()
    }

    /// Takes a terminal out of the grid. Its shell keeps running.
    pub(crate) fn minimize(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.change_arrangement(|arrangement| arrangement.minimize(id)) {
            return;
        }
        if let Some(terminal) = self.terminals.get_mut(&id) {
            let command = terminal.view.read(cx).pty().foreground_command();
            terminal.status = terminal.status.minimize_with(command.as_deref());
        }
        self.refresh_menu_bar(window, cx);
        self.focus_terminal(window, cx);
    }

    /// Puts a minimized terminal back on the grid and gives it the keyboard.
    pub(crate) fn restore(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.change_arrangement(|arrangement| arrangement.restore(id).ok()) {
            return;
        }
        if let Some(terminal) = self.terminals.get_mut(&id) {
            terminal.status = terminal.status.restore();
        }
        self.refresh_menu_bar(window, cx);
        self.focus_terminal(window, cx);
    }

    /// Kit's field in the open rename field, or `None` while it is closed.
    #[cfg(test)]
    pub(crate) fn rename_input(
        &self,
        cx: &App,
    ) -> Option<Entity<gpui_kit::component::input::InputState>> {
        self.renaming
            .as_ref()
            .map(|renaming| renaming.field.read(cx).input().clone())
    }

    /// Minimizes the focused terminal.
    pub(super) fn minimize_focused(
        &mut self,
        _: &MinimizeTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.arrangement.focused() {
            self.minimize(id, window, cx);
        }
    }

    /// Restores the terminal at a position in the minimized bar, counted from 0.
    pub(super) fn restore_minimized(
        &mut self,
        &RestoreMinimized(position): &RestoreMinimized,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(&id) = self.arrangement.minimized().get(position) {
            self.restore(id, window, cx);
        }
    }

    /// Opens the field that edits the focused terminal's title, filled with its current
    /// rename.
    pub(super) fn rename_focused(
        &mut self,
        _: &RenameTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.arrangement.focused() else {
            return;
        };
        let Some(status) = self.status(id) else {
            return;
        };
        let name = status.name().unwrap_or_default().to_string();
        let field = cx.new(|cx| RenameField::new(&name, window, cx));
        let done = cx.subscribe_in(&field, window, move |this, _, event, window, cx| {
            if let (RenameEvent::Confirm(name), Some(terminal)) =
                (event, this.terminals.get_mut(&id))
            {
                terminal.status = terminal.status.rename(name);
            }
            this.renaming = None;
            this.focus_terminal(window, cx);
        });
        self.renaming = Some(Renaming {
            id,
            field,
            _done: done,
        });
        cx.notify();
    }

    /// Asks each terminal for its command in the foreground and updates the titles and marks
    /// that changed.
    pub(super) fn update_statuses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changed: Vec<(TerminalId, Status)> = self
            .terminals
            .iter()
            .filter_map(|(&id, terminal)| {
                let command = terminal.view.read(cx).pty().foreground_command();
                Some((id, terminal.status.update(command.as_deref())?))
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        for (id, status) in changed {
            if let Some(terminal) = self.terminals.get_mut(&id) {
                terminal.status = status;
            }
        }
        // The Window menu names the minimized terminals by their titles.
        self.refresh_menu_bar(window, cx);
        cx.notify();
    }

    /// Takes the title that the program in terminal `id` set, or `None` when it reset it.
    pub(super) fn set_program_title(
        &mut self,
        id: TerminalId,
        title: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.terminals.get_mut(&id) else {
            return;
        };
        if let Some(status) = terminal.status.set_program_title(title) {
            terminal.status = status;
            // The Window menu names the minimized terminals by their titles.
            self.refresh_menu_bar(window, cx);
            cx.notify();
        }
    }

    /// Gives the window the focused terminal's title, so that the Window menu, Mission Control
    /// and the task bar name the window by it. The window asks the system only when the title
    /// changed, because every render calls this.
    pub(super) fn follow_window_title(&mut self, window: &mut Window) {
        let title = self
            .arrangement
            .focused()
            .and_then(|id| self.status(id))
            .map_or(crate::APP_NAME, Status::title);
        if self.window_title == title {
            return;
        }
        window.set_window_title(title);
        self.window_title = title.to_string();
    }

    /// Adds the handlers of minimizing, restoring and renaming to the window's root element.
    pub(super) fn on_minimized_actions(root: Div, cx: &Context<Self>) -> Div {
        root.on_action(cx.listener(Self::minimize_focused))
            .on_action(cx.listener(Self::rename_focused))
            .on_action(cx.listener(Self::restore_minimized))
    }

    /// The row above a terminal's text: its mark, and its title or the field that edits it.
    /// The title of a terminal without the focus is dim.
    pub(super) fn render_header(
        &self,
        id: TerminalId,
        focused: bool,
        cx: &App,
    ) -> impl IntoElement {
        let theme = look::theme(cx);
        let color = theme.text(!focused);
        let status = self.status(id);
        let mark = status.map_or(Mark::Idle, Status::mark);
        let title: AnyElement = match &self.renaming {
            Some(renaming) if renaming.id == id => renaming.field.clone().into_any_element(),
            _ => div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(look::hsla(color))
                .child(status.map_or_else(String::new, |status| status.title().to_string()))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(PART_GAP))
            .h(px(look::scaled(HEADER_HEIGHT, cx)))
            .px(px(PADDING))
            .child(render_mark(mark, theme))
            .child(title)
    }

    /// The minimized bar at the right end of the toolbar. It is empty while no terminal is
    /// minimized. A click on an entry restores its terminal.
    pub(super) fn render_minimized_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let entries: Vec<_> = self
            .minimized_terminals()
            .into_iter()
            .enumerate()
            .map(|(position, terminal)| {
                let key = shown_key(&RestoreMinimized(position), None, window);
                let id = terminal.id;
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(PART_GAP))
                    .debug_selector(move || format!("minimized-{position}"))
                    .child(render_mark(terminal.mark, &theme))
                    .child(terminal.title)
                    .children(key.map(|key| look::key_label(&key, &theme, cx)))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            // The toolbar under the entry would start to move the window.
                            cx.stop_propagation();
                            this.restore(id, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_minimized_menu(id, event.position, window, cx);
                            // The window would take the keyboard back from the menu.
                            window.prevent_default();
                        }),
                    )
            })
            .collect();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(BAR_ITEM_GAP))
            .px(px(MINIMIZED_BAR_PADDING))
            .max_w(relative(MINIMIZED_BAR_MAX_WIDTH))
            .overflow_hidden()
            .children(entries)
    }
}

/// A dot: hollow when idle, filled with the accent when running, yellow for attention and red
/// when ended.
fn render_mark(mark: Mark, theme: &Theme) -> Div {
    let dot = div()
        .flex_none()
        .size(px(MARK_SIZE))
        .rounded_full()
        .border_1();
    let fill = match mark {
        Mark::Idle => None,
        Mark::Running => Some(theme.accent),
        Mark::Attention => Some(theme.yellow()),
        Mark::Ended => Some(theme.red()),
    };
    match fill {
        Some(color) => dot.bg(look::hsla(color)).border_color(look::hsla(color)),
        None => dot.border_color(look::hsla(theme.dim)),
    }
}
