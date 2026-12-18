//! The controls that Ruta draws itself with sizes from the system: the switch, the switch of
//! segments and the stepper (`docs/design.md`, Look). GPUI Kit's own take no size from Ruta.
//! This module is in the shell.

use gpui::{
    App, BoxShadow, Div, FontWeight, IntoElement, ParentElement, Pixels, Styled, Window, div,
    point, prelude::*, px,
};

use super::super::{
    FILL_SHARE, GAP, TEXT_WEIGHT, hsla, label_text, label_width, scaled, text_width, theme,
};
use super::{CONTROL_CORNER, Icon, STRONG_FILL_SHARE, TINT_SHARE, control_height, fill, icon};

/// The height of a control inside a row at the default font size: the switch of segments in a
/// row and the stepper.
const ROW_CONTROL_HEIGHT: f32 = 24.;
/// The height of the switch at the default font size.
const SWITCH_HEIGHT: f32 = 20.;
/// The width of the switch as a multiple of its height.
const SWITCH_WIDTH_SCALE: f32 = 1.6;
/// The space between the switch's edge and its knob.
const SWITCH_INSET: f32 = 2.;
/// How opaque the shadow under the switch's knob and under the current segment is.
const RAISED_SHADOW_OPACITY: f32 = 0.3;
/// How far the shadow under the switch's knob and under the current segment falls, and how
/// far it blurs.
const RAISED_SHADOW_DROP: f32 = 1.;
/// The space between the edge of the switch of segments and its segments.
const SEGMENTS_INSET: f32 = 2.;
/// The corner of a segment, concentric with the control's corner at the inset between them.
const SEGMENT_CORNER: f32 = CONTROL_CORNER - SEGMENTS_INSET;
/// The space between a segment's left or right edge and its label.
const SEGMENT_PADDING_X: f32 = 8.;
/// The weight of the current segment's label.
const CURRENT_SEGMENT_WEIGHT: FontWeight = FontWeight::MEDIUM;
/// How much of the text color the current segment has over the box color in a dark theme. In
/// a light theme it has the box color, which is the brightest there.
const RAISED_SHARE_DARK: f32 = 0.16;
/// The space between the edge of a box of a value in a row and its text.
const VALUE_BOX_PADDING_X: f32 = SEGMENT_PADDING_X;
/// The space between the end of a box of a value in a row and the arrow at its end.
const VALUE_BOX_ARROW_PADDING: f32 = GAP;
/// The weight of the stepper's value.
const STEPPER_VALUE_WEIGHT: FontWeight = FontWeight::MEDIUM;

/// The height of a control inside a row: the stepper, a switch of segments in a row, a scope
/// in the row of scopes and a heading of the Command palette.
pub(crate) fn row_control_height(cx: &App) -> f32 {
    scaled(ROW_CONTROL_HEIGHT, cx)
}

/// The shadow under something raised over a control: the switch's knob and the current
/// segment.
fn raised_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: gpui::black().opacity(RAISED_SHADOW_OPACITY),
        offset: point(Pixels::ZERO, px(RAISED_SHADOW_DROP)),
        blur_radius: px(RAISED_SHADOW_DROP),
        spread_radius: Pixels::ZERO,
        inset: false,
    }]
}

/// The switch of an on or off value: the accent while on and a gray while off, with its knob
/// at the end of its state.
pub(crate) fn switch(on: bool, cx: &App) -> Div {
    let theme = theme(cx);
    let height = scaled(SWITCH_HEIGHT, cx);
    let width = (height * SWITCH_WIDTH_SCALE).round();
    let knob = height - 2. * SWITCH_INSET;
    let knob_left = if on {
        width - SWITCH_INSET - knob
    } else {
        SWITCH_INSET
    };
    div()
        .flex_none()
        .relative()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .cursor_pointer()
        .bg(if on {
            hsla(theme.accent)
        } else {
            fill(STRONG_FILL_SHARE, cx)
        })
        .child(
            div()
                .debug_selector(|| "switch-knob".into())
                .absolute()
                .top(px(SWITCH_INSET))
                .left(px(knob_left))
                .size(px(knob))
                .rounded_full()
                .bg(hsla(theme.brightest()))
                .shadow(raised_shadow()),
        )
}

/// How high a switch of segments is: a control high, as at the Sidebar's top, or a control
/// inside a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SegmentsHeight {
    Control,
    InRow,
}

/// A switch of segments with `segments` in it, each made by `segment`. The caller adds what a
/// click on a segment does.
pub(crate) fn segments(
    height: SegmentsHeight,
    segments: impl IntoIterator<Item = Div>,
    cx: &App,
) -> Div {
    let height = match height {
        SegmentsHeight::Control => control_height(cx),
        SegmentsHeight::InRow => row_control_height(cx),
    };
    label_text(div(), cx)
        .flex_none()
        .flex()
        .h(px(height))
        .p(px(SEGMENTS_INSET))
        .rounded(px(CONTROL_CORNER))
        .bg(fill(FILL_SHARE, cx))
        .children(segments)
}

