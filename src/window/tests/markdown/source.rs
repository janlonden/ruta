//! The switch between Rendered Markdown and its source.

use gpui::TestAppContext;

use super::super::sidebar::{preview_has_keyboard, search};
use super::*;
use crate::preview_view::Search;

/// The source text that the preview's editor shows, or `None` without it.
fn source_text(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).source_text(cx))
        })
        .unwrap()
}

#[gpui::test]
fn the_switch_key_shows_the_source_and_then_the_rendered_markdown_again(cx: &mut TestAppContext) {
    let source = "# Ruta\n\nA **grid** of terminals.\n";
    let repo = testing::repo("markdown-switch", &[("README.md", source)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    assert_eq!(source_text(&window, &mut cx), None);

    press("cmd-shift-v", &mut cx);
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some(source));
    assert_eq!(rendered_text(&window, &mut cx), None);
    assert!(preview_has_keyboard(&window, &mut cx));

    press("cmd-shift-v", &mut cx);
    wait_for("the Markdown is rendered again", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("Ruta\nA grid of terminals.\n")
    });
    assert_eq!(source_text(&window, &mut cx), None);
    assert!(preview_has_keyboard(&window, &mut cx));
}

/// Whether the preview shows the pill whose debug selector is `selector`. A pill that it shows
/// must lie in the row of actions under the body.
fn shows(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    let Some(pill) = cx.debug_bounds(selector) else {
        return false;
    };
    let actions = bounds("preview-actions", cx);
    assert!(
        actions.contains(&pill.center()),
        "{selector} at {pill:?} lies in the row of actions at {actions:?}"
    );
    true
}

#[gpui::test]
fn the_pill_of_the_switch_names_the_other_form_and_a_click_on_it_switches(cx: &mut TestAppContext) {
    let source = "# Ruta\n";
    let repo = testing::repo("markdown-switch-label", &[("README.md", source)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    assert!(shows("preview-Source", &mut cx));
    assert!(!shows("preview-Rendered", &mut cx));

    click("preview-Source", 1, &mut cx);
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some(source));
    assert!(shows("preview-Rendered", &mut cx));
    assert!(!shows("preview-Source", &mut cx));

    click("preview-Rendered", 1, &mut cx);
    wait_for("the Markdown is rendered again", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("Ruta\n")
    });
    assert!(shows("preview-Source", &mut cx));
}

#[gpui::test]
fn a_text_an_image_and_a_diff_have_no_pill_for_the_switch(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "markdown-no-switch",
        &[("a.md", "# A\n"), ("b.png", "png"), ("c.txt", "c\n")],
    );
    testing::write(&repo, "a.md", "# A\n\nMore.\n");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.md", "b.png", "c.txt"]
    });
    let has_no_switch = |what: &str, shown: fn(&Preview) -> bool, cx: &mut VisualTestContext| {
        wait_for(what, cx, |cx| {
            preview(&window, cx).as_ref().is_some_and(shown)
        });
        assert!(!shows("preview-Source", cx), "{what}");
        assert!(!shows("preview-Rendered", cx), "{what}");
    };
    press("cmd-shift-e down enter", &mut cx);
    has_no_switch(
        "the image shows",
        |preview| matches!(preview, Preview::Image(_)),
        &mut cx,
    );
    press("escape down enter", &mut cx);
    has_no_switch(
        "the text shows",
        |preview| matches!(preview, Preview::Text { .. }),
        &mut cx,
    );
    press("escape cmd-shift-g", &mut cx);
    wait_for("the changes list has the change", &mut cx, |cx| {
        entries(&window, cx) == ["Unstaged a.md"]
    });
    press("enter", &mut cx);
    has_no_switch(
        "the diff shows",
        |preview| matches!(preview, Preview::Diff(_)),
        &mut cx,
    );
}

#[gpui::test]
fn another_markdown_file_opens_rendered_after_a_switch_to_source(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "markdown-switch-next",
        &[("a.md", "# A\n"), ("b.md", "# B\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["a.md", "b.md"], &mut cx);
    press("cmd-shift-v", &mut cx);
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some("# A\n"));

    press("escape down enter", &mut cx);
    wait_for("the next file is rendered", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("B\n")
    });
    assert_eq!(source_text(&window, &mut cx), None);
}

#[gpui::test]
fn cmd_f_on_rendered_markdown_shows_the_source_with_the_search_open(cx: &mut TestAppContext) {
    let source = "# Ruta\n\nA grid of terminals.\n";
    let repo = testing::repo("markdown-search", &[("README.md", source)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);

    // Kit binds the key, so it isn't one of Ruta's commands that `test_keys` knows.
    cx.simulate_keystrokes(&label("cmd-f", "ctrl-f"));
    cx.run_until_parked();
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some(source));
    assert_eq!(
        search(&window, &mut cx),
        Some(Search::Open { replacing: false })
    );

    // Esc closes the search and leaves the source, and a second Esc closes the preview.
    press("escape", &mut cx);
    assert_eq!(search(&window, &mut cx), Some(Search::Closed));
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some(source));
    press("escape", &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
}
