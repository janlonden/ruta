//! A text file in the preview sits straight on the sheet, with its line numbers
//! (`docs/design.md`, Sidebar): one background behind the text and the numbers, and a line of
//! 80 characters on one row.

use super::toolbar::app_with_real_text;
use super::*;
use crate::actions::{OpenEntry, ShowFileTree, ToggleMarkdownSource};
use crate::colors::Theme;
use crate::preview::Search;

/// Each line of the text preview that the editor has laid out, counted from zero, with the rows
/// it takes.
fn rows_of_laid_out_lines(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Vec<(usize, usize)> {
    cx.run_until_parked();
    window
        .read_with(cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).rows_of_laid_out_lines(cx))
        })
        .unwrap()
        .expect("the preview shows text")
}

/// Whether the lines include the one counted `line` from zero, and each takes one row.
fn each_on_one_row(lines: &[(usize, usize)], line: usize) -> bool {
    lines.iter().any(|&(each, _)| each == line) && lines.iter().all(|&(_, rows)| rows == 1)
}

#[test]
fn a_file_of_1200_lines_of_80_characters_shows_each_line_on_one_row() {
    // Four digits of line numbers and 80 characters fill the sheet at the default font size
    // (`docs/design.md`, Look).
    let line = format!("{}abcdefgh\n", "abcdefg ".repeat(9));
    assert_eq!(line.len(), 81);
    let mut app = app_with_real_text();
    let (window, mut cx, _) = window_with_file(
        "text-eighty",
        "a.txt",
        line.repeat(1200).as_bytes(),
        size(px(1600.), px(800.)),
        &mut app,
    );

    let top = rows_of_laid_out_lines(&window, &mut cx);
    assert!(each_on_one_row(&top, 0), "{top:?}");

    // The lines at the end have numbers of four digits. The preview has the keyboard, so Kit's
    // key moves the caret to the end of the text.
    cx.simulate_keystrokes(&label("cmd-down", "ctrl-end"));
    let end = rows_of_laid_out_lines(&window, &mut cx);
    assert!(each_on_one_row(&end, 1199), "{end:?}");
}

#[test]
fn the_line_numbers_start_12_inside_the_sheet_and_the_text_starts_the_row_gap_after_them() {
    let mut app = app_with_real_text();
    let (window, mut cx, _) = window_with_file(
        "text-gutter",
        "a.txt",
        b"one\ntwo\n",
        size(px(1600.), px(800.)),
        &mut app,
    );
    let sheet = bounds("preview-sheet", &mut cx);
    let (gutter, text) = window
        .read_with(&cx, |this, cx| {
            this.preview()
                .and_then(|view| view.read(cx).gutter_and_text_left(cx))
        })
        .unwrap()
        .expect("the preview shows text");
    assert_eq!(gutter - f32::from(sheet.left()), look::PADDING);
    // A file under 1,000 lines has a column of three digits for its numbers, each as wide as
    // the widest digit of the font that Kit's editor draws in. That is Kit's mono font, and
    // not always the one font: on Linux Ruta's default font is Kit's own default, which Kit
    // swaps for a guess that is `.SystemUIFont` in tests (`docs/facts.md`, GPUI Kit).
    let digit = cx.update(|window, cx| {
        let kit = gpui_kit::component::Theme::global(cx);
        let text_system = window.text_system();
        let font = text_system.resolve_font(&gpui::font(kit.mono_font_family.clone()));
        "0123456789"
            .chars()
            .map(|digit| f32::from(text_system.layout_width(font, kit.mono_font_size, digit)))
            .fold(0., f32::max)
    });
    let numbers = 3. * digit;
    assert!(
        (text - gutter - numbers - look::ROW_GAP).abs() < 0.01,
        "the text starts {} after the gutter, with numbers {numbers} wide",
        text - gutter
    );
}

/// Screenshots of a text file in the sheet, in a window of 720 by 360 logical pixels with the
/// sidebar. The grid starts at x = 260, and the sheet runs from x = 288 to x = 689.
mod screenshots {
    use super::*;