/// The room for the segments in a switch of segments `width` wide.
pub(crate) fn segments_room(width: f32) -> f32 {
    width - 2. * SEGMENTS_INSET
}

/// The width of a segment whose label `label` shows whole, while it is `current` or not.
pub(crate) fn segment_width(label: &str, current: bool, window: &Window, cx: &App) -> f32 {
    let weight = if current {
        CURRENT_SEGMENT_WEIGHT
    } else {
        TEXT_WEIGHT
    };
    label_width(label, weight, window, cx).ceil() + 2. * SEGMENT_PADDING_X
}

/// A segment with `label`, raised while it is `current`.
pub(crate) fn segment(label: impl IntoElement, current: bool, cx: &App) -> Div {
    let theme = theme(cx);
    let segment = div()
        .flex()
        .items_center()
        .justify_center()
        .px(px(SEGMENT_PADDING_X))
        .rounded(px(SEGMENT_CORNER))
        .cursor_pointer()
        .child(label);
    if !current {
        return segment.text_color(hsla(theme.dim));
    }
    segment
        .bg(hsla(theme.raised(RAISED_SHARE_DARK)))
        .text_color(hsla(theme.foreground))
        .font_weight(CURRENT_SEGMENT_WEIGHT)
        .shadow(raised_shadow())
}

/// A scope in the Command palette's row of scopes, with `label`: tinted with the accent while
/// it shows, and dim with a gray fill under the pointer otherwise. The caller adds what a click
/// does.
pub(crate) fn scope(label: impl IntoElement, current: bool, cx: &App) -> Div {
    let theme = theme(cx);
    let scope = label_text(div(), cx)
        .flex_none()
        .flex()
        .items_center()
        .h(px(row_control_height(cx)))
        .px(px(SEGMENT_PADDING_X))
        .rounded(px(SEGMENT_CORNER))
        .cursor_pointer()
        .child(label);
    if current {
        return scope
            .bg(hsla(theme.accent).opacity(TINT_SHARE))
            .text_color(hsla(theme.accent))
            .font_weight(CURRENT_SEGMENT_WEIGHT);
    }
    let hover = fill(FILL_SHARE, cx);
    scope
        .text_color(hsla(theme.dim))
        .hover(move |style| style.bg(hover))
}

/// The stepper of a number: `minus`, `value` and `plus`, each step made by `stepper_step`. The
/// caller adds what a click on a step does.
pub(crate) fn stepper(minus: Div, value: impl IntoElement, plus: Div, cx: &App) -> Div {
    let height = px(row_control_height(cx));
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(height)
        .rounded(px(CONTROL_CORNER))
        .bg(fill(FILL_SHARE, cx))
        .child(minus)
        .child(
            div()
                .min_w(height)
                .flex()
                .justify_center()
                .font_weight(STEPPER_VALUE_WEIGHT)
                .child(value),
        )
        .child(plus)
}

/// The width of `value` as the stepper draws it. The value's text field is this wide, so the
/// value stays where the stepper showed it.
pub(crate) fn stepper_value_width(value: &str, window: &Window, cx: &App) -> f32 {
    text_width(value, STEPPER_VALUE_WEIGHT, window, cx)
}

/// A step of the stepper with `shown`, a minus or a plus.
pub(crate) fn stepper_step(shown: Icon, cx: &App) -> Div {
    let dim = hsla(theme(cx).dim);
    let hover = fill(STRONG_FILL_SHARE, cx);
    let height = px(row_control_height(cx));
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(height)
        .h_full()
        .rounded(px(CONTROL_CORNER))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(icon(shown, dim, cx))
}

/// A box of the row's fill a control of a row high, which holds a text value of a row of the
/// settings, or its text field. With `arrow` an arrow ends it, as on a theme's row, which opens
/// the themes.
pub(crate) fn value_box(value: impl IntoElement, arrow: bool, cx: &App) -> Div {
    let dim = hsla(theme(cx).dim);
    div()
        .flex()
        .items_center()
        .gap(px(GAP))
        .min_w_0()
        .h(px(row_control_height(cx)))
        .pl(px(VALUE_BOX_PADDING_X))
        .pr(px(if arrow {
            VALUE_BOX_ARROW_PADDING
        } else {
            VALUE_BOX_PADDING_X
        }))
        .rounded(px(CONTROL_CORNER))
        .bg(fill(FILL_SHARE, cx))
        .child(value)
        .children(arrow.then(|| icon(Icon::Right, dim, cx)))
}
