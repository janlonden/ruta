//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown). This file holds the
//! helpers, and each child the tests of one part: `rendered` its look, the scroll keys and the
//! selection, `source` the switch to the source, `links` the links, `images` the images and
//! `blocks` the boxes of a table, a code block, frontmatter, a quote and a rule.

use gpui::{Pixels, Point, Rgba, WindowAppearance, point};

use super::sidebar::entries;
use super::*;

mod blocks;
mod images;
mod links;
mod rendered;
mod source;

/// Waits for the file tree to list `files`, and opens the first one, which is Markdown.
fn open_rendered(window: &WindowHandle<RutaWindow>, files: &[&str], cx: &mut VisualTestContext) {
    wait_for("the sidebar shows the files", cx, |cx| {
        entries(window, cx) == files
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
    wait_rendered(window, cx);
}

/// Waits for the preview to show Rendered Markdown with text in it.
fn wait_rendered(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    wait_for("the Markdown is rendered", cx, |cx| {
        rendered_text(window, cx).is_some_and(|text| !text.is_empty())
    });
}

/// The text that the preview's Rendered Markdown shows, or `None` without it.
fn rendered_text(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).rendered_text(cx))
        })
        .unwrap()
}

/// The left and the right end of the middle of the first line of the Rendered Markdown, a pixel
/// inside the bounds of its text.
fn first_line(cx: &mut VisualTestContext) -> (Point<Pixels>, Point<Pixels>) {
    let bounds = cx.debug_bounds("markdown-text").unwrap();
    let line = cx.update(|_, cx| crate::look::markdown_line_height(cx));
    let y = bounds.top() + px(line / 2.);
    (
        point(bounds.left() + px(1.), y),
        point(bounds.right() - px(1.), y),
    )
}

/// A window of `width` by 600 logical pixels with the sidebar, showing the rendered
/// `text` of the file `a.md`.
fn rendered_shot(
    name: &str,
    text: &str,
    width: f32,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
    rendered_shot_with(name, text, &[], width)
}

/// `rendered`, with more `files` beside `a.md`, each a path and its bytes.
fn rendered_shot_with(
    name: &str,
    text: &str,
    files: &[(&str, &[u8])],
    width: f32,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
    shot(name, text, files, width, WindowAppearance::Light)
}

/// `rendered`, in the light or the dark `appearance`.
fn rendered_shot_in(
    name: &str,
    text: &str,
    width: f32,
    appearance: WindowAppearance,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
    shot(name, text, &[], width, appearance)
}

/// `rendered_shot_with`, in `appearance`.
fn shot(
    name: &str,
    text: &str,
    files: &[(&str, &[u8])],
    width: f32,
    appearance: WindowAppearance,
) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
    let repo = testing::repo(name, &[("a.md", text)]);
    for (path, bytes) in files {
        testing::write_bytes(&repo, path, bytes);
    }
    let (mut cx, window) = open_headless(&repo, size(px(width), px(600.)), |this, _| this);
    cx.update_window(window.into(), |_, _, cx| {
        crate::look::follow_appearance(appearance, cx);
        cx.refresh_windows();
    })
    .unwrap();
    wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
        this.sidebar(cx).location().is_some()
    });
    dispatch(&mut cx, window, crate::actions::ShowFileTree);
    dispatch(&mut cx, window, crate::actions::OpenEntry);
    wait_until("the Markdown renders", &mut cx, window, |this, cx| {
        this.preview()
            .and_then(|view| view.read(cx).rendered_text(cx))
            .is_some_and(|text| !text.is_empty())
    });
    let image = screenshot(&mut cx, window);
    dump(&image, name);
    (cx, window, image)
}

/// A pixel of text in the text color or close to it.
fn dark(pixel: Rgb) -> bool {
    pixel.r < 110 && pixel.g < 110 && pixel.b < 110
}

/// Whether `pixel` is within a step of rounding of `color`.
fn near(color: Rgba) -> impl Fn(Rgb) -> bool {
    let channel = |value: f32| (value * 255.).round() as i32;
    let [r, g, b] = [channel(color.r), channel(color.g), channel(color.b)];
    move |pixel: Rgb| {
        (i32::from(pixel.r) - r).abs() <= 2
            && (i32::from(pixel.g) - g).abs() <= 2
            && (i32::from(pixel.b) - b).abs() <= 2
    }
}
