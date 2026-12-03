//! Rendered Markdown's look, its scroll keys and its selection.

use gpui::{FontWeight, Modifiers, MouseButton, Rgba, TestAppContext};

use super::super::sidebar::preview_has_keyboard;
use super::super::toolbar::app_with_real_text;
use super::*;
use crate::markdown_view::ScrollPosition;

#[gpui::test]
fn a_readme_from_the_file_tree_shows_as_rendered_markdown(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "markdown-readme",
        &[("README.md", "# Ruta\n\nA **grid** of terminals.\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    assert_eq!(
        rendered_text(&window, &mut cx).as_deref(),
        Some("Ruta\nA grid of terminals.\n")
    );
    assert!(matches!(
        preview(&window, &mut cx),
        Some(Preview::Markdown { .. })
    ));
    assert!(preview_has_keyboard(&window, &mut cx));
}

/// How far the Rendered Markdown has scrolled.
fn scrolled(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> ScrollPosition {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).markdown_scroll_position(cx))
        })
        .unwrap()
        .unwrap()
}

#[gpui::test]
fn the_keys_scroll_a_line_a_page_and_to_either_end(cx: &mut TestAppContext) {
    let text = "A paragraph.\n\n".repeat(300);
    let repo = testing::repo("markdown-scroll", &[("long.md", &text)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["long.md"], &mut cx);
    let line = cx.update(|_, cx| crate::look::font_size(cx) * crate::look::LINE_HEIGHT);
    let ScrollPosition {
        offset: top,
        end: bottom,
        page,
    } = scrolled(&window, &mut cx);
    assert_eq!(top, 0.);
    assert!(bottom > 3. * page && page > line, "{bottom} {page}");
    let after = |keys: &str, cx: &mut VisualTestContext| {
        press(keys, cx);
        scrolled(&window, cx).offset
    };
    assert_eq!(after("down", &mut cx), line);
    assert_eq!(after("down", &mut cx), 2. * line);
    assert_eq!(after("up", &mut cx), line);
    assert_eq!(after("home", &mut cx), 0.);
    assert_eq!(after("pagedown", &mut cx), page);
    assert_eq!(after("space", &mut cx), 2. * page);
    assert_eq!(after("pageup", &mut cx), page);
    assert_eq!(after("end", &mut cx), bottom);
    assert_eq!(after("up", &mut cx), bottom - line);
    assert_eq!(after("cmd-up", &mut cx), 0.);
    assert_eq!(after("cmd-down", &mut cx), bottom);
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[test]
fn the_mouse_selects_text_and_the_copy_key_copies_it_as_plain_text() {
    let mut app = app_with_real_text();
    let repo = testing::repo(
        "markdown-select",
        &[("a.md", "Plain **bold** and `code` text.\n")],
    );
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    let (from, to) = first_line(&mut cx);
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    press("cmd-c", &mut cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("Plain bold and code text."));
}

/// A Markdown file with each part that `docs/design.md` gives a look: frontmatter, headings,
/// a code block, a task list and HTML.
const SAMPLE: &str = "---
title: Ruta
tags: terminals
---

# Heading one

## Heading two

### Heading three

Body text with `inline code` and a [link](https://example.com).

```rust
fn main() {
    let answer = 42;
}
```

- [x] A done task
- [ ] An open task

<b>bold</b> and <span>a span</span>
";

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

#[test]
fn rendered_markdown_has_highlighted_code_frontmatter_tasks_and_html_as_source() {
    let (cx, window, image) = rendered_shot("shot-markdown", SAMPLE, 900.);
    let text = window
        .read_with(&cx, |this, cx| {
            this.preview().unwrap().read(cx).rendered_text(cx).unwrap()
        })
        .unwrap();
    // The frontmatter shows as its keys and values, without its fences.
    assert!(text.starts_with("title: Ruta\ntags: terminals\n"), "{text}");
    assert!(!text.contains("---"), "{text}");
    assert!(text.contains("A done task\nAn open task\n"), "{text}");
    assert!(
        text.contains("<b>bold</b> and <span>a span</span>"),
        "{text}"
    );
    // The code block has the colors of the text preview's highlighter.
    let keyword = window
        .read_with(&cx, |_, cx| {
            gpui_kit::component::Theme::global(cx)
                .highlight_theme
                .style("keyword")
                .and_then(|style| style.color)
        })
        .unwrap()
        .unwrap();
    assert!(area_has(
        &image,
        263.0..900.0,
        90.0..600.0,
        near(keyword.into())
    ));
}

#[test]
fn headings_one_and_two_are_larger_and_the_others_have_the_font_size() {
    let (_cx, _window, image) = rendered_shot(
        "shot-markdown-headings",
        "# HH\n\n## HH\n\n### HH\n\nHH\n",
        900.,
    );
    // The heights of the runs of rows with text on the sheet, from x = 288 to 869, between its
    // title row, which ends at y = 112, and its row of actions, which starts at y = 524: the
    // letters' cap heights.
    let rows: Vec<bool> = (117 * SCALE as u32..520 * SCALE as u32)
        .map(|y| {
            let y = y as f32 / SCALE;
            area_has(&image, 290.0..868.0, y..y + 1. / SCALE, dark)
        })
        .collect();
    let heights: Vec<f32> = rows
        .chunk_by(|a, b| a == b)
        .filter(|run| run[0])
        .map(|run| run.len() as f32)
        .collect();
    let [h1, h2, h3, body] = heights[..] else {
        panic!("four lines of text: {heights:?}");
    };
    assert!((h1 / body - 1.5).abs() < 0.1, "{heights:?}");
    assert!((h2 / body - 1.25).abs() < 0.1, "{heights:?}");
    assert!((h3 - body).abs() <= 1., "{heights:?}");
}

#[test]
fn lines_wrap_at_the_width_of_the_sheets_body_in_a_wide_window() {
    let paragraph = "word ".repeat(400);
    let (mut cx, window, image) = rendered_shot("shot-markdown-width", &paragraph, 1800.);
    let cell = cx
        .update_window(window.into(), |_, window, cx| {
            crate::look::text_width("0", FontWeight::NORMAL, window, cx)
        })
        .unwrap();
    // The sheet is 700 pixels wide, and its body lies 12 pixels inside each side, so a line
    // is narrower than the 100 character cells that cap Rendered Markdown.
    let line = 676.;
    assert!(line < 100. * cell);
    let (xs, _) = extent_where(&image, 263.0..1800.0, 100.0..590.0, dark);
    let width = (xs.end - xs.start) as f32 / SCALE;
    assert!(width <= line && width > line - 6. * cell, "{width} {line}");
}
