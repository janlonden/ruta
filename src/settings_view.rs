//! The settings sheet over the grid, from `docs/design.md`, section "Settings sheet". This
//! module is in the shell. The view shows the rows of `settings_sheet` and takes the keys and
//! clicks, writes a changed value through `settings::write`, and emits what the window carries
//! out: closing the sheet and opening the config file.

use std::sync::Arc;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, MouseButton,
    Render, SharedString, Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_kit::component::input::InputState;

use crate::actions::{Confirm, Dismiss, PALETTE_CONTEXT, SelectNext, SelectPrevious};
use crate::colors::Theme;
use crate::command::{Command, Platform};
use crate::list::{Key, List, Reply};
use crate::list_view::{QueryField, note_row, query_line};
use crate::look::{
    self, CONFIG_KEY_WEIGHT, ENTRY_CORNER_RADIUS, LIST_PADDING, PALETTE_WIDTH, PREVIEW_BAR_HEIGHT,
    QUERY_PADDING_X, ROW_GAP, ROW_HEIGHT, ROW_PADDING, SETTINGS_EXPLANATION_LINES,
};
use crate::settings::{self, Settings};
use crate::settings_sheet::{
    self, Commit, Defaults, OPEN_CONFIG_EXPLANATION, Row, Setting, Sheet, Shown, Step, Value,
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
    /// Present while a row's text field has the keyboard.
    editing: Option<Editing>,
    /// Why the sheet didn't write the last text typed into a row, until that row writes.
    refused: Option<(Setting, String)>,
    /// The value and the problem of each setting, made when the sheet opens and again when the
    /// settings or a refused text change, so a frame draws them without making them.
    drawn: Vec<Drawn>,
    _settings: Subscription,
}

/// A setting's value and problem, as the sheet draws them.
struct Drawn {
    setting: Setting,
    value: Value,
    problem: Option<SharedString>,
}

/// The text field of a row while it is edited.
struct Editing {
    setting: Setting,
    /// The text the row showed when the field opened.
    shown: String,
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
                view.change_sheet(|sheet| sheet.with_query(query));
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
            editing: None,
            refused: None,
            drawn: Vec::new(),
            _settings: settings,
        };
        view.redraw(cx);
        view
    }

    /// Makes the value and the problem of each setting again from the settings and the
    /// refused text, and draws them.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        let config = settings::config(cx);
        let problems = settings::problems(cx);
        let refused = self.refused.as_ref();
        self.drawn = Setting::ALL
            .into_iter()
            .map(|setting| {
                let problem = match refused {
                    Some((refused, problem)) if *refused == setting => Some(problem.as_str()),
                    Some(_) | None => settings_sheet::problem(setting, problems),
                };
                Drawn {
                    setting,
                    value: settings_sheet::value(setting, config, &self.defaults),
                    problem: problem.map(|problem| SharedString::from(problem.to_string())),
                }
            })
            .collect();
        cx.notify();
    }

    /// Records why the sheet didn't write the text typed into a row, or that it wrote one.
    fn refuse(&mut self, refused: Option<(Setting, String)>, cx: &mut Context<Self>) {
        self.refused = refused;
        self.redraw(cx);
    }

    fn drawn(&self, setting: Setting) -> Option<&Drawn> {
        self.drawn.iter().find(|drawn| drawn.setting == setting)
    }

    /// The rows that match the query, and the selected one.
    #[cfg(all(test, unix))]
    pub(crate) fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Whether a row's text field has the keyboard.
    #[cfg(all(test, unix))]
    pub(crate) fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    /// The problem shown next to the row of `setting`: why the sheet didn't write the text
    /// typed into it, or the config check's problem with its key.
    #[cfg(all(test, unix))]
    pub(crate) fn problem(&self, setting: Setting) -> Option<&str> {
        self.drawn(setting)?.problem.as_deref()
    }

    /// Replaces the sheet with the one that `change` returns. The sheet is lent out for the
    /// call, as `list_view::take_key` lends a list.
    fn change_sheet(&mut self, change: impl FnOnce(Sheet) -> Sheet) {
        self.sheet = change(std::mem::take(&mut self.sheet));
    }

    /// Hands `key` to the sheet and carries out its reply. While a text field is open, Enter
    /// closes it with a write and Esc without one, and an arrow key writes it and moves on, as
    /// a click elsewhere does.
    fn take_key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            match key {
                Key::Confirm => return self.close_field(window, cx),
                Key::Dismiss => return self.cancel_field(window, cx),
                Key::Next | Key::Previous => self.close_field(window, cx),
            }
        }
        let (sheet, reply) = std::mem::take(&mut self.sheet).take(key);
        self.sheet = sheet;
        match reply {
            Reply::Ignored => {}
            Reply::Changed => cx.notify(),
            Reply::Chosen(row) => self.enter(row, window, cx),
            Reply::Dismissed => cx.emit(SettingsEvent::Dismiss),
        }
    }

    /// Does what Enter or a click on `row` asks.
    fn enter(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        match settings_sheet::enter(row, settings::config(cx)) {
            Step::Write(setting, written) => {
                self.refuse(None, cx);
                settings::write(setting.key(), written, cx);
            }
            Step::Edit(setting) => self.open_field(setting, window, cx),
            Step::ChooseTheme(appearance) => cx.emit(SettingsEvent::ChooseTheme(appearance)),
            Step::OpenConfig => cx.emit(SettingsEvent::OpenConfig),
        }
        cx.notify();
    }

    /// Puts a text field with the value of `setting` in its row, with the text selected so
    /// typing replaces it, and gives it the keyboard.
    fn open_field(&mut self, setting: Setting, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self
            .drawn(setting)
            .map_or_else(String::new, |drawn| drawn.value.as_text().to_string());
        let input = text_field::new(&shown, "", window, cx);
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        let focus_handle = input.read(cx).focus_handle(cx);
        // The field writes when the keyboard leaves it, such as for a click elsewhere.
        let blur = cx.on_blur(&focus_handle, window, |view, window, cx| {
            view.close_field(window, cx);
        });
        self.editing = Some(Editing {
            setting,
            shown,
            input,
            _blur: blur,
        });
    }

    /// Closes the open text field and gives the keyboard back to the query. The field writes
    /// its text, unless it is the value the row showed or a text that the sheet refuses.
    fn close_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else {
            return;
        };
        let typed = editing.input.read(cx).value();
        match settings_sheet::commit(editing.setting, &typed, &editing.shown) {
            Commit::Unchanged => {}
            Commit::Write(written) => {
                self.refuse(None, cx);
                settings::write(editing.setting.key(), written, cx);
            }
            Commit::Refused(problem) => self.refuse(Some((editing.setting, problem)), cx),
        }
        self.query.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Closes the open text field without a write.
    fn cancel_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.query.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    /// The row of `setting` at `index`: its label, its value or its text field, and the
    /// problem with its key under them. A click selects it and acts on it as Enter does.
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
        let shown = match self
            .editing
            .as_ref()
            .filter(|editing| editing.setting == setting)
        {
            Some(editing) => div()
                .debug_selector(|| "setting-field".into())
                .flex_1()
                .min_w_0()
                .text_color(look::hsla(theme.foreground))
                // The text keeps to the right, where the row showed the value.
                .child(text_field::input(&editing.input, window, cx).text_right()),
            None => render_value(&drawn.value, selected, theme, cx),
        };
        let line = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(ROW_GAP))
            .h(px(look::scaled(ROW_HEIGHT, cx)))
            .child(
                div()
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
        let problem = drawn.problem.clone().map(|problem| {
            div()
                .pb(px(LIST_PADDING))
                .text_color(look::hsla(theme.red()))
                .child(problem)
        });
        let fill = look::selection(theme, theme.box_background);
        div()
            .id(("setting", index))
            .debug_selector(move || format!("setting-{}", setting.key()))
            .flex()
            .flex_col()
            .px(px(ROW_PADDING))
            .rounded(px(ENTRY_CORNER_RADIUS))
            .cursor_pointer()
            .hover(move |row| row.bg(fill))
            .when(selected, |row| row.bg(fill))
            .child(line)
            .children(problem)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, window, cx| {
                    view.close_field(window, cx);
                    view.change_sheet(|sheet| sheet.select(Row::Setting(setting)));
                    view.enter(Row::Setting(setting), window, cx);
                }),
            )
    }

    /// The explanation under the list, which names the selected row's key and explains it.
    /// Its room for text, counted in the lines that GPUI draws it with, keeps the sheet's
    /// height as the selection moves. It grows past that room only when the sheet is too
    /// narrow for the text, so the text never runs under the pill below it.
    fn render_explanation(&self, theme: &Theme, window: &Window, cx: &App) -> Div {
        let room = look::text_line_height(window, cx) * SETTINGS_EXPLANATION_LINES;
        let explanation = div()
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
                        div()
                            .text_color(look::hsla(theme.foreground))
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
            .children(key.map(|key| look::key_label(&key, theme, cx)))
        }
    }
}

