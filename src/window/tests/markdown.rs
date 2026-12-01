//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown): a Markdown file
//! from the file tree renders, and the keys scroll it.

use gpui::{Modifiers, MouseButton, TestAppContext, point};

use super::sidebar::{entries, preview_has_keyboard};
use super::toolbar::app_with_real_text;
use super::*;

/// Waits for the file tree to list `files`, and opens the first one, which is Markdown.
fn open_rendered(window: &WindowHandle<RutaWindow>, files: &[&str], cx: &mut VisualTestContext) {
    wait_for("the sidebar shows the files", cx, |cx| {
        entries(window, cx) == files
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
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

/// How far the Rendered Markdown has scrolled, how far it can scroll, and the height of its
/// page, in pixels.
fn scrolled(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> (f32, f32, f32) {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).markdown_scroll(cx))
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
    let (top, bottom, page) = scrolled(&window, &mut cx);
    assert_eq!(top, 0.);
    assert!(bottom > 3. * page && page > line, "{bottom} {page}");
    let after = |keys: &str, cx: &mut VisualTestContext| {
        press(keys, cx);
        scrolled(&window, cx).0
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
    let bounds = cx.debug_bounds("markdown").unwrap();
    let line = cx.update(|_, cx| crate::look::font_size(cx) * crate::look::LINE_HEIGHT);
    let y = bounds.top() + px(line / 2.);
    let from = point(bounds.left() + px(1.), y);
    let to = point(bounds.right() - px(1.), y);
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    press("cmd-c", &mut cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("Plain bold and code text."));
}
