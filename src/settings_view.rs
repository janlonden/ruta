//! The settings sheet over the grid, from `docs/design.md`, section "Settings sheet". This
//! module is in the shell. The view shows the rows of `settings_sheet` and hands it each key,
//! each click on a row and the keyboard leaving a row's field, with the field's text. It carries
//! out the answer: it writes a value through `settings::write`, opens or drops the field, and
//! emits what the window carries out, which is closing the sheet, opening the config file and
//! opening "Choose theme".

use std::sync::Arc;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    MouseDownEvent, Render, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_kit::component::input::InputState;

use crate::colors::Theme;
use crate::command::{Command, Platform};
use crate::list::Key;
use crate::list_view::{
    ListView, QueryField, list_box, query_line, rows_column, with_fill, with_list_keys,
};
use crate::look::{
    self, Button, ButtonWeight, CONFIG_KEY_WEIGHT, CapsOn, LIST_PADDING, QUERY_PADDING_X, ROW_GAP,
    ROW_HEIGHT, ROW_PADDING, SETTINGS_EXPLANATION_LINES,
};
use crate::settings::{self, Settings};
use crate::settings_sheet::{
    Answer, Defaults, Drawn, Input, OPEN_CONFIG_EXPLANATION, Row, Setting, Sheet, Shown, Step,
    Value, drawn_of,
};
use crate::shell_program::Shell;
use crate::text_field;
use crate::themes::Appearance;

/// What the settings sheet asks of the window.
pub(crate) enum SettingsEvent {
    Dismiss,
    OpenConfig,
    /// Opens "Choose theme" on the list of the appearance.
    ChooseTheme(Appearance),
}

/// The settings sheet over the grid.
pub(crate) struct SettingsView {
    sheet: Sheet,
    query: QueryField,
    defaults: Defaults,
    /// The text field of the row that the sheet edits, which has the keyboard.
    field: Option<Field>,
    /// The value of each setting and the config check's problem with its key, made when the
    /// sheet opens and again when the settings change, so a frame draws them without making
    /// them.
    drawn: Vec<Drawn>,
    _settings: Subscription,
}

/// The text field of a row while the sheet edits it.
struct Field {
    input: Entity<InputState>,
    _blur: Subscription,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    /// A sheet of every setting, with `shell` and `editor` as the values that apply when the
    /// config file names none.
    pub(crate) fn new(
        shell: Shell,
        editor: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let platform = Platform::current();
        let query = QueryField::with_changes(
            "Search settings",
            |view: &mut Self, query, cx| {
                // The sheet is lent out for the call, as `list_view::take_key` lends a list.
                view.sheet = std::mem::take(&mut view.sheet).with_query(query);
                cx.notify();
            },
            window,
            cx,
        );
        let settings = cx.observe_global::<Settings>(|view: &mut Self, cx| {
            view.redraw(cx);
        });
        let mut view = SettingsView {
            sheet: Sheet::new(platform),
            query,
            defaults: Defaults::new(shell, editor),
            field: None,
            drawn: Vec::new(),
            _settings: settings,
        };
        view.redraw(cx);
        view
    }

