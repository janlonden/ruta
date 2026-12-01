//! Rendered Markdown in the preview (`docs/design.md`, Rendered Markdown): a Markdown file
//! from the file tree renders, and the keys scroll it.

use gpui::{Modifiers, MouseButton, TestAppContext, point};

use super::sidebar::{entries, preview_has_keyboard, search};
use super::toolbar::app_with_real_text;
use super::*;
use crate::markdown_view::{ScrollPosition, TopBlock};
use crate::menu::Handoff;
use crate::preview_view::Search;
use crate::window::sidebar::Handoffs;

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

#[gpui::test]
fn a_readme_with_remote_and_missing_images_shows_their_alt_text_and_makes_no_request(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::http_client::{AsyncBody, FakeHttpClient, Response};

    let requests = Arc::new(AtomicUsize::new(0));
    cx.update(|cx| {
        let requests = requests.clone();
        cx.set_http_client(FakeHttpClient::create(move |_| {
            requests.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::builder().status(404).body(AsyncBody::default())?) }
        }));
    });
    let repo = testing::repo(
        "markdown-remote-image",
        &[(
            "README.md",
            "![Build status](https://example.com/badge.png)\n\n\
             Logo: ![the logo](img/missing.png) here.\n\n\
             ![Coverage][coverage]\n\n\
             [coverage]: https://example.com/coverage.png\n",
        )],
    );
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    cx.run_until_parked();
    assert_eq!(
        rendered_text(&window, &mut cx).as_deref(),
        Some("Build status\nLogo: the logo here.\nCoverage\n")
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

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

/// Whether the preview's title row shows the label whose debug selector is `selector`.
fn shows(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn the_title_row_label_names_the_other_form_and_a_click_on_it_switches(cx: &mut TestAppContext) {
    let source = "# Ruta\n";
    let repo = testing::repo("markdown-switch-label", &[("README.md", source)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    assert!(shows("preview-Source", &mut cx));
    assert!(!shows("preview-Rendered", &mut cx));

    let at = cx.debug_bounds("preview-Source").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(source_text(&window, &mut cx).as_deref(), Some(source));
    assert!(shows("preview-Rendered", &mut cx));
    assert!(!shows("preview-Source", &mut cx));

    let at = cx.debug_bounds("preview-Rendered").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    wait_for("the Markdown is rendered again", &mut cx, |cx| {
        rendered_text(&window, cx).as_deref() == Some("Ruta\n")
    });
    assert!(shows("preview-Source", &mut cx));
}

#[gpui::test]
fn a_text_an_image_and_a_diff_have_no_label_for_the_switch(cx: &mut TestAppContext) {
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

/// Clicks the start of the first line of the Rendered Markdown, where the tests put a link.
fn click_first_line(cx: &mut VisualTestContext) {
    click_first_line_with(MouseButton::Left, cx);
}

/// Clicks the start of the first line of the Rendered Markdown with `button`.
fn click_first_line_with(button: MouseButton, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds("markdown").unwrap();
    let line = cx.update(|_, cx| crate::look::font_size(cx) * crate::look::LINE_HEIGHT);
    let at = point(bounds.left() + px(4.), bounds.top() + px(line / 2.));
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
    press("cmd-shift-e", &mut cx);
    for _ in 0..folders {
        press("down", &mut cx);
    }
    press("enter", &mut cx);
    wait_for("the readme is rendered", &mut cx, |cx| {
        rendered_text(&window, cx).is_some_and(|text| !text.is_empty())
    });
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

mod screenshots {
    use gpui::{FontWeight, Rgba};

    use super::*;

    /// A window of `width` by 600 logical pixels with the sidebar, showing the rendered
    /// `text` of the file `a.md`.
    fn rendered(
        name: &str,
        text: &str,
        width: f32,
    ) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
        rendered_with(name, text, &[], width)
    }

    /// `rendered`, with more `files` beside `a.md`, each a path and its bytes.
    fn rendered_with(
        name: &str,
        text: &str,
        files: &[(&str, &[u8])],
        width: f32,
    ) -> (HeadlessAppContext, WindowHandle<RutaWindow>, RgbaImage) {
        let repo = testing::repo(name, &[("a.md", text)]);
        for (path, bytes) in files {
            testing::write_bytes(&repo, path, bytes);
        }
        let (mut cx, window) = open_headless(&repo, size(px(width), px(600.)), |this, _| this);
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

    /// A pixel of text in the text color or close to it.
    fn dark(pixel: Rgb) -> bool {
        pixel.r < 110 && pixel.g < 110 && pixel.b < 110
    }

    #[test]
    fn rendered_markdown_has_highlighted_code_frontmatter_tasks_and_html_as_source() {
        let (cx, window, image) = rendered("shot-markdown", SAMPLE, 900.);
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
        let (_cx, _window, image) = rendered(
            "shot-markdown-headings",
            "# HH\n\n## HH\n\n### HH\n\nHH\n",
            900.,
        );
        // The heights of the runs of rows with text below the preview's title row, which ends
        // at y = 83: the letters' cap heights.
        let rows: Vec<bool> = (88 * SCALE as u32..590 * SCALE as u32)
            .map(|y| {
                let y = y as f32 / SCALE;
                area_has(&image, 263.0..900.0, y..y + 1. / SCALE, dark)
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
    fn lines_wrap_at_100_character_cells_in_a_wide_preview() {
        let paragraph = "word ".repeat(400);
        let (mut cx, window, image) = rendered("shot-markdown-width", &paragraph, 1800.);
        let cell = cx
            .update_window(window.into(), |_, window, cx| {
                crate::look::text_width("0", FontWeight::NORMAL, window, cx)
            })
            .unwrap();
        let (xs, _) = extent_where(&image, 263.0..1800.0, 100.0..590.0, dark);
        let width = (xs.end - xs.start) as f32 / SCALE;
        let line = 100. * cell;
        assert!(width <= line && width > line - 6. * cell, "{width} {line}");
    }

    /// A PNG file of one color, `width` by `height` pixels.
    fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(width, height, image::Rgb(color))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_local_image_shows_at_its_size_a_wide_one_fits_the_line_and_others_show_alt_text() {
        const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
        const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };
        let text = "![small](small.png)\n\n\
                    ![wide](wide.png)\n\n\
                    ![Build status](https://example.com/badge.png)\n\n\
                    ![Missing logo](gone.png)\n";
        let small = png(120, 60, [RED.r, RED.g, RED.b]);
        let wide = png(1600, 40, [BLUE.r, BLUE.g, BLUE.b]);
        let (mut cx, window, _) = rendered_with(
            "shot-markdown-images",
            text,
            &[("small.png", &small), ("wide.png", &wide)],
            1800.,
        );
        let mut image = RgbaImage::new(1, 1);
        testing::wait_for("the images load", || {
            repaint(&mut cx, window);
            image = screenshot(&mut cx, window);
            area_has(&image, 263.0..1800.0, 90.0..600.0, is(RED))
                && area_has(&image, 263.0..1800.0, 90.0..600.0, is(BLUE))
        });
        dump(&image, "shot-markdown-images");
        let cell = cx
            .update_window(window.into(), |_, window, cx| {
                crate::look::text_width("0", FontWeight::NORMAL, window, cx)
            })
            .unwrap();
        let logical = |range: Range<u32>| (range.end - range.start) as f32 / SCALE;
        // An edge of an image can fall between device pixels, and blends there.
        let (xs, ys) = extent(&image, RED);
        let (width, height) = (logical(xs), logical(ys));
        assert!(
            (width - 120.).abs() <= 1. && (height - 60.).abs() <= 1.,
            "{width} {height}"
        );
        let (xs, ys) = extent(&image, BLUE);
        let line = 100. * cell;
        let (width, height) = (logical(xs), logical(ys.clone()));
        assert!(width <= line && width >= line - 2., "{width} {line}");
        assert!((height - 40. * line / 1600.).abs() <= 1., "{height}");
        // The alt text of the remote and the missing image shows below the wide image.
        let below = ys.end as f32 / SCALE..590.;
        let (_, text_ys) = extent_where(&image, 263.0..1800.0, below, dark);
        let line_height = cx.update(|cx| crate::look::font_size(cx) * crate::look::LINE_HEIGHT);
        assert!(logical(text_ys) > line_height, "two lines of alt text");
        let shown = window
            .read_with(&cx, |this, cx| {
                this.preview().unwrap().read(cx).rendered_text(cx).unwrap()
            })
            .unwrap();
        assert!(shown.contains("Build status\nMissing logo\n"), "{shown}");
    }
}
