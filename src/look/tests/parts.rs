//! The sizes of the parts that the views draw with, in a window that draws each of them with
//! the platform's fonts at font size 12 and 16.

use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    TestAppContext, TestDispatcher, VisualTestContext, Window, div,
};

use super::*;
use crate::command::Platform;
use crate::config::{Config, key_label};
use crate::look::parts::controls::{
    SegmentsHeight, segment, segments, stepper, stepper_step, switch,
};
use crate::settings;

/// The four weights in the order the window draws them.
const WEIGHTS: [ButtonWeight; 4] = [
    ButtonWeight::Filled,
    ButtonWeight::Tinted,
    ButtonWeight::Gray,
    ButtonWeight::Plain,
];

/// A view that draws every part, each with a debug selector.
struct Parts {
    key: KeyLabel,
}

impl Parts {
    fn button(&self, weight: ButtonWeight) -> Button<'_> {
        Button::new(weight, "Copy path")
            .with_icon(Icon::Copy)
            .with_key(Some(&self.key))
    }
}

impl Render for Parts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dim = hsla(theme(cx).dim);
        root_text(div(), cx)
            .flex()
            .flex_col()
            .items_start()
            .children(WEIGHTS.into_iter().enumerate().map(|(index, weight)| {
                self.button(weight)
                    .render(cx)
                    .debug_selector(move || format!("button-{index}"))
            }))
            .child(
                Button::icon_only(ButtonWeight::Plain, Icon::Close)
                    .render(cx)
                    .debug_selector(|| "square".into()),
            )
            .child(key_caps(&self.key, CapsOn::Surface, cx).debug_selector(|| "caps".into()))
            .child(switch(true, cx).debug_selector(|| "switch-on".into()))
            .child(
                segments(
                    SegmentsHeight::Control,
                    [
                        segment("Files", true, cx).debug_selector(|| "segment-0".into()),
                        segment("Changes", false, cx),
                    ],
                    cx,
                )
                .debug_selector(|| "segments".into()),
            )
            .child(
                segments(SegmentsHeight::InRow, [segment("Light", true, cx)], cx)
                    .debug_selector(|| "segments-in-row".into()),
            )
            .child(
                stepper(
                    stepper_step(Icon::Minus, cx).debug_selector(|| "minus".into()),
                    "12",
                    stepper_step(Icon::Plus, cx),
                    cx,
                )
                .debug_selector(|| "stepper".into()),
            )
            .child(
                div()
                    .flex()
                    .children(Icon::ALL.map(|shown| crate::look::parts::icon(shown, dim, cx))),
            )
    }
}

/// A window that draws `Parts` at `font_size`, with the key `⇧⌘C` on macOS and `Ctrl+Shift+C`
/// elsewhere.
fn parts_window(font_size: f32, cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| {
        let config = format!("[font]\nsize = {font_size}");
        settings::apply(Config::parse(&config, Platform::current()), cx);
    });
    let key = key_label("secondary-shift-c", Platform::current());
    let (_, cx) = cx.add_window_view(|_, _| Parts { key });
    cx
}

fn app() -> TestAppContext {
    TestAppContext::build_with_text_system(TestDispatcher::new(0), None, crate::test_text_system())
}

fn drawn(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<gpui::Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

fn assert_near(actual: gpui::Pixels, wanted: f32, what: &str) {
    let actual = f32::from(actual);
    assert!(
        (actual - wanted).abs() < 0.01,
        "{what} is {actual}, not {wanted}"
    );
}

/// The sizes of the font size: a control, a control in a row and a key cap.
fn sizes(font_size: f32) -> (f32, f32, f32) {
    let scaled = |at_default: f32| (at_default * font_size / 12.).round();
    (scaled(28.), scaled(24.), scaled(18.))
}

#[test]
fn every_button_is_a_control_high_and_as_wide_as_it_measures() {
    for font_size in [12., 16.] {
        let mut app = app();
        let cx = parts_window(font_size, &mut app);
        let (control, _, _) = sizes(font_size);
        for (index, weight) in WEIGHTS.into_iter().enumerate() {
            let bounds = drawn(format!("button-{index}").leak(), cx);
            let at = format!("{weight:?} at {font_size}");
            assert_near(bounds.size.height, control, &at);
            let key = key_label("secondary-shift-c", Platform::current());
            let measured = cx.update(|window, cx| {
                Button::new(weight, "Copy path")
                    .with_icon(Icon::Copy)
                    .with_key(Some(&key))
                    .width(window, cx)
            });
            assert!(
                (f32::from(bounds.size.width) - measured).abs() < 0.5,
                "{at} is {:?} wide, measured {measured}",
                bounds.size.width
            );
        }
        let square = drawn("square", cx);
        assert_near(square.size.width, control, "a button with only an icon");
        assert_near(square.size.height, control, "a button with only an icon");
    }
}

#[test]
fn key_caps_are_one_cap_per_modifier_and_one_for_the_key() {
    for font_size in [12., 16.] {
        let mut app = app();
        let cx = parts_window(font_size, &mut app);
        let (_, _, cap) = sizes(font_size);
        let caps = drawn("caps", cx);
        assert_near(caps.size.height, cap, "the caps' height");
        let key = key_label("secondary-shift-c", Platform::current());
        let measured = cx.update(|window, cx| key_caps_width(&key, window, cx));
        assert!((f32::from(caps.size.width) - measured).abs() < 0.5);
        // Three caps of at least a cap's height, 2 apart.
        assert!(f32::from(caps.size.width) >= 3. * cap + 4.);
    }
}

#[test]
fn the_switch_is_20_high_and_its_knob_sits_2_inside_it() {
    let mut app = app();
    let cx = parts_window(12., &mut app);
    let on = drawn("switch-on", cx);
    let knob = drawn("switch-knob", cx);
    assert_near(on.size.height, 20., "the switch's height");
    assert_near(on.size.width, 32., "the switch's width");
    assert_near(knob.size.width, 16., "the knob");
    assert_near(knob.top() - on.top(), 2., "the knob's inset");
    assert_near(on.right() - knob.right(), 2., "the knob of an on switch");
}

#[test]
fn a_switch_of_segments_is_a_control_high_with_its_segments_2_inside_and_24_in_a_row() {
    for font_size in [12., 16.] {
        let mut app = app();
        let cx = parts_window(font_size, &mut app);
        let (control, row_control, _) = sizes(font_size);
        let segments = drawn("segments", cx);
        let first = drawn("segment-0", cx);
        assert_near(segments.size.height, control, "the switch of segments");
        assert_near(
            first.left() - segments.left(),
            2.,
            "the first segment's inset",
        );
        assert_near(first.top() - segments.top(), 2., "the first segment's top");
        let in_row = drawn("segments-in-row", cx);
        assert_near(
            in_row.size.height,
            row_control,
            "a switch of segments in a row",
        );
        let stepper = drawn("stepper", cx);
        let minus = drawn("minus", cx);
        assert_near(stepper.size.height, row_control, "the stepper");
        assert_near(minus.size.width, row_control, "the stepper's minus");
    }
}
