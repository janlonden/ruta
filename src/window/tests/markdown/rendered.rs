//! Rendered Markdown's look, its scroll keys and its selection.

use gpui::{Modifiers, MouseButton, Rgba, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase};

use super::super::toolbar::app_with_real_text;
use super::*;
use crate::colors::Theme;
use crate::command::Command;
use crate::markdown_view::ScrollPosition;
use gpui_kit::base::TextSelection;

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
fn the_keys_scroll_a_line_a_page_and_to_either_end(cx: &mut TestAppContext) {
    let text = "A paragraph.\n\n".repeat(300);
    let repo = testing::repo("markdown-scroll", &[("long.md", &text)]);
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["long.md"], &mut cx);
    let line = cx.update(|_, cx| crate::look::markdown_line_height(cx));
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

/// Turns the wheel down by three lines at `at`.
fn wheel_down(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0., -3.)),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
}

#[test]
fn the_wheel_beside_the_text_scrolls_the_file_as_far_as_over_the_text() {
    let mut app = app_with_real_text();
    let text = "A paragraph.\n\n".repeat(300);
    let repo = testing::repo("markdown-wheel", &[("long.md", &text)]);
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["long.md"], &mut cx);
    let text = cx.debug_bounds("markdown-text").unwrap();
    wheel_down(text.center(), &mut cx);
    let over = scrolled(&window, &mut cx).offset;
    assert!(over > 0.);
    press("home", &mut cx);
    wheel_down(point(text.left() - px(4.), text.center().y), &mut cx);
    assert_eq!(scrolled(&window, &mut cx).offset, over);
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

/// Presses and releases the left button at `position` with the frames between them drawn, as a
/// click by hand arrives.
fn click_with_frames_between(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, None, Modifiers::default());
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// The screen check of the Preview beside the grid found "Omni fixtu" selected after a click on
/// the move button: the panel moved under the pointer, and the rest of the click selected the
/// heading that came to lie under it.
#[test]
fn a_click_on_a_button_of_the_previews_header_or_footer_selects_no_text() {
    let mut app = app_with_real_text();
    let text = format!(
        "# Omni fixture\n\n{}\n",
        "A paragraph of words. ".repeat(80)
    );
    let repo = testing::repo("markdown-button-click", &[("a.md", &text)]);
    let (window, mut cx) = open(&repo, &mut app);
    cx.simulate_resize(size(px(1100.), px(700.)));
    open_rendered(&window, &["a.md"], &mut cx);
    for button in [
        "preview-Move",
        "preview-Move",
        "preview-Copy path",
        "preview-Source",
        "preview-Rendered",
    ] {
        click_with_frames_between(bounds(button, &mut cx).center(), &mut cx);
        let selected = cx.update(TextSelection::selected_text);
        assert_eq!(selected, "", "after a click on {button}");
    }
}

/// The header's keep region registers only where the window has its selection state, which the
/// selection layer makes. A pointer that rests on Move while the file switches from Source to
/// Rendered draws no second frame, so the click comes on the first frame with the layer.
#[test]
fn a_click_on_move_on_the_first_frame_after_the_switch_to_rendered_selects_no_text() {
    let mut app = app_with_real_text();
    let text = format!(
        "# Omni fixture\n\n{}\n",
        "A paragraph of words. ".repeat(80)
    );
    let repo = testing::repo("markdown-first-frame-move", &[("a.md", &text)]);
    let (window, mut cx) = open(&repo, &mut app);
    cx.simulate_resize(size(px(1100.), px(700.)));
    open_rendered(&window, &["a.md"], &mut cx);
    press("cmd-shift-v", &mut cx);
    let position = bounds("preview-Move", &mut cx).center();
    cx.simulate_mouse_move(position, None, Modifiers::default());
    press("cmd-shift-v", &mut cx);
    cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("preview-panel").is_some(),
        "Move moved the preview"
    );
    assert_eq!(cx.update(TextSelection::selected_text), "");
}

/// A press on the header outside its buttons keeps the selection, so it leaves the keyboard in
/// the text, where the copy key copies the selection that still shows.
#[test]
fn after_a_press_on_the_previews_file_name_the_copy_key_copies_the_selection() {
    let mut app = app_with_real_text();
    let repo = testing::repo(
        "markdown-name-press-copy",
        &[("a.md", "Plain words here.\n")],
    );
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    let (from, to) = first_line(&mut cx);
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    click_with_frames_between(bounds("preview-name", &mut cx).center(), &mut cx);
    press("cmd-c", &mut cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("Plain words here."));
}

