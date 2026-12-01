//! Links in Rendered Markdown.

use gpui::{Modifiers, MouseButton};

use super::super::sidebar::preview_has_keyboard;
use super::super::toolbar::app_with_real_text;
use super::*;
use crate::markdown_view::TopBlock;
use crate::menu::Handoff;
use crate::window::sidebar::Handoffs;

/// Clicks the start of the first line of the Rendered Markdown, where the tests put a link.
fn click_first_line(cx: &mut VisualTestContext) {
    click_first_line_with(MouseButton::Left, cx);
}

/// Clicks the start of the first line of the Rendered Markdown with `button`.
fn click_first_line_with(button: MouseButton, cx: &mut VisualTestContext) {
    let (at, _) = first_line(cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, button, Modifiers::default());
    cx.simulate_mouse_up(at, button, Modifiers::default());
    cx.run_until_parked();
}

/// A window with the sidebar in a repo with `files`, whose first file is `README.md`, rendered
/// with the link at the start of its first line clicked.
fn follow_first_link(
    name: &str,
    files: &[(&str, &str)],
    app: &mut TestAppContext,
) -> (PathBuf, WindowHandle<RutaWindow>, VisualTestContext) {
    let repo = testing::repo(name, files);
    let (window, mut cx) = open(&repo, app);
    wait_for("the sidebar lists the readme", &mut cx, |cx| {
        entries(&window, cx)
            .last()
            .is_some_and(|entry| entry == "README.md")
    });
    // The readme is the last entry, after the folders.
    let folders = entries(&window, &mut cx).len() - 1;
    press(
        &format!("cmd-shift-e {}enter", "down ".repeat(folders)),
        &mut cx,
    );
    wait_rendered(&window, &mut cx);
    click_first_line(&mut cx);
    (repo, window, cx)
}

#[test]
fn a_click_on_a_relative_link_opens_the_other_markdown_file_rendered() {
    let mut app = app_with_real_text();
    let (repo, window, mut cx) = follow_first_link(
        "markdown-link-file",
        &[
            ("README.md", "[Guide](docs/guide.md#part)\n"),
            ("docs/guide.md", "# Guide\n\nRead [back](../README.md).\n"),
        ],
        &mut app,
    );
    wait_for("the guide is rendered", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("Guide\nRead back.\n")
    });
    let path = window
        .read_with(&cx, |this, cx| {
            this.preview().unwrap().read(cx).path().to_path_buf()
        })
        .unwrap();
    assert_eq!(path, repo.join("docs/guide.md"));
    assert!(preview_has_keyboard(&window, &mut cx));
    let selected = window
        .read_with(&cx, |this, cx| this.sidebar(cx).selected_path())
        .unwrap();
    assert_eq!(selected, Some(repo.join("README.md")));
    // Esc closes the preview, which keeps no history.
    press("escape", &mut cx);
    assert!(preview(&window, &mut cx).is_none());
}

#[test]
fn a_right_click_on_a_link_follows_nothing() {
    let mut app = app_with_real_text();
    let repo = testing::repo(
        "markdown-link-right",
        &[("README.md", "[Site](https://example.com/a)\n")],
    );
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["README.md"], &mut cx);
    click_first_line_with(MouseButton::Right, &mut cx);
    assert_eq!(cx.opened_url(), None);
}

#[test]
fn a_link_to_a_missing_file_shows_that_it_doesnt_exist() {
    let mut app = app_with_real_text();
    let (_repo, window, mut cx) = follow_first_link(
        "markdown-link-missing",
        &[("README.md", "[Gone](docs/gone.md)\n")],
        &mut app,
    );
    wait_for("the message shows", &mut cx, |cx| {
        preview(&window, cx)
            == Some(Preview::Message(
                "The file `docs/gone.md` doesn't exist.".into(),
            ))
    });
}

#[test]
fn a_link_to_a_folder_shows_it_in_the_file_manager_and_the_preview_stays() {
    let mut app = app_with_real_text();
    let (repo, window, mut cx) = follow_first_link(
        "markdown-link-folder",
        &[("README.md", "[Docs](docs/)\n"), ("docs/a.md", "a\n")],
        &mut app,
    );
    wait_for("the folder is handed off", &mut cx, |cx| {
        cx.update(|_, cx| !cx.default_global::<Handoffs>().0.is_empty())
    });
    let handoffs = cx.update(|_, cx| cx.default_global::<Handoffs>().0.clone());
    assert_eq!(handoffs, [(Handoff::ShowInFileManager, repo.join("docs"))]);
    assert!(matches!(
        preview(&window, &mut cx),
        Some(Preview::Markdown { .. })
    ));
}

#[test]
fn a_web_link_and_a_mailto_link_go_to_the_system() {
    let mut app = app_with_real_text();
    let (_repo, _window, mut cx) = follow_first_link(
        "markdown-link-web",
        &[("README.md", "[Site](https://example.com/a)\n")],
        &mut app,
    );
    wait_for("the url is opened", &mut cx, |cx| {
        cx.opened_url().as_deref() == Some("https://example.com/a")
    });
    let (_repo, _window, mut cx) = follow_first_link(
        "markdown-link-mailto",
        &[("README.md", "[Mail](mailto:jan@example.com)\n")],
        &mut app,
    );
    wait_for("the mail url is opened", &mut cx, |cx| {
        cx.opened_url().as_deref() == Some("mailto:jan@example.com")
    });
}

#[test]
fn a_hash_link_scrolls_its_heading_to_the_top() {
    let mut app = app_with_real_text();
    let text = format!(
        "[Notes](#later-notes)\n\n{}## Later notes\n\n{}",
        "A paragraph.\n\n".repeat(100),
        "More.\n\n".repeat(100)
    );
    let (_repo, window, mut cx) =
        follow_first_link("markdown-link-anchor", &[("README.md", &text)], &mut app);
    let top_block = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                this.preview()
                    .and_then(|view| view.read(cx).markdown_top_block(cx))
            })
            .unwrap()
    };
    // The link's paragraph and a hundred paragraphs come before the heading.
    wait_for("the heading is at the top", &mut cx, |cx| {
        top_block(cx)
            == Some(TopBlock {
                index: 101,
                past_top: 0.,
            })
    });
}
