//! The rows of the settings in the command palette, their controls and text fields, and the
//! footer of the scope Settings, from `docs/design.md`, section "Settings". This module is in
//! the shell. The view hands the palette each key, click and blur on the settings with the text
//! of the open field, and carries out the answer: it writes a value through `settings::write`,
//! opens or drops the field, and emits what the window carries out.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, Context, Div, Entity, Focusable, MouseButton, MouseDownEvent, SharedString, Stateful,
    Subscription, TextAlign, Window, div, prelude::*, px,
};
use gpui_kit::component::input::InputState;

use super::{
    PaletteEvent, PaletteView, SCOPE_KEYS, footer_height, icon_of, room_for_rows, row_of_keys,
    rows_that_fit,
};
use crate::colors::Theme;
use crate::command::Command;
use crate::list_view::with_fill;
use crate::look::parts::{controls, icon};
use crate::look::{
    self, CONFIG_KEY_WEIGHT, Icon, LIST_PADDING, PADDING, PALETTE_PART_GAP, PALETTE_ROW_HEIGHT,
    PALETTE_ROW_PADDING, SETTINGS_EXPLANATION_LINES, TEXT_WEIGHT,
};
use crate::palette::Target;
use crate::settings;
use crate::settings_scope::{
    Answer, Drawn, Input, OPEN_CONFIG_EXPLANATION, Part, Row, Setting, Shown, Step, drawn_of,
};
use crate::text_field;

/// The text field of a row of the settings while it is edited.
pub(super) struct Field {
    input: Entity<InputState>,
    _blur: Subscription,
}

impl PaletteView {
    /// Makes the value and the config check's problem of each setting again from the settings,
    /// and draws them. The palette drops the refusals that the change makes stale.
    pub(super) fn redraw(&mut self, cx: &mut Context<Self>) {
        let drawn = Drawn::all(settings::config(cx), settings::problems(cx), &self.defaults);
        self.palette = std::mem::take(&mut self.palette).reloaded(&self.drawn, &drawn);
        self.drawn = drawn;
        cx.notify();
    }

    /// Whether a row's text field has the keyboard.
    #[cfg(all(test, unix))]
    pub(crate) fn is_editing(&self) -> bool {
        self.field.is_some()
    }

    /// The problem shown under the row of `setting`: why the palette didn't write the text
    /// typed into it, or the config check's problem with its key.
    #[cfg(all(test, unix))]
    pub(crate) fn problem(&self, setting: Setting) -> Option<&str> {
        self.shown_problem(setting).map(AsRef::as_ref)
    }

    /// Hands `input` to the palette with the text of the open field, and carries out its
    /// answer.
    pub(super) fn answer(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self
            .field
            .as_ref()
            .map(|field| field.input.read(cx).value());
        // The palette is lent out for the call, as `list_view::take_key` lends a list.
        let (palette, Answer { field, step }) = std::mem::take(&mut self.palette).answer(
            input,
            typed.as_deref().unwrap_or_default(),
            settings::config(cx),
            &self.defaults,
        );
        self.palette = palette;
        // The field goes before the query takes the keyboard back, and its blur with it, so
        // the blur isn't a second input.
        if self.palette.settings().editing().is_none() && self.field.take().is_some() {
            self.query.focus_handle(cx).focus(window, cx);
        }
        if let Some((setting, written)) = field {
            settings::write(setting.key(), written, cx);
        }
        match step {
            Step::Redraw => {}
            Step::Write(setting, written) => settings::write(setting.key(), written, cx),
            Step::Edit(_) => self.open_field(window, cx),
            Step::ChooseTheme(appearance) => cx.emit(PaletteEvent::ChooseTheme(appearance)),
            Step::OpenConfig => cx.emit(PaletteEvent::Run(Target::Command(Command::OpenConfig))),
            Step::Dismiss => cx.emit(PaletteEvent::Dismiss),
        }
        cx.notify();
    }

