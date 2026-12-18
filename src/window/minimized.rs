//! Minimizing and restoring terminals and the Shelf, from `docs/design.md`, section
//! "Minimized terminals". This module is in the shell. It measures the Shelf's entries, asks
//! `shelf::shown_entries` how many show, and draws them.

use gpui::{
    App, Context, Div, Font, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px,
};

use super::RutaWindow;
use super::titles::render_mark;
use crate::actions::{RestoreMinimized, shown_key};
use crate::arrangement::Arrangement;
use crate::config::KeyLabel;
use crate::grid::TerminalId;
use crate::look::parts::{CONTROL_CORNER, key_caps_inset};
use crate::look::{
    self, BOX_SPACING, CapsOn, MARK_SIZE, MINIMIZED_TITLE_CUT_WIDTH, MINIMIZED_TITLE_MAX_WIDTH,
    PADDING, PART_GAP, TEXT_WEIGHT,
};
use crate::shelf;
use crate::status::TitledTerminal;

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

    /// Minimizes the focused terminal.
    pub(super) fn minimize_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.arrangement.focused() {
            self.minimize(id, window, cx);
        }
    }

    /// Restores the terminal at a position in the Shelf, counted from 0.
    pub(super) fn restore_at(
        &mut self,
        position: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(&id) = self.arrangement.minimized().get(position) {
            self.give_keyboard_to(id, window, cx);
        }
    }

    /// The Shelf, `width` wide, with as many of the `minimized` terminals as fit under their
    /// shown titles and a "+N" entry that counts the rest, or `None` while no terminal is
    /// minimized. A click on an entry restores its terminal, and a click on "+N" opens the
    /// command palette, which lists every minimized terminal first. The caller passes
    /// `minimized` to `shown_titles` first. While `veiled`, the Shelf lies over the preview's
    /// veil with a veil of its own, and a click on an entry still restores its terminal
    /// (`docs/design.md`, Minimized terminals). The right button then does nothing, as on the
    /// veil.
    pub(super) fn render_shelf(
        &self,
        mut minimized: Vec<TitledTerminal>,
        width: f32,
        veiled: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if minimized.is_empty() {
            return None;
        }
        let theme = look::theme(cx).clone();
        let titles = self.shown_titles.titles();
        let keys: Vec<Option<KeyLabel>> = (0..minimized.len())
            .map(|position| shown_key(&RestoreMinimized(position), &self.focus_handle, window))
            .collect();
        let text_width = |text: &str| look::text_box_width(text, TEXT_WEIGHT, window, cx);
        let entry_width = |text: &str, key: Option<&KeyLabel>| {
            let end = key.map_or(PADDING, |key| {
                PART_GAP + look::key_caps_width(key, window, cx) + key_caps_inset(cx)
            });
            PADDING + MARK_SIZE + PART_GAP + text_width(text) + end
        };
        let widths: Vec<f32> = titles
            .iter()
            .zip(&keys)
            .map(|(title, key)| entry_width(title, key.as_ref()))
            .collect();
        let more_width = entry_width(&shelf::more_label(minimized.len()), None);
        let shown = shelf::shown_entries(&widths, more_width, BOX_SPACING, width);
        let hidden = minimized.split_off(shown);
        let entries: Vec<_> = minimized
            .into_iter()
            .zip(titles)
            .zip(keys)
            .enumerate()
            .map(|(position, ((terminal, title), key))| {
                let id = terminal.id;
                shelf_entry(key.is_some(), cx)
                    .debug_selector(move || format!("minimized-{position}"))
                    .child(
                        div()
                            .flex_none()
                            .debug_selector(move || format!("minimized-mark-{position}"))
                            .child(render_mark(terminal.mark, &theme)),
                    )
                    .child(
                        div()
                            .debug_selector(move || format!("minimized-title-{position}"))
                            .whitespace_nowrap()
                            .child(title.clone()),
                    )
                    .children(key.map(|key| look::key_caps(&key, CapsOn::Surface, cx)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.give_keyboard_to(id, window, cx);
                            // The window would take the keyboard back from the terminal.
                            window.prevent_default();
                            // The veil under the Shelf would close the preview a second time.
                            cx.stop_propagation();
                        }),
                    )
                    .when(!veiled, |entry| {
                        entry.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                this.open_minimized_menu(id, event.position, window, cx);
                                // The window would take the keyboard back from the menu.
                                window.prevent_default();
                            }),
                        )
                    })
            })
            .collect();
        let more = shelf::more(&hidden).map(|more| {
            let label = shelf::more_label(more.count);
            let selector = format!("minimized-more-label: {label}");
            let entry = shelf_entry(false, cx)
                .debug_selector(|| "minimized-more".into())
                .child(render_mark(more.mark, &theme))
                .child(div().debug_selector(move || selector).child(label));
            Self::opens_palette(entry, cx)
        });
        Some(
            div()
                .debug_selector(|| "shelf".into())
                .flex()
                .h(px(look::control_height(cx)))
                .gap(px(BOX_SPACING))
                .overflow_hidden()
                // A right-click on "+N" and a press between the entries do nothing
                // (`docs/design.md`, Minimized terminals), so the window must not take the
                // keyboard from the part that has it. From an open field it takes it, so the
                // field writes or cancels.
                .on_any_mouse_down(|_, window, cx| {
                    if !super::field_has_keyboard(window, cx) {
                        window.prevent_default();
                    }
                })
                .children(entries)
                .children(more)
                .when(veiled, |shelf| {
                    shelf.child(div().absolute().inset_0().bg(super::preview::veil(cx)))
                }),
        )
    }
}

