//! Minimizing and restoring terminals and the minimized bar, from `docs/design.md`, section
//! "Minimized terminals". This module is in the shell.

use gpui::{
    App, Context, IntoElement, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*,
    px,
};

use super::RutaWindow;
use super::titles::render_mark;
use crate::actions::{RestoreMinimized, shown_key};
use crate::arrangement::Arrangement;
use crate::grid::TerminalId;
use crate::look::{self, BAR_ITEM_GAP, BAR_PART_PADDING, PART_GAP};
use crate::over_grid::Transition;
use crate::status::MinimizedTerminal;
use crate::toolbar;

impl RutaWindow {
    /// Takes a terminal out of the grid. Its shell keeps running.
    pub(super) fn minimize(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        let command = self
            .terminal(id)
            .and_then(|view| view.read(cx).pty().command_name());
        let minimize = |arrangement: &Arrangement| arrangement.minimize(id, command.as_deref());
        if self.change_arrangement(minimize, window, cx) {
            self.focus_terminal(window, cx);
        }
    }

    /// Puts a minimized terminal back on the grid and gives it the keyboard. Every way of
    /// restoring comes here, and a box over the grid and the preview close, because they cover
    /// the grid and would stay drawn without the keyboard.
    pub(super) fn restore(&mut self, id: TerminalId, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(restored) = self.arrangement.restore(id, self.cell_shape(window, cx)) else {
            return;
        };
        self.set_arrangement(restored, window, cx);
        self.change_over_grid(Transition::TerminalTakesKeyboard, window, cx);
    }

    /// Minimizes the focused terminal.
    pub(super) fn minimize_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.arrangement.focused() {
            self.minimize(id, window, cx);
        }
    }

    /// Restores the terminal at a position in the minimized bar, counted from 0.
    pub(super) fn restore_at(
        &mut self,
        position: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(&id) = self.arrangement.minimized().get(position) {
            self.restore(id, window, cx);
        }
    }

    /// The minimized bar at the right end of the toolbar, with the first `shown` of the
    /// `minimized` terminals under their `titles` and a "+N" entry that counts the rest. It is
    /// empty while no terminal is minimized. A click on an entry restores its terminal, and a
    /// click on "+N" opens the command palette, which lists every minimized terminal first.
    pub(super) fn render_minimized_bar(
        &self,
        mut minimized: Vec<MinimizedTerminal>,
        titles: &[SharedString],
        shown: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let hidden = minimized.split_off(shown.min(minimized.len()));
        let entries: Vec<_> = minimized
            .into_iter()
            .zip(titles)
            .enumerate()
            .map(|(position, (terminal, title))| {
                let key = shown_key(&RestoreMinimized(position), &self.focus_handle, window);
                let id = terminal.id;
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(PART_GAP))
                    .debug_selector(move || format!("minimized-{position}"))
                    .child(render_mark(terminal.mark, &theme))
                    .child(
                        div()
                            .debug_selector(move || format!("minimized-title-{position}"))
                            .whitespace_nowrap()
                            .child(title.clone()),
                    )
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
                    // On Windows the system would open its window menu over Ruta's.
                    .on_mouse_up(MouseButton::Right, stop_propagation)
            })
            .collect();
        let more = toolbar::more(&hidden).map(|more| {
            let entry = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(PART_GAP))
                .debug_selector(|| "minimized-more".into())
                .child(render_mark(more.mark, &theme))
                .child(toolbar::more_label(more.count))
                .cursor_pointer()
                // A right-click on "+N" does nothing (`docs/design.md`, "Minimized
                // terminals"). On Windows the toolbar is the title bar, and the system opens
                // its window menu for a press or release that goes on.
                .on_mouse_down(MouseButton::Right, stop_propagation)
                .on_mouse_up(MouseButton::Right, stop_propagation);
            Self::opens_palette(entry, cx)
        });
        let shows_entry = !entries.is_empty() || more.is_some();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(BAR_ITEM_GAP))
            // `toolbar::fit` gives an empty bar no width.
            .when(shows_entry, |bar| bar.px(px(BAR_PART_PADDING)))
            .children(entries)
            .children(more)
    }
}

/// Keeps a press or a release of a button on an entry of the bar from going on to the toolbar.
fn stop_propagation<E>(_: &E, _: &mut Window, cx: &mut App) {
    cx.stop_propagation();
}