    /// Writes the open field as the keyboard leaving it does, before the palette closes or
    /// shows another scope, which would drop the field.
    pub(crate) fn write_open_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.field.is_some() {
            self.answer(Input::Blur, window, cx);
        }
    }

    /// Puts a text field in place of the value of the row that is edited, with the value
    /// selected so typing replaces it, and gives it the keyboard. A field that was open goes,
    /// and its blur with it.
    fn open_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, shown)) = self.palette.settings().editing() else {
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
        let (palette, takes) = std::mem::take(&mut self.palette).press_in_field(again);
        self.palette = palette;
        if !takes {
            cx.stop_propagation();
        }
    }

    /// The open text field, when it is the one of the row of `setting`.
    fn field_of(&self, setting: Setting) -> Option<&Field> {
        let (edited, _) = self.palette.settings().editing()?;
        self.field.as_ref().filter(|_| edited == setting)
    }

    /// The row of the settings `row` at `index` of the rows: its icon one inset from the box's
    /// edge, its label, its control ending one inset from the box's edge, and the problem with
    /// its key under them. A click selects it and acts on it as Enter does, and a click on a
    /// segment or a step acts on that part.
    pub(super) fn render_setting(
        &self,
        index: usize,
        selected: bool,
        row: Row,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (lead, label, control, problem) = match row {
            Row::Setting(setting) => {
                let drawn = drawn_of(&self.drawn, setting);
                let control = drawn.map(|drawn| self.render_control(drawn, theme, window, cx));
                let problem = drawn.and_then(|_| {
                    self.shown_problem(setting).map(|problem| {
                        look::label_text(div(), cx)
                            .debug_selector(move || format!("setting-problem-{}", setting.key()))
                            .pl(px(look::icon_size(cx) + PALETTE_PART_GAP))
                            .pb(px(PALETTE_ROW_PADDING))
                            .text_color(look::hsla(theme.red()))
                            .child(SharedString::from(Arc::clone(problem)))
                    })
                });
                (Some(Icon::Sliders), setting.label(), control, problem)
            }
            Row::OpenConfig => (
                icon_of(Target::Command(Command::OpenConfig)),
                Command::OpenConfig.label(),
                None,
                None,
            ),
        };
        let key = match row {
            Row::Setting(setting) => setting.key(),
            Row::OpenConfig => "config",
        };
        let dim = look::hsla(theme.dim);
        let line = div()
            .flex()
            .items_center()
            .gap(px(PALETTE_PART_GAP))
            .h(px(look::scaled(PALETTE_ROW_HEIGHT, cx)))
            .child(
                div()
                    .debug_selector(move || format!("palette-lead-{index}"))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .w(px(look::icon_size(cx)))
                    .children(lead.map(|shown| icon(shown, dim, cx))),
            )
            .child(
                look::label_text(div(), cx)
                    .debug_selector(move || format!("setting-label-{key}"))
                    .flex_none()
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_end()
                    .children(control),
            );
        let row_element = div()
            .id(("palette-row", index))
            .debug_selector(move || format!("palette-row-{index}"))
            .flex()
            .flex_col()
            .px(px(PALETTE_ROW_PADDING));
        with_fill(row_element, selected, theme)
            .child(line)
            .children(problem)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    let input = if event.click_count > 1 {
                        Input::ClickAgain(row)
                    } else {
                        Input::Click(row)
                    };
                    view.answer(input, window, cx);
                }),
            )
    }

    /// The control of a setting's value, or its text field while it is edited. A value that
    /// the config file leaves out is dim.
    fn render_control(
        &self,
        drawn: &Drawn,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let setting = drawn.setting;
        let key = setting.key();
        let color = look::hsla(if drawn.value.is_default {
            theme.dim
        } else {
            theme.foreground
        });
        let field = self.field_of(setting);
        let text = |text: &Arc<str>| {
            div()
                .debug_selector(move || format!("setting-value-{key}"))
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(SharedString::from(Arc::clone(text)))
        };
        let control = match (&drawn.value.shown, field) {
            // The field takes the value's place between minus and plus, as wide as its text and
            // at least as wide as the stepper's value, with the text in its middle as the stepper
            // shows the value. It narrows to the room beside the label, and its text scrolls. A
            // press on a step goes to the row, which writes the field.
            (Shown::Number(_), Some(field)) => {
                let typed = field.input.read(cx).value();
                let text = controls::stepper_value_width(&typed, window, cx);
                let least = controls::row_control_height(cx);
                let (width, align) = if text < least {
                    (least, TextAlign::Center)
                } else {
                    (text, TextAlign::Right)
                };
                controls::stepper(
                    controls::stepper_step(Icon::Minus, cx).flex_none(),
                    Self::render_setting_field(field, align, theme, window, cx)
                        .flex_shrink_1()
                        .w(px(width)),
                    controls::stepper_step(Icon::Plus, cx).flex_none(),
                    cx,
                )
                .flex_shrink_1()
                .min_w_0()
            }
            // The text keeps to the right, where the row showed the value.
            (_, Some(field)) => controls::value_box(
                Self::render_setting_field(field, TextAlign::Right, theme, window, cx).flex_1(),
                false,
                cx,
            )
            .flex_1(),
            (Shown::Switch(on), None) => controls::switch(*on, cx),
            (Shown::Choice { options, current }, None) => controls::segments(
                controls::SegmentsHeight::InRow,
                options.iter().enumerate().map(|(position, option)| {
                    let segment = controls::segment(*option, position == *current, cx)
                        .debug_selector(move || format!("setting-segment-{key}-{option}"));
                    let segment = if position == *current {
                        segment.text_color(color)
                    } else {
                        segment
                    };
                    Self::on_part(segment, setting, Part::Choice(position), cx)
                }),
                cx,
            ),
            (Shown::Number(number), None) => controls::stepper(
                Self::on_part(
                    controls::stepper_step(Icon::Minus, cx)
                        .debug_selector(move || format!("setting-minus-{key}")),
                    setting,
                    Part::Minus,
                    cx,
                ),
                text(number),
                Self::on_part(
                    controls::stepper_step(Icon::Plus, cx)
                        .debug_selector(move || format!("setting-plus-{key}")),
                    setting,
                    Part::Plus,
                    cx,
                ),
                cx,
            ),
            (Shown::Text(value), None) => controls::value_box(text(value), false, cx),
            (Shown::Theme(name), None) => controls::value_box(text(name), true, cx),
        };
        control.debug_selector(move || format!("setting-control-{key}"))
    }

    /// The open text field `field` with its value aligned as `align` says, which the caller
    /// places where the row showed the value.
    fn render_setting_field(
        field: &Field,
        align: TextAlign,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .debug_selector(|| "setting-field".into())
            .min_w_0()
            .text_color(look::hsla(theme.foreground))
            .capture_any_mouse_down(cx.listener(Self::press_in_field))
            // Kit's field lets a click through to the row, which would close the field.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(text_field::input(&field.input, window, cx).text_align(align))
    }

    /// `element` on which a left press acts on `part` of the control of `setting`, and not on
    /// the row.
    fn on_part(element: Div, setting: Setting, part: Part, cx: &Context<Self>) -> Div {
        element.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let input = if event.click_count > 1 {
                    Input::PartAgain(setting, part)
                } else {
                    Input::Part(setting, part)
                };
                view.answer(input, window, cx);
            }),
        )
    }

    /// The footer of the scope Settings: the selected row's config key in the one font and its
    /// explanation, then the row of keys that the other scopes show. The explanation's room
    /// counts the key's line and the explanation's lines that GPUI draws it with, so it keeps
    /// the box's height as the selection moves. It grows past that room only when the box is
    /// too narrow for the text.
    pub(super) fn render_footer_of_settings(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> Div {
        let room = look::label_text(div(), cx)
            .flex_none()
            .px(px(PADDING))
            .py(px(PALETTE_PART_GAP))
            .min_h(px(least_explanation_height(window, cx)))
            .text_color(look::hsla(theme.dim));
        let explanation = div().debug_selector(|| "settings-explanation".into());
        let room = match self.palette.selected_setting() {
            Some(Row::Setting(setting)) => room.child(
                explanation
                    .child(
                        // The key is what a user types in the config file.
                        look::root_text(div(), cx)
                            .text_color(look::hsla(theme.foreground))
                            .font_weight(CONFIG_KEY_WEIGHT)
                            .child(setting.key()),
                    )
                    .child(setting.explanation()),
            ),
            Some(Row::OpenConfig) => room.child(explanation.child(OPEN_CONFIG_EXPLANATION)),
            None => room,
        };
        div()
            .debug_selector(|| "palette-footer".into())
            .flex_none()
            .flex()
            .flex_col()
            .child(room)
            .child(row_of_keys(&SCOPE_KEYS, theme, cx))
    }
}