    /// Ten short lines, so most of each row is the background.
    const SHORT_LINES: &str = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n";

    /// Opens `name` with `text` in the preview, in dark or light mode, shows a Markdown file's
    /// source, and returns the frame.
    fn shot(name: &str, file: &str, text: &str, dark: bool) -> RgbaImage {
        let repo = testing::repo(name, &[(file, text)]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        follow_appearance(&mut cx, window, appearance(dark));
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
        });
        let markdown = window
            .read_with(&cx, |this, cx| {
                this.preview().is_some_and(|view| {
                    matches!(
                        view.read(cx).content(cx).preview(),
                        Some(Preview::Markdown { .. })
                    )
                })
            })
            .unwrap();
        if markdown {
            dispatch(&mut cx, window, ToggleMarkdownSource);
        }
        wait_until("the text is shown", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).source_text(cx).is_some())
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        image
    }

    /// A strip across the sheet, from its left edge past the line numbers and the short lines
    /// to its right edge, in the gap between the glyphs of the first line and the second.
    const GAP: (Range<f32>, Range<f32>) = (162.0..559.0, 134.0..142.0);

    /// Whether the strip `GAP` has the sheet's background alone.
    fn gap_is_background(image: &RgbaImage, theme: &Theme) -> bool {
        let (xs, ys) = GAP;
        area_is(image, xs, ys, theme.terminal_background)
    }

    #[test]
    fn the_text_and_the_line_numbers_have_the_sheets_background_in_dark_mode() {
        let image = shot("shot-text-dark", "a.txt", SHORT_LINES, true);
        assert!(gap_is_background(&image, &Theme::dark()));
    }

    #[test]
    fn the_text_and_the_line_numbers_have_the_sheets_background_in_light_mode() {
        let image = shot("shot-text-light", "a.txt", SHORT_LINES, false);
        assert!(gap_is_background(&image, &Theme::light()));
    }

    #[test]
    fn the_source_of_a_markdown_file_has_the_sheets_background() {
        let image = shot("shot-text-markdown-source", "a.md", SHORT_LINES, true);
        assert!(gap_is_background(&image, &Theme::dark()));
    }

    /// The Search row under the title row, between the placeholder of its empty field and
    /// "close", where a band of another color or a frame around the field would show.
    const SEARCH_ROW: (Range<f32>, Range<f32>) = (297.0..487.0, 112.0..142.0);

    /// Opens `a.txt` with `SHORT_LINES` in dark or light mode and opens its Search row.
    fn search_shot(name: &str, dark: bool) -> RgbaImage {
        let repo = testing::repo(name, &[("a.txt", SHORT_LINES)]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        follow_appearance(&mut cx, window, appearance(dark));
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the text is shown", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).source_text(cx).is_some())
        });
        dispatch(&mut cx, window, gpui_kit::component::input::Search);
        wait_until("the search is open", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).search(cx) == Some(Search::Open))
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        image
    }

    /// Checks that each row of device pixels across the Search row has the sheet's background
    /// in most of its pixels. A band of another color or a frame around the field takes most of
    /// a row.
    fn the_search_row_has_the_sheets_background(name: &str, theme: &Theme, dark: bool) {
        let image = search_shot(name, dark);
        let (xs, ys) = SEARCH_ROW;
        let width = device(&xs).len();
        for y in device(&ys) {
            let sheet = count(
                &image,
                xs.clone(),
                row(y as f32 / SCALE),
                is(theme.terminal_background),
            );
            assert!(
                sheet * 10 >= width * 8,
                "row {}: {sheet} of {width}",
                y as f32 / SCALE
            );
        }
    }

    #[test]
    fn the_search_row_and_its_field_have_the_sheets_background_and_no_frame_in_dark_mode() {
        the_search_row_has_the_sheets_background("shot-text-search-dark", &Theme::dark(), true);
    }

    #[test]
    fn the_search_row_and_its_field_have_the_sheets_background_and_no_frame_in_light_mode() {
        the_search_row_has_the_sheets_background("shot-text-search-light", &Theme::light(), false);
    }
}
