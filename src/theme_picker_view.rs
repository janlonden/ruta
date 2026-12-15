//! "Choose theme" over the grid, from `docs/design.md`, section "Choose theme". This module is
//! in the shell. The view shows the list of one appearance in the palette's box, shows the
//! selected theme on trial in every window through `theme_trial`, and writes the themes that
//! Enter keeps through `settings::write`. The window closes it on its events.

use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    Render, SharedString, Window, WindowId, div, prelude::*, px,
};

use crate::actions::OtherAppearance;
use crate::colors::Theme;
use crate::command::{Command, Platform};
use crate::list::{List, Scroll, shown_rows};
use crate::list_view::{
    ListView, QueryField, frame_with, query_line, row_on, with_list_keys, with_wheel,
};
use crate::look::{self, ROW_GAP};
use crate::settings;
use crate::theme_picker::{self, Kept, ThemePicker};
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

/// Where "Choose theme" lies: in the palette's place, or in the settings sheet's place, with a
/// "Back" pill that gives the sheet back (`docs/design.md`, Settings sheet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Palette,
    Sheet,
}

/// "Choose theme" over the grid.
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

    /// Selects the row at `index`, as a click on it does.
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.picker = std::mem::take(&mut self.picker).select(index);
        self.list_changed(cx);
        cx.notify();
    }

    /// The labels "Light" and "Dark" beside the query, the one that shows in the text color,
    /// and the key that switches between them.
    fn render_appearances(&self, theme: &Theme, cx: &Context<Self>) -> gpui::Div {
        let shown = self.picker.appearance();
        let labels = [Appearance::Light, Appearance::Dark].map(|appearance| {
            let label = match appearance {
                Appearance::Light => "Light",
                Appearance::Dark => "Dark",
            };
            look::option_label(appearance == shown, theme)
                .id(label)
                .debug_selector(move || format!("theme-appearance-{}", appearance.name()))
                .cursor_pointer()
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, window, cx| {
                        view.show_appearance(appearance, window, cx);
                    }),
                )
        });
        let key =
            settings::config(cx).key_label(Command::PaletteOtherAppearance, Platform::current());
        div()
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .children(labels)
            .children(key.map(|key| look::key_label(&key, theme, cx)))
    }

    /// The pill "Back" at the end of the query line, while the list lies in the settings
    /// sheet's place.
    fn render_back(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        match self.place {
            Place::Palette => None,
            Place::Sheet => {
                let dismiss =
                    settings::config(cx).key_label(Command::PaletteDismiss, Platform::current());
                let pill = look::pill("Back", dismiss.as_ref(), theme, cx)
                    .id("theme-picker-back")
                    .debug_selector(|| "theme-picker-back".into())
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.emit(ThemePickerEvent::Dismiss)),
                    );
                Some(pill.into_any_element())
            }
        }
    }
}

impl ListView for ThemePickerView {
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
        let surface = match self.place {
            Place::Palette => theme.box_background,
            Place::Sheet => theme.terminal_background,
        };
        let matches = self.picker.matches();
        let selected = self.picker.selected_index();
        let rows = shown_rows(&matches, self.picker.shown())
            .map(|(index, entry)| {
                let note = entry.note.clone().map(|note| {
                    div()
                        .debug_selector(move || format!("theme-note-{index}"))
                        .flex_none()
                        .text_color(look::hsla(theme.dim))
                        .child(SharedString::from(note))
                });
                row_on(index, index == selected, surface, &theme, cx)
                    .debug_selector(move || format!("theme-row-{index}"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| {
                            view.select(index, cx);
                            if let Some(kept) = view.picker.chosen() {
                                let event = view.chosen(kept);
                                cx.emit(event);
                            }
                        }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(entry.name.clone())),
                    )
                    .children(note)
            })
            .collect::<Vec<_>>();
        let note = matches
            .is_empty()
            .then_some(SharedString::new_static("No theme matches"));
        let appearances = self.render_appearances(&theme, cx).into_any_element();
        let back = self.render_back(&theme, cx);
        let query_line = query_line(&self.query, Some(appearances), back, window, cx);
        frame_with(query_line, rows, note, &theme, cx)
            .bg(look::hsla(surface))
            .map(|picker| with_list_keys(picker, cx))
            .map(|picker| with_wheel(picker, cx))
            .on_action(cx.listener(|view, _: &OtherAppearance, window, cx| {
                let other = view.picker.appearance().other();
                view.show_appearance(other, window, cx);
            }))
    }
}