/// The least height of the footer of Settings: room for the config key and two lines of its
/// explanation, so the box keeps its height as the selection moves.
fn least_explanation_height(window: &Window, cx: &App) -> f32 {
    look::label_line_height(window, cx) * SETTINGS_EXPLANATION_LINES + 2. * PALETTE_PART_GAP
}

impl PaletteView {
    /// The height of the footer of Settings as `render_footer_of_settings` draws it: the row
    /// of keys under the explanation's least height, or under more where the box is too narrow
    /// for the selected row's explanation in two lines.
    pub(super) fn footer_of_settings_height(&self, window: &Window, cx: &App) -> f32 {
        let explanation = match self.palette.selected_setting() {
            Some(Row::Setting(setting)) => setting.explanation(),
            Some(Row::OpenConfig) => OPEN_CONFIG_EXPLANATION,
            None => "",
        };
        let width = crate::window::palette_box_width(window, cx) - 2. * PADDING;
        let lines = look::label_lines(explanation, TEXT_WEIGHT, width, window, cx);
        let key = match self.palette.selected_setting() {
            Some(Row::Setting(_)) => look::text_line_height(window, cx),
            Some(Row::OpenConfig) | None => 0.,
        };
        let drawn = key + lines as f32 * look::label_line_height(window, cx);
        least_explanation_height(window, cx).max(drawn + 2. * PALETTE_PART_GAP) + footer_height(cx)
    }