/// The key that the config file binds to one of the palette's commands, which the sheet takes
/// too.
fn palette_key(command: Command, cx: &App) -> Option<crate::config::KeyLabel> {
    settings::config(cx).key_label(command, Platform::current())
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
        let close = look::box_pill("Close", dismiss.as_ref(), &theme, cx)
            .debug_selector(|| "settings-close".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Dismiss)),
            );
        // The keyboard reaches the pill after the last setting, and the text color shows it
        // there.
        let open_config_selected = self.sheet.selected() == Row::OpenConfig;
        let open_config = look::box_pill("Open the config file", None, &theme, cx)
            .debug_selector(|| "settings-open-config".into())
            .when(open_config_selected, |pill| {
                pill.text_color(look::hsla(theme.foreground))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::OpenConfig)),
            );
        look::box_over_grid(cx)
            .debug_selector(|| "settings-sheet".into())
            .key_context(PALETTE_CONTEXT)
            .map(text_field::with_field_events)
            .on_action(cx.listener(|view, _: &Confirm, window, cx| {
                view.take_key(Key::Confirm, window, cx);
            }))
            .on_action(cx.listener(|view, _: &Dismiss, window, cx| {
                view.take_key(Key::Dismiss, window, cx);
            }))
            .on_action(cx.listener(|view, _: &SelectNext, window, cx| {
                view.take_key(Key::Next, window, cx);
            }))
            .on_action(cx.listener(|view, _: &SelectPrevious, window, cx| {
                view.take_key(Key::Previous, window, cx);
            }))
            .w(px(look::scaled(PALETTE_WIDTH, cx)))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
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
                div()
                    .id("settings-rows")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(LIST_PADDING))
                    .when(rows.is_empty(), |list| {
                        list.child(note_row("No setting matches".into(), &theme, cx))
                    })
                    .children(rows),
            )
            .child(self.render_explanation(&theme, window, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(px(look::scaled(PREVIEW_BAR_HEIGHT, cx)))
                    .child(open_config),
            )
    }
}
