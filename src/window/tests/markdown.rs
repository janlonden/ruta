//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown): a Markdown file
//! from the file tree renders, and the keys scroll it.

use gpui::TestAppContext;

use super::sidebar::{entries, preview_has_keyboard};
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
