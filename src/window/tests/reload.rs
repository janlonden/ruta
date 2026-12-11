//! The preview reloads a file that changes on disk, in place, and keeps the scroll
//! (`docs/design.md`, Sidebar).

use std::fmt::Write;

use gpui::TestAppContext;

use super::*;

/// A file of 300 numbered lines, each followed by `suffix`.
pub(super) fn numbered_lines(suffix: &str) -> String {
    (1..=300).fold(String::new(), |mut text, line| {
        writeln!(text, "line {line}{suffix}").unwrap();
        text
    })
}

/// The text that the preview's editor shows, or `None` without it.
pub(super) fn source_text(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).source_text(cx))
        })
        .unwrap()
}

/// How far the preview's editor has scrolled.
pub(super) fn text_scrolled(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> f32 {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).text_scroll_offset(cx))
        })
        .unwrap()
        .expect("the preview shows text")
}

#[gpui::test]
fn a_text_file_reloads_after_a_write_and_keeps_its_scroll(cx: &mut TestAppContext) {
    let (window, mut cx, path) = window_with_file(
        "reload-text",
        "a.txt",
        numbered_lines("").as_bytes(),
        size(px(1200.), px(800.)),
        cx,
    );
    press("pagedown pagedown", &mut cx);
    let scrolled = text_scrolled(&window, &mut cx);
    assert!(scrolled > 0., "{scrolled}");

    let changed = numbered_lines(" changed");
    std::fs::write(&path, &changed).unwrap();
    wait_for("the preview shows the new text", &mut cx, |cx| {
        source_text(&window, cx).as_deref() == Some(changed.as_str())
    });
    assert_eq!(text_scrolled(&window, &mut cx), scrolled);
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn a_deleted_file_shows_that_it_was_deleted_and_shows_again_when_it_is_written(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, path) = window_with_file(
        "reload-deleted",
        "a.txt",
        b"a\n",
        size(px(1200.), px(800.)),
        cx,
    );
    std::fs::remove_file(&path).unwrap();
    wait_for("the preview says the file was deleted", &mut cx, |cx| {
        preview(&window, cx) == Some(Preview::Message("The file was deleted.".into()))
    });

    std::fs::write(&path, "b\n").unwrap();
    wait_for("the preview shows the file again", &mut cx, |cx| {
        source_text(&window, cx).as_deref() == Some("b\n")
    });
}

#[gpui::test]
fn a_deleted_image_shows_that_it_was_deleted_and_shows_again_when_it_is_written(
    cx: &mut TestAppContext,
) {
    let gray = Rgb {
        r: 128,
        g: 128,
        b: 128,
    };
    let (window, mut cx, path) = window_with_file(
        "reload-deleted-image",
        "a.png",
        &png(40, 40, gray),
        size(px(1200.), px(800.)),
        cx,
    );
    std::fs::remove_file(&path).unwrap();
    wait_for("the preview says the image was deleted", &mut cx, |cx| {
        preview(&window, cx) == Some(Preview::Message("The file was deleted.".into()))
    });

    std::fs::write(&path, png(40, 40, gray)).unwrap();
    wait_for("the preview shows the image again", &mut cx, |cx| {
        preview(&window, cx) == Some(Preview::Image(path.clone()))
    });
}

#[gpui::test]
fn rendered_markdown_reloads_after_a_write_and_keeps_its_scroll(cx: &mut TestAppContext) {
    // Over 4 KB, so Kit parses the file in the background.
    let paragraphs = |word: &str| format!("A {word}.\n\n").repeat(600);
    let repo = testing::repo("reload-markdown", &[("long.md", &paragraphs("paragraph"))]);
    let (window, mut cx) = open(&repo, cx);
    markdown::open_rendered(&window, &["long.md"], &mut cx);
    press("pagedown pagedown", &mut cx);
    let before = markdown::scrolled(&window, &mut cx).offset;
    assert!(before > 0., "{before}");

    // One more paragraph, so the document has another block.
    let changed = paragraphs("sentence") + "The end.\n";
    testing::write(&repo, "long.md", &changed);
    wait_for("the preview shows the new text", &mut cx, |cx| {
        markdown::rendered_text(&window, cx).is_some_and(|text| text.starts_with("A sentence."))
    });
    assert_eq!(markdown::scrolled(&window, &mut cx).offset, before);
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn the_source_of_a_markdown_file_reloads_as_source(cx: &mut TestAppContext) {
    let repo = testing::repo("reload-markdown-source", &[("a.md", "# A\n")]);
    let (window, mut cx) = open(&repo, cx);
    markdown::open_rendered(&window, &["a.md"], &mut cx);
    press("cmd-shift-v", &mut cx);
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some("# A\n"));

    testing::write(&repo, "a.md", "# B\n");
    wait_for("the preview shows the new source", &mut cx, |cx| {
        source_text(&window, cx).as_deref() == Some("# B\n")
    });
}

