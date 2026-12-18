//! Themes in the Command palette's box, from `docs/design.md`, section "Choose theme". This
//! module is in the shell. The view shows the list of one appearance in the palette's box, shows the
//! selected theme on trial in every window through `theme_trial`, and writes the themes that
//! Enter keeps through `settings::write`. The window closes it on its events.

use gpui::{
    App, Context, Div, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton, Render,
    SharedString, Stateful, Window, WindowId, div, prelude::*, px,
};

use crate::actions::OtherAppearance;
use crate::colors::Theme;
use crate::command::Command;
use crate::list::{Scroll, shown_rows};
use crate::list_view::{
    ListEmitter, QueryField, confirmed_on_click, with_fill, with_list_keys, with_wheel,
};
use crate::look::parts::{controls, icon};
use crate::look::{self, GAP, Icon, PALETTE_ROW_HEIGHT};
use crate::palette_view::{
    footer, footer_height, palette_field, palette_frame, palette_row, render_note, rows_part,
    rows_that_fit, under_field_row,
};
use crate::settings;
use crate::theme_picker::{self, Entry, Kept, ThemePicker};
use crate::theme_trial::{self, Change};
use crate::themes::Appearance;

/// What "Choose theme" asks of the window, which closes it on either.
pub(crate) enum ThemePickerEvent {
    /// Enter keeps these themes, in a window whose own appearance is `window_appearance`.
    Keep {
        kept: Kept,
        window_appearance: Appearance,
    },
    Dismiss,
}

/// Writes the themes in `kept`. The theme of `window_appearance`, which shows once the picker
/// closes, stays shown until the reload of the config file shows it.
pub(crate) fn keep(kept: &Kept, window_appearance: Appearance, cx: &mut App) {
    for (appearance, name) in kept {
        settings::write(appearance.theme_key(), name.as_str(), cx);
    }
    let theme = theme_picker::shown_after(kept, window_appearance)
        .and_then(|(appearance, name)| settings::config(cx).theme(name, appearance));
    if let Some(theme) = theme {
        theme_trial::change(
            Change::Keep {
                appearance: window_appearance,
                theme,
            },
            cx,
        );
    }
}

/// Where Themes opened from: the palette's command, or a row of the scope Settings, whose
/// palette it takes the place of, with an arrow back that gives the palette back
/// (`docs/design.md`, Choose theme).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Palette,
    Settings,
}

/// Themes in the palette's box.
pub(crate) struct ThemePickerView {
    picker: ThemePicker,
    /// The window it is open in, which owns the theme on trial it selects.
    window_id: WindowId,
    query: QueryField,
    place: Place,
}

impl EventEmitter<ThemePickerEvent> for ThemePickerView {}

/// The placeholder of the query field for the list of `appearance`.
fn placeholder(appearance: Appearance) -> &'static str {
    match appearance {
        Appearance::Light => "Choose the theme for light mode",
        Appearance::Dark => "Choose the theme for dark mode",
    }
}

impl ThemePickerView {
    /// The list of `appearance` at `place`, with the theme in use selected and shown.
    pub(crate) fn new(
        appearance: Appearance,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Another window's picker may show the other appearance, which the windows leave once the
        // picker closes.
        let picker = ThemePicker::new(settings::config(cx), appearance, look::own_appearance(cx));
        let query = QueryField::new(placeholder(appearance), window, cx);
        let mut view = ThemePickerView {
            picker,
            window_id: window.window_handle().window_id(),
            query,
            place,
        };
        view.list_changed(cx);
        view
    }

    /// The lists, the query and the selection.
    #[cfg(all(test, unix))]
    pub(crate) fn picker(&self) -> &ThemePicker {
        &self.picker
    }