#[test]
fn the_text_lies_24_pixels_inside_each_edge_of_the_sheet() {
    let mut app = app_with_real_text();
    let repo = testing::repo("markdown-margins", &[("a.md", &"word ".repeat(400))]);
    let (window, mut cx) = open(&repo, &mut app);
    cx.simulate_resize(size(px(1600.), px(800.)));
    open_rendered(&window, &["a.md"], &mut cx);
    let sheet = bounds("preview-sheet", &mut cx);
    let text = bounds("markdown-text", &mut cx);
    assert_eq!(f32::from(text.left() - sheet.left()), 24.);
    assert_eq!(f32::from(sheet.right() - text.right()), 24.);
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
fn headings_one_two_and_three_are_1_8_1_35_and_1_1_times_the_body_size() {
    let (_cx, _window, image) = rendered_shot(
        "shot-markdown-headings",
        "# HH\n\n## HH\n\n### HH\n\nHH\n",
        900.,
    );
    // The heights of the runs of rows with text on the sheet, from x = 160 to 741, between its
    // title row, which ends at y = 112, and its row of actions, which starts at y = 524: the
    // letters' cap heights.
    let rows: Vec<bool> = (117 * SCALE as u32..520 * SCALE as u32)
        .map(|y| {
            let y = y as f32 / SCALE;
            area_has(&image, 162.0..740.0, y..y + 1. / SCALE, dark)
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
    // A cap height is whole device pixels, which moves a ratio by up to a twentieth.
    assert!((h1 / body - 1.8).abs() < 0.06, "{heights:?}");
    assert!((h2 / body - 1.35).abs() < 0.05, "{heights:?}");
    assert!((h3 / body - 1.1).abs() < 0.05, "{heights:?}");
}

#[test]
fn a_long_paragraph_wraps_24_pixels_inside_the_sheets_right_edge() {
    let paragraph = "word ".repeat(400);
    let (_cx, _window, image) = rendered_shot("shot-markdown-width", &paragraph, 1800.);
    // The sheet is the one area of the focused terminal's background that the veil doesn't
    // cover, and its shadows blend with the veil outside it.
    let sheet = |y: f32| {
        extent_where(
            &image,
            263.0..1800.0,
            row(y),
            is(Theme::light().terminal_background),
        )
        .0
    };
    // The body lies between the header, which ends at y = 112, and the footer, which starts
    // at y = 532 and holds dark labels of its own.
    let (sheet, (text, _)) = (
        sheet(300.),
        extent_where(&image, 263.0..1800.0, 112.0..532.0, dark),
    );
    let logical = |x: u32| x as f32 / SCALE;
    let (left, right) = (
        logical(text.start - sheet.start),
        logical(sheet.end - text.end),
    );
    // A line ends at a word, and the next word didn't fit.
    let word = 40.;
    assert!((24.0..25.).contains(&left), "{left}");
    assert!(right >= 24. && right < 24. + word, "{right}");
}

/// The x extents of the lines of text in a rectangle given in logical pixels, top to bottom,
/// in device pixels: one for each run of rows that has a pixel of text. A gap of up to 3
/// logical pixels stays inside a line, as between the dot and the stem of an "i".
fn lines(image: &RgbaImage, xs: Range<f32>, ys: Range<f32>) -> Vec<Range<u32>> {
    let rows: Vec<u32> = (ys.start as u32 * SCALE as u32..ys.end as u32 * SCALE as u32)
        .filter(|&y| area_has(image, xs.clone(), row(y as f32 / SCALE), dark))
        .collect();
    rows.chunk_by(|a, b| b - a <= 3 * SCALE as u32)
        .map(|run| {
            let top = run[0] as f32 / SCALE;
            let bottom = (run[run.len() - 1] + 1) as f32 / SCALE;
            extent_where(image, xs.clone(), top..bottom, dark).0
        })
        .collect()
}

#[test]
fn a_paragraph_is_in_a_proportional_font_and_a_code_block_in_the_apps_font() {
    let (mut cx, window, image) = rendered_shot(
        "shot-markdown-fonts",
        "iiiiiiii\n\nMMMMMMMM\n\n```\niiiiiiii\nMMMMMMMM\n```\n",
        1800.,
    );
    let eight_cells = cx
        .update_window(window.into(), |_, window, cx| {
            crate::look::text_width("MMMMMMMM", gpui::FontWeight::NORMAL, window, cx)
        })
        .unwrap();
    let widths: Vec<f32> = lines(&image, 263.0..1800.0, 100.0..520.0)
        .into_iter()
        .map(|xs| (xs.end - xs.start) as f32 / SCALE)
        .collect();
    let [prose_i, prose_m, code_i, code_m] = widths[..] else {
        panic!("four lines of text: {widths:?}");
    };
    assert!(prose_m > 3. * prose_i, "{widths:?}");
    // Eight characters of a monospace font take eight character cells, and the ink of an "i" or
    // an "M" sits inside its character cell.
    assert!((code_m - code_i).abs() < 0.25 * code_m, "{widths:?}");
    // The ink of eight "M"s in the app's font at the font size spans more than seven cells and
    // at most eight.
    assert!(
        code_m <= eight_cells && code_m > eight_cells * 7. / 8.,
        "{code_m} in {eight_cells}"
    );
}

#[test]
fn increase_font_size_grows_the_prose_and_the_code() {
    // A link has the accent and a keyword the highlighter's color, and nothing else on the
    // sheet has either, so their widths measure the prose and the code.
    let (mut cx, window, before) = rendered_shot(
        "shot-markdown-font-size",
        "[MMMMMMMM](https://example.com)\n\n```rust\nfn fn fn fn\n```\n",
        1800.,
    );
    let keyword: Rgba = window
        .read_with(&cx, |_, cx| {
            gpui_kit::component::Theme::global(cx)
                .highlight_theme
                .style("keyword")
                .and_then(|style| style.color)
        })
        .unwrap()
        .unwrap()
        .into();
    let link: Rgba = crate::look::hsla(Theme::light().accent).into();
    let widths = |image: &RgbaImage| {
        let width = |color: Rgba| {
            let (xs, _) = extent_where(image, 263.0..1800.0, 0.0..600.0, near(color));
            (xs.end - xs.start) as f32 / SCALE
        };
        (width(link), width(keyword))
    };
    let (prose, code) = widths(&before);
    for _ in 0..4 {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_action(crate::actions::action(Command::IncreaseFontSize), cx);
        })
        .unwrap();
    }
    repaint(&mut cx, window);
    let after = screenshot(&mut cx, window);
    dump(&after, "shot-markdown-font-size-16");
    let (larger_prose, larger_code) = widths(&after);
    // From 12 to 16 pixels, a third larger.
    assert!(larger_prose > 1.25 * prose, "{prose} {larger_prose}");
    assert!(larger_code > 1.25 * code, "{code} {larger_code}");
}
