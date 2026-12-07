//! The command palette over the grid. This module is in the shell. The view shows the list and
//! takes the keys, and emits the entry that runs, which the window carries out after it closes
//! the palette.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, Render, Window, prelude::*,
};

use crate::list::{Scroll, shown_rows};
use crate::list_view::{
    ListView, QueryField, chosen_on_click, frame, row, with_label_and_key, with_list_keys,
    with_wheel,
};
use crate::look;
use crate::palette::{Entry, Palette, Target};

/// What the command palette asks of the window.
pub(crate) enum PaletteEvent {
    Run(Target),
    Dismiss,
}

/// The command palette over the grid.
pub(crate) struct PaletteView {
    palette: Palette,
    query: QueryField,
}

impl EventEmitter<PaletteEvent> for PaletteView {}

impl PaletteView {
    /// A palette of `entries`.
    pub(crate) fn new(entries: Vec<Entry>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = QueryField::new("Run a command", window, cx);
        PaletteView {
            palette: Palette::new(entries),
            query,
        }
    }

    /// The palette's query, matches and selection.
    #[cfg(all(test, unix))]
    pub(crate) fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The query field.
    #[cfg(all(test, unix))]
    pub(crate) fn query(&self) -> &QueryField {
        &self.query
    }
}

impl ListView for PaletteView {
    type List = Palette;
    type Event = PaletteEvent;

    fn list_mut(&mut self) -> &mut Palette {
        &mut self.palette
    }

    fn chosen(&self, target: Target) -> PaletteEvent {
        PaletteEvent::Run(target)
    }

    fn dismissed(&self) -> PaletteEvent {
        PaletteEvent::Dismiss
    }
}

/// The palette's keyboard is its query field.
impl Focusable for PaletteView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for PaletteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let matches = self.palette.matches();
        let selected = self.palette.selected_index();
        let rows = shown_rows(&matches, self.palette.shown())
            .map(|(index, entry)| {
                row(index, index == selected, &theme, cx)
                    .debug_selector(move || format!("palette-row-{index}"))
                    .map(|row| chosen_on_click(row, entry.target, cx))
                    .map(|row| {
                        with_label_and_key(row, entry.label.clone(), entry.key.as_ref(), &theme, cx)
                    })
            })
            .collect::<Vec<_>>();
        let notes: Vec<String> = matches
            .is_empty()
            .then(|| "No command matches".into())
            .into_iter()
            .collect();
        frame(&self.query, None, rows, &notes, &theme, cx)
            .map(|palette| with_list_keys(palette, cx))
            .map(|palette| with_wheel(palette, cx))
    }
}