    /// Shows the list of `appearance` with an empty query.
    fn show_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker = std::mem::take(&mut self.picker).with_appearance(appearance);
        self.query.reset(placeholder(appearance), window, cx);
        self.list_changed(cx);
        cx.notify();
    }

    /// The row under the field: the arrow back to Settings while the list lies in the
    /// palette's place on Settings, and the switch of "Light" and "Dark" at its right end.
    fn render_top_row(&self, cx: &Context<Self>) -> Div {
        let shown = self.picker.appearance();
        let segments = [Appearance::Light, Appearance::Dark].map(|appearance| {
            let label = match appearance {
                Appearance::Light => "Light",
                Appearance::Dark => "Dark",
            };
            controls::segment(label, appearance == shown, cx)
                .debug_selector(move || format!("theme-appearance-{}", appearance.name()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        view.show_appearance(appearance, window, cx);
                    }),
                )
        });
        let back = match self.place {
            Place::Palette => None,
            Place::Settings => {
                let theme = look::theme(cx);
                let label = div()
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .child(icon(Icon::Left, look::hsla(theme.dim), cx))
                    .child("Settings");
                Some(
                    controls::scope(label, false, cx)
                        .debug_selector(|| "themes-back".into())
                        .pl(px(GAP))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.emit(ThemePickerEvent::Dismiss);
                            }),
                        ),
                )
            }
        };
        under_field_row()
            .items_center()
            .children(back)
            .child(div().flex_1())
            .child(
                controls::segments(controls::SegmentsHeight::InRow, segments, cx)
                    .debug_selector(|| "themes-appearances".into()),
            )
    }

    /// The row of the theme `entry` at `index` of the matches: its swatch where a row's icon
    /// lies, its name and its note.
    fn render_entry(
        index: usize,
        selected: bool,
        entry: &Entry,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let swatch = entry.swatch.map(|swatch| {
            look::parts::swatch([swatch.window, swatch.accent, swatch.text], cx)
                .debug_selector(move || format!("theme-swatch-{index}"))
                .into_any_element()
        });
        // A theme's name is a value of the config file and its note names the theme's file, so
        // both keep the one font (`docs/design.md`, Look).
        let note = entry.note.clone().map(|note| {
            div()
                .debug_selector(move || format!("theme-note-{index}"))
                .flex_none()
                .text_color(look::hsla(theme.dim))
                .child(SharedString::from(note))
        });
        let row = palette_row(index, swatch, cx)
            .child(
                div()
                    .debug_selector(move || format!("theme-name-{index}"))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(entry.name.clone())),
            )
            .children(note);
        confirmed_on_click(
            with_fill(row, selected, theme),
            move |picker| picker.select(index),
            cx,
        )
    }
}

impl ListEmitter for ThemePickerView {
    type List = ThemePicker;
    type Event = ThemePickerEvent;

    fn list_mut(&mut self) -> &mut ThemePicker {
        &mut self.picker
    }

    fn chosen(&self, kept: Kept) -> ThemePickerEvent {
        ThemePickerEvent::Keep {
            kept,
            window_appearance: self.picker.window_appearance(),
        }
    }

    fn dismissed(&self) -> ThemePickerEvent {
        ThemePickerEvent::Dismiss
    }

    /// Every window shows the selected theme of the list that shows.
    fn list_changed(&mut self, cx: &mut Context<Self>) {
        let (appearance, name) = self.picker.on_trial();
        if let Some(theme) = settings::config(cx).theme(name, appearance) {
            theme_trial::change(
                Change::Select {
                    owner: self.window_id,
                    appearance,
                    theme,
                },
                cx,
            );
        }
    }
}

/// The picker's keyboard is its query field.
impl Focusable for ThemePickerView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for ThemePickerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        // The window's height and the font size change the room without a change of the
        // picker, as in the palette.
        let notes = usize::from(self.picker.matches().is_empty());
        let rows = rows_that_fit(footer_height(cx), notes, window, cx);
        if rows != self.picker.room() {
            self.picker = std::mem::take(&mut self.picker).fitting(rows);
        }
        let matches = self.picker.matches();
        let selected = self.picker.selected_index();
        let rows: Vec<Stateful<Div>> = shown_rows(&matches, self.picker.shown())
            .map(|(index, entry)| Self::render_entry(index, index == selected, entry, &theme, cx))
            .collect();
        let note = matches
            .is_empty()
            .then(|| render_note("No theme matches", &theme, cx));
        palette_frame(cx)
            .child(palette_field(&self.query, None, &theme, window, cx))
            .child(self.render_top_row(cx))
            .child(rows_part().children(rows).children(note))
            .child(footer(
                &[
                    (
                        &[Command::PaletteSelectPrevious, Command::PaletteSelectNext],
                        "select",
                    ),
                    (&[Command::PaletteRun], "keep"),
                    (&[Command::PaletteOtherAppearance], "light or dark"),
                ],
                &theme,
                cx,
            ))
            .map(|picker| with_list_keys(picker, cx))
            .map(|picker| with_wheel(picker, PALETTE_ROW_HEIGHT, cx))
            .on_action(cx.listener(|view, _: &OtherAppearance, window, cx| {
                let other = view.picker.appearance().other();
                view.show_appearance(other, window, cx);
            }))
    }
}
