//! A text file in the preview sits straight on the sheet, with its line numbers
//! (`docs/design.md`, Sidebar): one background behind the text and the numbers, and a line of
//! 80 characters on one row.

use super::sheet::open_from_file_search;
use super::toolbar::app_with_real_text;
use super::*;
use crate::actions::{OpenEntry, ShowFileTree, ToggleMarkdownSource};
use crate::colors::Theme;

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
    let repo = testing::repo("text-eighty", &[("a.txt", &line.repeat(1200))]);
    let mut app = app_with_real_text();
    let (window, mut cx) = open_without_sidebar(&repo, &mut app);
    cx.simulate_resize(size(px(1600.), px(800.)));
    open_from_file_search(&window, &mut cx);

    let top = rows_of_laid_out_lines(&window, &mut cx);
    assert!(each_on_one_row(&top, 0), "{top:?}");

    // The lines at the end have numbers of four digits. The preview has the keyboard, so Kit's
    // key moves the caret to the end of the text.
    cx.simulate_keystrokes(&label("cmd-down", "ctrl-end"));
    let end = rows_of_laid_out_lines(&window, &mut cx);
    assert!(each_on_one_row(&end, 1199), "{end:?}");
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
        cx.update_window(window.into(), |_, _, cx| {
            look::follow_appearance(
                if dark {
                    gpui::WindowAppearance::Dark
                } else {
                    gpui::WindowAppearance::Light
                },
                cx,
            );
            cx.refresh_windows();
        })
        .unwrap();
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).preview().is_some())
        });
        let markdown = window
            .read_with(&cx, |this, cx| {
                this.preview().is_some_and(|view| {
                    matches!(view.read(cx).preview(), Some(Preview::Markdown { .. }))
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
    const GAP: (Range<f32>, Range<f32>) = (290.0..687.0, 134.0..142.0);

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
}
