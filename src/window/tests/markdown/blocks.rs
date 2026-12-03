//! The boxes of Rendered Markdown (`docs/design.md`, Look): a table, a code block,
//! frontmatter, a quote and a rule. The screenshots are 900 by 600 logical pixels with the
//! sidebar. The sheet runs from x = 288 to 869, its title row ends at y = 112, its row of
//! actions starts at y = 524, and the text lies 24 pixels inside each side of the sheet.

use super::*;
use crate::colors::{Theme, mix};

/// The left and the right end of the text of Rendered Markdown on the sheet.
const TEXT: Range<f32> = 312.0..845.0;
/// From the bottom of the sheet's title row to the top of its row of actions.
const BODY: Range<f32> = 113.0..523.0;

/// The colors of `appearance`.
fn theme(appearance: WindowAppearance) -> Theme {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme::dark(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => Theme::light(),
    }
}

/// `share` of the text color over the sheet's background, as the design gives a mix.
fn text_mix(theme: &Theme, share: f32) -> Rgba {
    crate::look::hsla(mix(theme.foreground, theme.terminal_background, share)).into()
}

/// The runs of device pixels in `along` that `has_ink`: the lines of text in a box, or its
/// columns of text. A gap of up to 4 logical pixels stays inside a run, as between two letters.
fn runs(along: Range<u32>, has_ink: impl Fn(u32) -> bool) -> Vec<Range<u32>> {
    let inked: Vec<u32> = along.filter(|&at| has_ink(at)).collect();
    inked
        .chunk_by(|a, b| b - a <= 4 * SCALE as u32)
        .map(|run| run[0]..run[run.len() - 1] + 1)
        .collect()
}

/// A table of three columns, its head row and two rows of short words.
const TABLE: &str = "| Key | Value | Note |\n| --- | --- | --- |\n| one | two | three |\n\
                     | four | five | six |\n";

#[test]
fn a_tables_body_has_the_box_color_and_no_line_between_its_rows_and_cells() {
    for (name, appearance) in [
        ("shot-markdown-table-light", WindowAppearance::Light),
        ("shot-markdown-table-dark", WindowAppearance::Dark),
    ] {
        let (_cx, _window, image) = rendered_shot_in(name, TABLE, 900., appearance);
        let theme = theme(appearance);
        let is_box = near(text_mix(&theme, 0.045));
        let corner = crate::look::CORNER_RADIUS;
        // The edges of letters blend into every color, so the table's top and bottom come from
        // a strip left of its text, past its rounded corners.
        let margin = TEXT.start + corner..TEXT.start + corner + 4.;
        let across = extent_where(&image, TEXT, BODY, &is_box).0;
        let down = extent_where(&image, margin.clone(), BODY, &is_box).1;
        let head = extent_where(&image, margin, BODY, near(text_mix(&theme, 0.09))).1;
        let logical = |device: u32| device as f32 / SCALE;
        // The body runs from under the head row to the table's bottom, and the corners of the
        // box blend with the sheet, so the scan stays a corner inside each side.
        let xs = logical(across.start) + corner..logical(across.end) - corner;
        let ys = logical(head.end)..logical(down.end) - corner;
        let device = |range: &Range<f32>| (range.start * SCALE) as u32..(range.end * SCALE) as u32;
        let ink = |pixel: Rgb| !is_box(pixel);
        let rows = runs(device(&ys), |y| {
            area_has(&image, xs.clone(), row(logical(y)), ink)
        });
        let columns = runs(device(&xs), |x| {
            area_has(&image, logical(x)..logical(x) + 1. / SCALE, ys.clone(), ink)
        });
        // A line between rows or cells would be a run of its own.
        assert_eq!(rows.len(), 2, "{name}: {rows:?}");
        assert_eq!(columns.len(), 3, "{name}: {columns:?}");
    }
}