#[gpui::test]
fn the_source_of_a_markdown_file_shows_as_source_again_after_a_delete_and_a_write(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("reload-markdown-source-deleted", &[("a.md", "# A\n")]);
    let (window, mut cx) = open(&repo, cx);
    markdown::open_rendered(&window, &["a.md"], &mut cx);
    press("cmd-shift-v", &mut cx);
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some("# A\n"));

    std::fs::remove_file(repo.join("a.md")).unwrap();
    wait_for("the preview says the file was deleted", &mut cx, |cx| {
        preview(&window, cx) == Some(Preview::Message("The file was deleted.".into()))
    });
    testing::write(&repo, "a.md", "# B\n");
    wait_for("the preview shows the new source", &mut cx, |cx| {
        source_text(&window, cx).as_deref() == Some("# B\n")
    });
}

#[gpui::test]
fn rendered_markdown_shows_rendered_again_after_a_delete_and_a_write(cx: &mut TestAppContext) {
    let repo = testing::repo("reload-markdown-deleted", &[("a.md", "A.\n")]);
    let (window, mut cx) = open(&repo, cx);
    markdown::open_rendered(&window, &["a.md"], &mut cx);

    std::fs::remove_file(repo.join("a.md")).unwrap();
    wait_for("the preview says the file was deleted", &mut cx, |cx| {
        preview(&window, cx) == Some(Preview::Message("The file was deleted.".into()))
    });
    testing::write(&repo, "a.md", "B.\n");
    wait_for("the preview shows the new text rendered", &mut cx, |cx| {
        markdown::rendered_text(&window, cx).is_some_and(|text| text.starts_with("B."))
    });
}

#[gpui::test]
fn an_image_reloads_after_a_write(cx: &mut TestAppContext) {
    let gray = Rgb {
        r: 128,
        g: 128,
        b: 128,
    };
    let (_, mut cx, path) = window_with_file(
        "reload-image",
        "a.png",
        &png(600, 40, gray),
        size(px(1600.), px(800.)),
        cx,
    );
    let image = gpui::Resource::Path(path.clone().into());
    let decoded_width = |cx: &mut VisualTestContext| {
        cx.update(
            |_, cx| match cx.fetch_asset::<gpui::ImgResourceLoader>(&image) {
                Some(Ok(decoded)) => Some(decoded.size(0).width.0),
                Some(Err(_)) | None => None,
            },
        )
    };
    wait_for("the image decodes", &mut cx, |cx| {
        decoded_width(cx) == Some(600)
    });

    // An image wider than the usual body widens the sheet (`docs/design.md`, Look).
    std::fs::write(&path, png(1000, 40, gray)).unwrap();
    wait_for("the sheet fits the new image", &mut cx, |cx| {
        bounds("preview-sheet", cx).size.width == px(1024.)
    });
}

#[gpui::test]
fn a_diff_refreshes_after_the_file_changes(cx: &mut TestAppContext) {
    let repo = testing::repo("reload-diff", &[("a.txt", "a\n")]);
    testing::write(&repo, "a.txt", "a\nb\n");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the change", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g enter"));
    let shows_line = |line: &str, cx: &mut VisualTestContext| matches!(preview(&window, cx), Some(Preview::Diff(diff)) if diff.contains(line));
    wait_for("the preview shows the diff", &mut cx, |cx| {
        shows_line("+b", cx)
    });

    testing::write(&repo, "a.txt", "a\nb\nc\n");
    wait_for("the diff shows the new line", &mut cx, |cx| {
        shows_line("+c", cx)
    });
}