    /// Makes the value and the config check's problem of each setting again from the settings,
    /// and draws them. The sheet drops the problems that the change makes stale.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        let drawn = Drawn::all(settings::config(cx), settings::problems(cx), &self.defaults);
        self.sheet = std::mem::take(&mut self.sheet).reloaded(&self.drawn, &drawn);
        self.drawn = drawn;
        cx.notify();
    }

    fn drawn(&self, setting: Setting) -> Option<&Drawn> {
        drawn_of(&self.drawn, setting)
    }

    /// The rows that match the query, and the selected one.
    #[cfg(all(test, unix))]
    pub(crate) fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Whether a row's text field has the keyboard.
    #[cfg(all(test, unix))]
    pub(crate) fn is_editing(&self) -> bool {
        self.field.is_some()
    }

    /// The problem shown next to the row of `setting`: why the sheet didn't write the text
    /// typed into it, or the config check's problem with its key.
    #[cfg(all(test, unix))]
    pub(crate) fn problem(&self, setting: Setting) -> Option<&str> {
        let checked = self.drawn(setting)?.problem.as_ref();
        self.sheet.problem(setting, checked).map(AsRef::as_ref)
    }

    /// Hands `input` to the sheet with the text of the open field, and carries out its answer.
    fn answer(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self
            .field
            .as_ref()
            .map(|field| field.input.read(cx).value());
        // The sheet is lent out for the call, as `list_view::take_key` lends a list.
        let (sheet, Answer { field, step }) = std::mem::take(&mut self.sheet).answer(
            input,
            typed.as_deref().unwrap_or_default(),
            settings::config(cx),
            &self.defaults,
        );
        self.sheet = sheet;
        // The field goes before the query takes the keyboard back, and its blur with it, so
        // the blur isn't a second input.
        if self.sheet.editing().is_none() && self.field.take().is_some() {
            self.query.focus_handle(cx).focus(window, cx);
        }
        if let Some((setting, written)) = field {
            settings::write(setting.key(), written, cx);
        }
        match step {
            Step::Redraw => {}
            Step::Write(setting, written) => settings::write(setting.key(), written, cx),
            Step::Edit(_) => self.open_field(window, cx),
            Step::ChooseTheme(appearance) => cx.emit(SettingsEvent::ChooseTheme(appearance)),
            Step::OpenConfig => cx.emit(SettingsEvent::OpenConfig),
            Step::Dismiss => cx.emit(SettingsEvent::Dismiss),
        }
        cx.notify();
    }

    /// Puts a text field in the row that the sheet edits, with the row's value selected so
    /// typing replaces it, and gives it the keyboard. A field that was open goes, and its blur
    /// with it.
    fn open_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, shown)) = self.sheet.editing() else {
            return;
        };
        let input = text_field::new(shown, "", window, cx);
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        let focus_handle = input.read(cx).focus_handle(cx);
        // The field writes when the keyboard leaves it, such as for a click elsewhere.
        let blur = cx.on_blur(&focus_handle, window, |view, window, cx| {
            view.answer(Input::Blur, window, cx);
        });
        self.field = Some(Field { input, _blur: blur });
    }

    /// Keeps a press of the double click that opened the field from the field, where Kit would
    /// select one word of the value.
    fn press_in_field(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let again = event.click_count > 1;
        let (sheet, takes) = std::mem::take(&mut self.sheet).press_in_field(again);
        self.sheet = sheet;
        if !takes {
            cx.stop_propagation();
        }
    }

    /// The open text field, when it is the one of the row of `setting`.
    fn field_of(&self, setting: Setting) -> Option<&Field> {
        let (edited, _) = self.sheet.editing()?;
        self.field.as_ref().filter(|_| edited == setting)
    }

    /// The row of `setting` at `index`: its label, its value or its text field, and the
    /// problem with its key under them. A click selects it and acts on it as Enter does, and a
    /// click inside the text field stays in the field.
    fn render_row(
        &self,
        index: usize,
        drawn: &Drawn,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let setting = drawn.setting;
        let selected = index == self.sheet.selected_index();
        let shown = match self.field_of(setting) {
            Some(field) => div()
                .debug_selector(|| "setting-field".into())
                .flex_1()
                .min_w_0()
                .text_color(look::hsla(theme.foreground))
                .capture_any_mouse_down(cx.listener(Self::press_in_field))
                // Kit's field lets a click through to the row, which would close the field.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // The text keeps to the right, where the row showed the value.
                .child(text_field::input(&field.input, window, cx).text_right()),
            None => render_value(&drawn.value, selected, theme, cx),
        };
        let line = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(ROW_GAP))
            .h(px(look::scaled(ROW_HEIGHT, cx)))
            .child(
                look::label_text(div(), cx)
                    .debug_selector(move || format!("setting-label-{}", setting.key()))
                    .flex_none()
                    .child(setting.label()),
            )
            .child(
                div()
                    .debug_selector(move || format!("setting-value-{}", setting.key()))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_end()
                    .child(shown),
            );
        let problem = self
            .sheet
            .problem(setting, drawn.problem.as_ref())
            .map(|problem| {
                div()
                    .pb(px(LIST_PADDING))
                    .text_color(look::hsla(theme.red()))
                    .child(SharedString::from(Arc::clone(problem)))
            });
        let row = div()
            .id(("setting", index))
            .debug_selector(move || format!("setting-{}", setting.key()))
            .flex()
            .flex_col()
            .px(px(ROW_PADDING));
        with_fill(row, selected, theme)
            .child(line)
            .children(problem)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    let row = Row::Setting(setting);
                    let input = if event.click_count > 1 {
                        Input::ClickAgain(row)
                    } else {
                        Input::Click(row)
                    };
                    view.answer(input, window, cx);
                }),
            )
    }

    /// The explanation under the list, which names the selected row's key and explains it.
    /// Its room for text, counted in the lines that GPUI draws it with, keeps the sheet's
    /// height as the selection moves. It grows past that room only when the sheet is too
    /// narrow for the text, so the text never runs under the button below it.
    fn render_explanation(&self, theme: &Theme, window: &Window, cx: &App) -> Div {
        let room = look::label_line_height(window, cx) * SETTINGS_EXPLANATION_LINES;
        let explanation = look::label_text(div(), cx)
            .flex_none()
            .px(px(QUERY_PADDING_X))
            .pt(px(LIST_PADDING))
            .min_h(px(room + LIST_PADDING))
            .text_color(look::hsla(theme.dim));
        match self.sheet.selected() {
            Row::Setting(setting) => explanation.child(
                div()
                    .debug_selector(|| "settings-explanation".into())
                    .child(
                        // The key is what a user types in the config file.
                        look::root_text(div(), cx)
                            .font_weight(CONFIG_KEY_WEIGHT)
                            .child(setting.key()),
                    )
                    .child(setting.explanation()),
            ),
            Row::OpenConfig => explanation.child(OPEN_CONFIG_EXPLANATION),
        }
    }
}