/// The box of an entry of the Shelf, which ends in key caps when `has_key`: the color of a
/// terminal without the focus, and of one with the focus under the pointer.
fn shelf_entry(has_key: bool, cx: &App) -> Div {
    let theme = look::theme(cx);
    let end = if has_key { key_caps_inset(cx) } else { PADDING };
    let hover = look::hsla(theme.terminal(true));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(PART_GAP))
        .h_full()
        .pl(px(PADDING))
        .pr(px(end))
        .rounded(px(CONTROL_CORNER))
        .bg(look::hsla(theme.terminal(false)))
        .hover(move |style| style.bg(hover))
        .cursor_pointer()
}

/// The titles of the minimized terminals as the Shelf shows them. It keeps a title's shown text
/// until the title, the font or the font size changes, because the Shelf draws on every frame
/// and a cut shapes the title again.
#[derive(Default)]
pub(super) struct ShownTitles {
    /// The font and the font size that the titles were measured in.
    font: Option<(Font, f32)>,
    /// The minimized terminals' titles, in the Shelf's order.
    whole: Vec<String>,
    /// Each title of `whole` as the Shelf shows it.
    shown: Vec<SharedString>,
}

impl ShownTitles {
    /// Takes the titles of `minimized`. A title that it has in the same font keeps its shown
    /// text, and another is measured and cut.
    pub(super) fn follow(&mut self, minimized: &[TitledTerminal], window: &Window, cx: &App) {
        let font = (look::font(cx), look::font_size(cx));
        if self.font.as_ref() != Some(&font) {
            self.whole.clear();
            self.shown.clear();
            self.font = Some(font);
        }
        let titles = minimized.iter().map(|terminal| terminal.title.as_str());
        if titles.clone().eq(self.whole.iter().map(String::as_str)) {
            return;
        }
        let shown = titles
            .clone()
            .map(|title| {
                self.whole
                    .iter()
                    .position(|whole| whole == title)
                    .map_or_else(
                        || shown_title(title, window, cx),
                        |index| self.shown[index].clone(),
                    )
            })
            .collect();
        self.whole = titles.map(str::to_owned).collect();
        self.shown = shown;
    }

    /// The titles as the Shelf shows them, in the order of the last `follow`.
    pub(super) fn titles(&self) -> &[SharedString] {
        &self.shown
    }
}

/// `title` as the Shelf shows it: whole up to the width of 24 characters, and cut to 22
/// characters and the ellipsis past it. The Shelf draws the cut text itself, so a cut title's
/// box is as wide as its text, and its key is as far from it as from a whole title
/// (`docs/design.md`, Minimized terminals).
fn shown_title(title: &str, window: &Window, cx: &App) -> SharedString {
    if look::text_width(title, TEXT_WEIGHT, window, cx)
        <= look::scaled(MINIMIZED_TITLE_MAX_WIDTH, cx)
    {
        return SharedString::from(title.to_owned());
    }
    look::cut_text(title, look::scaled(MINIMIZED_TITLE_CUT_WIDTH, cx), cx)
}