    /// The most rows of Settings that fit in the box in `window` beside what takes `beside` of
    /// its height, with the problems under those of them that show.
    pub(super) fn settings_rows_that_fit(&self, beside: f32, window: &Window, cx: &App) -> usize {
        let room = room_for_rows(beside, window, cx);
        let row = look::scaled(PALETTE_ROW_HEIGHT, cx);
        self.palette
            .most_settings_rows_where(rows_that_fit(beside, window, cx), |rows, shown| {
                rows as f32 * row + self.problems_height(shown, window, cx) <= room
            })
    }

    /// The height of the problems under the rows of the settings at `shown` in the rows that the
    /// query lists, as `render_setting` draws them. Each row that shows one is that much higher
    /// than a row.
    pub(super) fn problems_height(&self, shown: Range<usize>, window: &Window, cx: &App) -> f32 {
        let width = crate::window::palette_box_width(window, cx)
            - 2. * LIST_PADDING
            - 2. * PALETTE_ROW_PADDING
            - look::icon_size(cx)
            - PALETTE_PART_GAP;
        let line = look::label_line_height(window, cx);
        self.palette
            .settings()
            .rows()
            .get(shown)
            .unwrap_or_default()
            .iter()
            .filter_map(|row| match row {
                Row::Setting(setting) => self.shown_problem(*setting),
                Row::OpenConfig => None,
            })
            .map(|problem| {
                let lines = look::label_lines(problem, TEXT_WEIGHT, width, window, cx);
                lines as f32 * line + PALETTE_ROW_PADDING
            })
            .sum()
    }

    /// The problem that the row of `setting` shows: why the palette didn't write the text typed
    /// into it, or the config check's problem with its key.
    fn shown_problem(&self, setting: Setting) -> Option<&Arc<str>> {
        let checked = drawn_of(&self.drawn, setting)?.problem.as_ref();
        self.palette.settings().problem(setting, checked)
    }
}