/// What a row shows at its right. A choice shows all its values while the row is selected,
/// with the current one in the text color. Otherwise the row shows its value, dim when it is
/// the default. A selected text shows the key that edits it.
fn render_value(value: &Value, selected: bool, theme: &Theme, cx: &App) -> Div {
    let color = |strong: bool| look::hsla(if strong { theme.foreground } else { theme.dim });
    let line = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(ROW_GAP))
        .min_w_0();
    match &value.shown {
        Shown::Choice { options, current } if selected => line.children(
            options
                .iter()
                .enumerate()
                .map(|(index, option)| look::option_label(index == *current, theme).child(*option)),
        ),
        Shown::Choice { options, current } => line.child(
            div()
                .text_color(color(!value.is_default))
                .child(options.get(*current).copied().unwrap_or_default()),
        ),
        Shown::Text(text) => {
            let key = selected
                .then(|| palette_key(Command::PaletteRun, cx))
                .flatten();
            line.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(color(!value.is_default))
                    .child(SharedString::from(Arc::clone(text))),
            )
            .children(key.map(|key| look::key_caps(&key, CapsOn::Surface, cx)))
        }
    }
}

/// The key that the config file binds to one of the palette's commands, which the sheet takes
/// too.
fn palette_key(command: Command, cx: &App) -> Option<crate::config::KeyLabel> {
    settings::config(cx).key_label(command, Platform::current())
}

/// The sheet answers a key from the text of the open field and the config file, which the
/// view reads, and its answer may open a field, which takes the window.
impl ListView for SettingsView {
    fn carry_out(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        self.answer(Input::Key(key), window, cx);
    }
}

/// The sheet's keyboard is its query field, and a row's field while it is edited.
impl Focusable for SettingsView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = look::theme(cx).clone();
        let rows: Vec<Stateful<Div>> = self
            .sheet
            .rows()
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                Row::Setting(setting) => Some((index, self.drawn(*setting)?)),
                Row::OpenConfig => None,
            })
            .map(|(index, drawn)| self.render_row(index, drawn, &theme, window, cx))
            .collect();
        let dismiss = palette_key(Command::PaletteDismiss, cx);
        let close = Button::new(ButtonWeight::Gray, "Close")
            .with_key(dismiss.as_ref())
            .render(cx)
            .debug_selector(|| "settings-close".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss)),
            );
        // The keyboard reaches the button after the last setting, and the text color shows it
        // there.
        let open_config_selected = self.sheet.selected() == Row::OpenConfig;
        let open_config_weight = if open_config_selected {
            ButtonWeight::Gray
        } else {
            ButtonWeight::Plain
        };
        let open_config = Button::new(open_config_weight, "Open the config file")
            .render(cx)
            .debug_selector(|| "settings-open-config".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::OpenConfig)),
            );
        let note = rows
            .is_empty()
            .then_some(SharedString::new_static("No setting matches"));
        list_box(cx)
            .debug_selector(|| "settings-sheet".into())
            .map(|sheet| with_list_keys(sheet, cx))
            .max_h_full()
            .child(
                query_line(
                    &self.query,
                    None,
                    Some(close.into_any_element()),
                    window,
                    cx,
                )
                .flex_none(),
            )
            .child(
                rows_column(rows, note, &theme, cx)
                    .id("settings-rows")
                    .min_h_0()
                    .overflow_y_scroll(),
            )
            .child(self.render_explanation(&theme, window, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(px(look::bar_height(cx)))
                    .child(open_config),
            )
    }
}
