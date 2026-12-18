//! Screenshot tests of ligatures (`docs/design.md`, Look). The test font `ligatures/RutaLigatures.ttf`,
//! which `ligatures/make_font.py` builds, draws each character as a box in the middle of its
//! character cell, and its two ligatures as a bar across the edge between two cells: `->` as
//! one `liga` glyph two cells wide, and `!=` as a `calt` glyph that reaches back into the cell
//! before it.

use std::borrow::Cow;

use super::*;
use crate::colors::Theme;
use crate::look::{GAP, PADDING, TITLE_ROW_HEIGHT, TOOLBAR_HEIGHT};

const FONT: &[u8] = include_bytes!("ligatures/RutaLigatures.ttf");
/// A config file that sets the test font.
const TEST_FONT: &str = "[font]\nfamily = \"Ruta Ligatures Test\"\n";

/// The width of a character cell: the test font's advance of 600 units in 1000 at the font
/// size of 12.
const CELL: f32 = 7.2;
/// The height of a line of text: the font size of 12 times the line height of 1.5.
const LINE: f32 = 18.;
/// The left edge of the text of the one terminal of a screenshot window: the grid's gap and
/// the terminal's gap, then the padding.
const TEXT_LEFT: f32 = 2. * GAP + PADDING;
/// The top edge of that text, under the toolbar and the title row. The terminal starts at the
/// toolbar's bottom.
const TEXT_TOP: f32 = TOOLBAR_HEIGHT + TITLE_ROW_HEIGHT;
/// The line that the tests print on, counted from 0.
const ROW: usize = 4;

/// A screenshot window with the settings of the config file `config`, and the test font added
/// to the text system.
fn window_with_config(name: &str, config: &str) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let folder = testing::folder(name);
    let config = Config::parse(config, Platform::current());
    open_headless_with(
        size(px(480.), px(240.)),
        move |cx| {
            cx.text_system()
                .add_fonts(vec![Cow::Borrowed(FONT)])
                .unwrap();
            settings::apply(config, cx);
        },
        move |window, cx| RutaWindow::new(sh(), &folder, window, cx).without_sidebar(cx),
    )
}

/// The color that the tests print the text in.
fn red() -> Rgb {
    Theme::light().ansi[1]
}

/// Prints `text` in red at `column` of `ROW`, with the cursor hidden.
fn print_at(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    column: usize,
    text: &str,
) {
    let (line, column) = (ROW + 1, column + 1);
    print(
        cx,
        window,
        &format!("\x1b[?25l\x1b[2J\x1b[{line};{column}H\x1b[31m{text}\x1b[0m\x1b[H"),
    );
}

/// Prints `text` in red at `column` of `ROW`, with the cursor shown on `ROW` at `cursor`.
fn print_with_cursor_at(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    column: usize,
    text: &str,
    cursor: usize,
) {
    let (line, column, cursor) = (ROW + 1, column + 1, cursor + 1);
    print(
        cx,
        window,
        &format!("\x1b[2J\x1b[{line};{column}H\x1b[31m{text}\x1b[0m\x1b[{line};{cursor}H\x1b[?25h"),
    );
}

/// The left edge of `column` in logical pixels.
fn column_x(column: usize) -> f32 {
    TEXT_LEFT + CELL * column as f32
}

fn row_ys() -> Range<f32> {
    let top = TEXT_TOP + LINE * ROW as f32;
    top..top + LINE
}

/// Whether red ink crosses the edge between `column` and the column after it, which only a
/// ligature's bar does.
fn joined(image: &RgbaImage, column: usize) -> bool {
    let edge = column_x(column + 1);
    area_has(
        image,
        edge - 0.15 * CELL..edge + 0.15 * CELL,
        row_ys(),
        is(red()),
    )
}

/// Whether the middle of `column`'s character cell has red ink, where the box of a character
/// drawn on its own cell lies.
fn inked(image: &RgbaImage, column: usize) -> bool {
    let left = column_x(column);
    area_has(
        image,
        left + 0.35 * CELL..left + 0.65 * CELL,
        row_ys(),
        is(red()),
    )
}

#[test]
fn an_arrow_and_an_unequal_sign_draw_as_ligatures_by_default() {
    let (mut cx, window) = window_with_config("shot-ligatures-on", TEST_FONT);
    // The `é` before the last arrow takes two bytes in one character cell.
    print_at(&mut cx, window, 2, "->x  !=x  é->x");
    let image = screenshot(&mut cx, window);
    dump(&image, "ligatures-on");

    assert!(joined(&image, 2), "`->` draws as two glyphs");
    assert!(joined(&image, 7), "`!=` draws as two glyphs");
    assert!(
        joined(&image, 13),
        "`->` after `é` isn't on its character cells"
    );
    for column in [4, 9, 15] {
        assert!(
            inked(&image, column),
            "the x after a ligature left its character cell at column {column}"
        );
    }
}

#[test]
fn an_arrow_and_an_unequal_sign_draw_as_two_glyphs_with_ligatures_off() {
    let (mut cx, window) = window_with_config(
        "shot-ligatures-off",
        &format!("{TEST_FONT}ligatures = false\n"),
    );
    print_at(&mut cx, window, 2, "->x  !=x");
    let image = screenshot(&mut cx, window);
    dump(&image, "ligatures-off");

    assert!(!joined(&image, 2), "`->` draws as a ligature");
    assert!(!joined(&image, 7), "`!=` draws as a ligature");
    for column in [2, 3, 4, 7, 8, 9] {
        assert!(
            inked(&image, column),
            "no glyph on its character cell at column {column}"
        );
    }
}

#[test]
fn the_cursor_on_a_ligature_splits_it() {
    let (mut cx, window) = window_with_config("shot-ligatures-cursor", TEST_FONT);
    for (text, cursor, joins) in [
        ("->", 2, false),
        ("->", 3, false),
        ("->", 4, true),
        ("!=", 2, false),
        ("!=", 3, false),
        ("!=", 4, true),
    ] {
        print_with_cursor_at(&mut cx, window, 2, text, cursor);
        let image = screenshot(&mut cx, window);
        dump(&image, "ligatures-cursor");
        assert_eq!(
            joined(&image, 2),
            joins,
            "`{text}` with the cursor at column {cursor}"
        );
    }
}

#[test]
fn a_font_without_ligatures_paints_the_same_with_ligatures_on_and_off() {
    // The platform's default font, which has no ligatures.
    let (mut cx, window) = window_with_config("shot-ligatures-none", "");
    print_at(&mut cx, window, 2, "-> != == => <= >= www fi ffl");
    let on = screenshot(&mut cx, window);
    cx.update(|cx| {
        settings::apply(
            Config::parse("[font]\nligatures = false\n", Platform::current()),
            cx,
        );
    });
    repaint(&mut cx, window);
    let off = screenshot(&mut cx, window);
    dump(&off, "ligatures-none");

    assert!(
        on == off,
        "the window paints differently with ligatures off"
    );
}
