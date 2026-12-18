//! A path link with a line opens the preview scrolled to that line, with the line marked
//! (`docs/design.md`, Mouse and Look).

use gpui::TestAppContext;

use super::links::{link_modifier, point_with_link_modifier, preview_path, run};
use super::mouse::text_point;
use super::reload::{numbered_lines, source_text, text_scrolled};
use super::*;
use crate::over_grid::Opener;
use crate::position::Position;
use crate::preview_view::MarkedLine;
use crate::sidebar::Target;

/// The line that the preview marks and where it sits, or `None` without a mark.
pub(super) fn marked_line(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<MarkedLine> {
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).marked_line(cx))
        })
        .unwrap()
}

/// Prints `link` in the window's terminal, clicks it with the link modifier and waits until
/// the preview shows the file's text with a line marked.
fn open_link(link: &str, window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    let id = focused(window, cx);
    run(&format!("echo {link}"), link, window, id, cx);
    point_with_link_modifier(text_point(1., 0.), cx);
    cx.simulate_click(text_point(1., 0.), link_modifier());
    wait_for("the preview marks a line", cx, |cx| {
        marked_line(window, cx).is_some()
    });
}

/// Whether the marked line sits about a third of the way down the body, as Jan picked in the
/// prototype (`docs/design.md`, Look).
fn sits_a_third_down(marked: MarkedLine) -> bool {
    (marked.place - 1. / 3.).abs() < 0.05
}

#[gpui::test]
fn a_click_on_a_path_with_a_line_opens_the_preview_with_that_line_in_view_and_marked(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("at-a-line", &[("src/grid.rs", &numbered_lines(""))]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    let id = focused(&window, &mut cx);

    open_link("src/grid.rs:42:7", &window, &mut cx);
    assert_eq!(
        preview_path(&window, &mut cx),
        Some(repo.join("src/grid.rs"))
    );
    wait_for("the line sits a third of the way down", &mut cx, |cx| {
        marked_line(&window, cx).is_some_and(sits_a_third_down)
    });
    assert_eq!(marked_line(&window, &mut cx).unwrap().line, 42);
    assert!(preview_has_keyboard(&window, &mut cx));

    press("escape", &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_preview_opened_at_a_line_at_font_size_16_puts_the_line_a_third_of_the_way_down(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("at-a-line-16", &[("src/grid.rs", &numbered_lines(""))]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    change_config("[font]\nsize = 16", &mut cx);
    wait_for("the sidebar knows the folder", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| this.sidebar(cx).location().is_some())
            .unwrap()
    });

    // The link's place in the terminal moves with the font size, so the test opens the
    // preview as a click on the link does.
    window
        .update(&mut cx, |this, window, cx| {
            let at = Position {
                line: 42,
                column: None,
            };
            let target = Target::File(repo.join("src/grid.rs"));
            this.open_preview(target, Some(at), Opener::Terminal, window, cx);
        })
        .unwrap();
    wait_for("the preview marks a line", &mut cx, |cx| {
        marked_line(&window, cx).is_some()
    });
    cx.run_until_parked();
    let marked = marked_line(&window, &mut cx).unwrap();
    assert_eq!(marked.line, 42);
    assert!(sits_a_third_down(marked), "{marked:?}");
}

#[gpui::test]
fn a_line_past_the_end_opens_the_preview_at_the_last_line(cx: &mut TestAppContext) {
    let repo = testing::repo("at-a-line-past-the-end", &[("a.txt", &numbered_lines(""))]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1200.), px(800.)));

    open_link("a.txt:900", &window, &mut cx);
    assert_eq!(marked_line(&window, &mut cx).unwrap().line, 300);
}

#[gpui::test]
fn a_markdown_file_with_a_line_opens_as_source(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "at-a-line-markdown",
        &[("guide.md", "# Guide\n\nOne\n\nTwo\n")],
    );
    let (window, mut cx) = open_without_sidebar(&repo, cx);

    open_link("guide.md:5", &window, &mut cx);
    assert_eq!(
        source_text(&window, &mut cx).as_deref(),
        Some("# Guide\n\nOne\n\nTwo\n")
    );
    assert_eq!(marked_line(&window, &mut cx).unwrap().line, 5);
}

#[gpui::test]
fn a_preview_opened_at_a_line_keeps_its_mark_on_the_same_line_number_after_a_reload(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("at-a-line-reload", &[("a.txt", &numbered_lines(""))]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    open_link("a.txt:42", &window, &mut cx);
    wait_for("the line sits a third of the way down", &mut cx, |cx| {
        marked_line(&window, cx).is_some_and(sits_a_third_down)
    });
    let scrolled = text_scrolled(&window, &mut cx);

    // Three lines come in above the marked line, so its text moves down to line 45.
    let changed = format!("new 1\nnew 2\nnew 3\n{}", numbered_lines(""));
    std::fs::write(repo.join("a.txt"), &changed).unwrap();
    wait_for("the preview shows the new text", &mut cx, |cx| {
        source_text(&window, cx).as_deref() == Some(changed.as_str())
    });
    wait_for("the preview marks a line", &mut cx, |cx| {
        marked_line(&window, cx).is_some()
    });
    assert_eq!(marked_line(&window, &mut cx).unwrap().line, 42);
    assert_eq!(text_scrolled(&window, &mut cx), scrolled);
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn open_in_editor_from_a_preview_opened_at_a_line_passes_the_line_and_the_column(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("at-a-line-editor", &[("src/grid.rs", &numbered_lines(""))]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    let editor = r#"sh -c 'echo "$1" > "$(dirname "$2")/opened"' editor {line}:{column} {file}"#;
    apply_config_with(|config| config.editor = Some(editor.into()), &mut cx);

    open_link("src/grid.rs:42:7", &window, &mut cx);
    press("cmd-o", &mut cx);
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(repo.join("src/opened")).is_ok_and(|text| text == "42:7\n")
    });
}

/// Screenshots of a preview opened at a line, in the window of 720 by 360 logical pixels with
/// the sidebar. The sheet spans x = 288 to 689, its text starts at x = 300, and the line
/// numbers end before x = 345.
mod screenshots {
    use gpui::{Modifiers, PlatformInput, ScrollDelta, ScrollEvent, TouchPhase, point};

    use super::*;
    use crate::colors::Theme;

    /// Ten short lines, so most of each row is the background.
    const SHORT_LINES: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";

    /// The line numbers' column.
    const NUMBERS: Range<f32> = 300.0..345.0;

    /// Lines in a block, indented by 4 spaces, so the marked line 3 starts with an indent.
    const INDENTED_LINES: &str = "fn a() {\n    b\n    c\n    d\n}\n";

    /// Opens `a.txt` with `text` at line 3 as a link from the terminal does, in dark or light
    /// mode, and returns the frame and the marked line.
    fn shot(name: &str, text: &str, dark: bool) -> (RgbaImage, MarkedLine) {
        let repo = testing::repo(name, &[("a.txt", text)]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        follow_appearance(&mut cx, window, appearance(dark));
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        window
            .update(&mut cx, |this, window, cx| {
                let at = Position {
                    line: 3,
                    column: Some(1),
                };
                let target = Target::File(repo.join("a.txt"));
                this.open_preview(target, Some(at), Opener::Terminal, window, cx);
            })
            .unwrap();
        wait_until("the preview marks the line", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).marked_line(cx).is_some())
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        let marked = window
            .read_with(&cx, |this, cx| {
                this.preview()
                    .and_then(|view| view.read(cx).marked_line(cx))
            })
            .unwrap()
            .unwrap();
        (image, marked)
    }

    /// The logical rows, between the sheet's title row and its row of actions, whose right part
    /// has the background of a selected entry on the sheet alone.
    fn marked_rows(image: &RgbaImage, theme: &Theme) -> Vec<f32> {
        let selection = rgb(look::selection(theme, theme.terminal_background));
        (220..580)
            .map(|half| half as f32 / SCALE)
            .filter(|&y| area_is(image, 400.0..660.0, row(y), selection))
            .collect()
    }

    fn the_marked_line_has_a_selected_entrys_background_and_its_number_the_text_color(
        name: &str,
        theme: &Theme,
        dark: bool,
    ) {
        let (image, _) = shot(name, SHORT_LINES, dark);
        let rows = marked_rows(&image, theme);
        let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
            panic!("no row has the background of a selected entry");
        };
        // One row of text, with no gap in it.
        let height = bottom - top + 1. / SCALE;
        assert!((12.0..=24.0).contains(&height), "{top}..{bottom}");
        assert_eq!(rows.len() as f32, height * SCALE);
        let foreground: gpui::Rgba = look::hsla(theme.foreground).into();
        assert!(area_has(&image, NUMBERS, top..bottom, near(foreground)));
        // The first line's number is dim, as the cursor isn't on it.
        let first = 110.0..top - 2. * 18.;
        assert!(!area_has(&image, NUMBERS, first, near(foreground)));
    }

    #[test]
    fn the_marked_line_has_a_selected_entrys_background_and_its_number_the_text_color_in_dark_mode()
    {
        the_marked_line_has_a_selected_entrys_background_and_its_number_the_text_color(
            "shot-at-a-line-dark",
            &Theme::dark(),
            true,
        );
    }

    #[test]
    fn the_marked_line_has_a_selected_entrys_background_and_its_number_the_text_color_in_light_mode()
     {
        the_marked_line_has_a_selected_entrys_background_and_its_number_the_text_color(
            "shot-at-a-line-light",
            &Theme::light(),
            false,
        );
    }

    /// Where the gray of the marked line ends: the right edge of the body, 12 pixels inside the
    /// sheet, where GPUI Kit's editor wraps its text.
    const BAND_END: f32 = 673.0;

    /// Checks the marked line's gray against variant B of prototype 09 (`docs/design.md`,
    /// Look): it starts 6 pixels before the text with the corner of an entry at both ends,
    /// the number sits on the sheet, and no line of another color cuts the gray.
    fn the_marked_lines_gray_starts_before_the_text(name: &str, theme: &Theme, dark: bool) {
        // The text's place comes from the layout, because the gutter's width follows the
        // font's digits, and Kit's mono font differs between the platforms and, on Linux, between
        // runs (`docs/facts.md`).
        let (image, marked) = shot(name, INDENTED_LINES, dark);
        let text = marked.text_x;
        let selection = rgb(look::selection(theme, theme.terminal_background));
        let rows = marked_rows(&image, theme);
        let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
            panic!("no row has the background of a selected entry");
        };
        let rows = top..bottom + 1. / SCALE;
        let middle = row(f32::midpoint(top, bottom));
        // Jan picked 6 pixels in prototype 09.
        let start = text - 6.;
        // The number and the space up to the gray have the sheet's background.
        assert!(
            !area_has(
                &image,
                NUMBERS.start..start - 0.5,
                rows.clone(),
                is(selection)
            ),
            "the gray reaches the number"
        );
        assert!(area_is(
            &image,
            start + 0.5..text,
            middle.clone(),
            selection
        ));
        // The indent of 4 spaces holds no glyph, so it is all gray. The round corner ends at
        // the text, so a pixel that the text starts in can hold the corner's edge.
        let indent = (text * SCALE).ceil() / SCALE..marked.glyph_x;
        assert!(
            area_is(&image, indent, rows.clone(), selection),
            "a line cuts the gray"
        );
        assert!(area_is(
            &image,
            BAND_END - 6.0..BAND_END - 0.5,
            middle,
            selection
        ));
        // The corners are round, so the gray's corner pixels have the sheet's background.
        for x in [start, BAND_END - 0.5] {
            let column = x..x + 1. / SCALE;
            assert!(
                !area_has(&image, column.clone(), row(top), is(selection)),
                "corner at {x}"
            );
            assert!(
                !area_has(&image, column, row(bottom), is(selection)),
                "corner at {x}"
            );
        }
    }

    #[test]
    fn the_marked_lines_gray_starts_before_the_text_with_round_corners_in_light_mode() {
        the_marked_lines_gray_starts_before_the_text(
            "shot-at-a-line-band-light",
            &Theme::light(),
            false,
        );
    }

    #[test]
    fn the_marked_lines_gray_starts_before_the_text_with_round_corners_in_dark_mode() {
        the_marked_lines_gray_starts_before_the_text(
            "shot-at-a-line-band-dark",
            &Theme::dark(),
            true,
        );
    }

    /// Sixty lines, each with an indent of 4 spaces and tall letters, so the ink of a line
    /// reaches the place where the preview cuts it.
    fn tall_lines() -> String {
        "    MMMMMMMM\n".repeat(60)
    }

    /// The marked line of the preview in a screenshot window.
    fn marked(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> MarkedLine {
        window
            .read_with(cx, |this, cx| {
                this.preview()
                    .and_then(|view| view.read(cx).marked_line(cx))
            })
            .unwrap()
            .expect("the preview marks a line")
    }

    /// Turns the wheel over the marked line until its bottom sits an eighth of its height below
    /// the top of Kit's text, where Kit still lays it out. Kit lays out the text below a padding
    /// narrower than a line, so the line is then half under the sheet's title row.
    fn scroll_under_the_title_row(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) {
        for _ in 0..4 {
            let line = marked(cx, window);
            let height = line.bottom - line.top;
            let goal = line.text_top - 0.875 * height;
            if (line.top - goal).abs() < 0.5 {
                return;
            }
            let at = point(px(line.glyph_x), px(f32::midpoint(line.top, line.bottom)));
            let event = ScrollEvent {
                position: at,
                delta: ScrollDelta::Lines(point(0., (goal - line.top) / height)),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            };
            send(cx, window, PlatformInput::Scroll(event));
            repaint(cx, window);
        }
        panic!("the wheel doesn't bring the line under the title row");
    }

    #[test]
    fn a_marked_line_half_under_the_title_row_has_its_gray_on_the_part_that_shows() {
        let repo = testing::repo("shot-at-a-line-under-title", &[("a.txt", &tall_lines())]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        for (index, look) in LOOKS.into_iter().enumerate() {
            set_look(&mut cx, window, look);
            // The scroll of the last look may have left the line out of the text at this
            // font size, so the preview opens again.
            window
                .update(&mut cx, |this, window, cx| {
                    let at = Position {
                        line: 30,
                        column: None,
                    };
                    let target = Target::File(repo.join("a.txt"));
                    this.open_preview(target, Some(at), Opener::Terminal, window, cx);
                })
                .unwrap();
            wait_until("the preview marks the line", &mut cx, window, |this, cx| {
                this.preview()
                    .is_some_and(|view| view.read(cx).marked_line(cx).is_some())
            });
            scroll_under_the_title_row(&mut cx, window);
            let line = marked(&mut cx, window);
            let image = screenshot(&mut cx, window);
            dump(&image, &format!("at-a-line-under-title-{index}"));
            let theme = cx.update(|cx| look::theme(cx).clone());
            let selection = rgb(look::selection(&theme, theme.terminal_background));
            let letters = line.glyph_x..line.glyph_x + 40.;
            let ink = |rows: Range<f32>| {
                let (_, ys) = extent_where(&image, letters.clone(), rows, ink_on(selection));
                ys.start as f32 / SCALE..ys.end as f32 / SCALE
            };
            // The line below shows whole, so the marked line shows less of its letters.
            let shown = ink(line.top..line.bottom);
            let whole = ink(line.bottom..2. * line.bottom - line.top);
            assert!(
                shown.end - shown.start < whole.end - whole.start - 1.,
                "the line is cut in the look {look:?}"
            );
            // The indent holds no glyph, so its gray shows where the text is cut.
            let indent = (line.text_x * SCALE).ceil() / SCALE..line.glyph_x;
            assert!(
                area_is(&image, indent.clone(), shown.start..line.bottom, selection),
                "the gray covers the part that shows in the look {look:?}"
            );
            let (_, gray) = extent_where(&image, indent, line.top..line.bottom, is(selection));
            assert_eq!(
                gray.start as f32 / SCALE,
                shown.start,
                "the gray starts where the text is cut in the look {look:?}"
            );
        }
    }
}
