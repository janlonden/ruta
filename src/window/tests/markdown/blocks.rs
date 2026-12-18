//! The boxes of Rendered Markdown (`docs/design.md`, Look): a table, a code block,
//! frontmatter, a quote and a rule. The screenshots are 900 by 600 logical pixels with the
//! sidebar. The sheet runs from x = 288 to 869, its title row ends at y = 112, its row of
//! actions starts at y = 524, and the text lies 24 pixels inside each side of the sheet.

use super::super::toolbar::app_with_real_text;
use super::*;
use crate::colors::Theme;
use crate::look::text_mix;

/// The left and the right end of the text of Rendered Markdown on the sheet.
const TEXT: Range<f32> = 308.0..848.0;
/// From the bottom of the sheet's title row to the top of its row of actions.
const BODY: Range<f32> = 113.0..523.0;

/// The colors of `appearance`.
fn theme(appearance: WindowAppearance) -> Theme {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme::dark(),
        WindowAppearance::Light | WindowAppearance::VibrantLight => Theme::light(),
    }
}

/// A strip a corner inside the left edge of a box, left of its text. The edges of letters blend
/// into every color, and the box's corners blend with the sheet, so the top and bottom of a
/// box come from this strip.
const MARGIN: Range<f32> = 316.0..320.0;

/// The logical pixel of the device pixel at `device`.
fn logical(device: u32) -> f32 {
    device as f32 / SCALE
}

/// `range` of device pixels in logical pixels.
fn logical_range(range: &Range<u32>) -> Range<f32> {
    logical(range.start)..logical(range.end)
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

/// The rows of device pixels of each box whose background passes `test`, top to bottom.
fn boxes(image: &RgbaImage, test: impl Fn(Rgb) -> bool) -> Vec<Range<u32>> {
    runs(device(&BODY), |y| {
        area_has(image, MARGIN, row(logical(y)), &test)
    })
}

/// The runs of rows of device pixels between `ys` that have a pixel in `xs` that fails
/// `background`: the lines of text in a box, top to bottom.
fn text_rows(
    image: &RgbaImage,
    xs: &Range<f32>,
    ys: &Range<u32>,
    background: impl Fn(Rgb) -> bool,
) -> Vec<Range<u32>> {
    runs(ys.clone(), |y| {
        area_has(image, xs.clone(), row(logical(y)), |pixel| {
            !background(pixel)
        })
    })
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
        let is_box = near(text_mix(&theme, 0.045).into());
        let corner = crate::look::CORNER_RADIUS;
        let across = extent_where(&image, TEXT, BODY, &is_box).0;
        let [down] = &boxes(&image, &is_box)[..] else {
            panic!("{name}: one table");
        };
        let head = extent_where(&image, MARGIN, BODY, near(text_mix(&theme, 0.09).into())).1;
        // The body runs from under the head row to the table's bottom, and the corners of the
        // box blend with the sheet, so the scan stays a corner inside each side.
        let xs = logical(across.start) + corner..logical(across.end) - corner;
        let ys = head.end..down.end - (corner * SCALE) as u32;
        let rows = text_rows(&image, &xs, &ys, &is_box);
        let columns = runs(device(&xs), |x| {
            area_has(
                &image,
                logical(x)..logical(x) + 1. / SCALE,
                logical_range(&ys),
                |pixel| !is_box(pixel),
            )
        });
        // A line between rows or cells would be a run of its own.
        assert_eq!(rows.len(), 2, "{name}: {rows:?}");
        assert_eq!(columns.len(), 3, "{name}: {columns:?}");
    }
}

/// A code block with a language whose first line is wider than the block, and one without a
/// language.
const CODE: &str = "```sh\n{long}\n```\n\n```\nMMMM\n```\n";

#[test]
fn a_code_block_has_the_windows_background_and_its_language_in_its_top_right_corner() {
    let text = CODE.replace("{long}", &"echo ".repeat(30));
    for (name, appearance) in [
        ("shot-markdown-code-light", WindowAppearance::Light),
        ("shot-markdown-code-dark", WindowAppearance::Dark),
    ] {
        let (_cx, _window, image) = rendered_shot_in(name, &text, 900., appearance);
        let theme = theme(appearance);
        let is_block = near(crate::look::hsla(theme.window_background).into());
        let blocks = boxes(&image, &is_block);
        let [with_language, _] = &blocks[..] else {
            panic!("{name}: two code blocks: {blocks:?}");
        };
        let across = extent_where(&image, TEXT, logical_range(with_language), &is_block).0;
        let corner = crate::look::CORNER_RADIUS;
        let xs = logical(across.start) + corner..logical(across.end) - corner;
        let rows = text_rows(&image, &xs, with_language, &is_block);
        // The language is the first line of ink, in dim text in the block's right end, and
        // the code starts under it.
        let label = &rows[0];
        let (label_xs, _) = extent_where(&image, xs.clone(), logical_range(label), |pixel| {
            !is_block(pixel)
        });
        assert!(
            area_has(
                &image,
                xs.clone(),
                logical_range(label),
                near(crate::look::hsla(theme.dim).into())
            ),
            "{name}"
        );
        assert!(
            logical(across.end - label_xs.end) < 20.,
            "{name}: {label_xs:?} {across:?}"
        );
        assert!(
            logical(label_xs.start - across.start) > 400.,
            "{name}: {label_xs:?}"
        );
        assert!(
            rows.len() >= 2 && rows[1].start > label.end,
            "{name}: {rows:?}"
        );
    }
}

#[test]
fn a_code_block_with_no_language_shows_no_label_and_no_space_for_one() {
    let text = CODE.replace("{long}", "MMMM");
    let (_cx, _window, image) = rendered_shot_in(
        "shot-markdown-code-plain",
        &text,
        900.,
        WindowAppearance::Light,
    );
    let is_block = near(crate::look::hsla(Theme::light().window_background).into());
    let blocks = boxes(&image, &is_block);
    let [with_language, without] = &blocks[..] else {
        panic!("two code blocks: {blocks:?}");
    };
    let corner = crate::look::CORNER_RADIUS;
    let across = extent_where(&image, TEXT, logical_range(without), &is_block).0;
    let xs = logical(across.start) + corner..logical(across.end) - corner;
    // The space above the code and under it, in logical pixels.
    let space = |block: &Range<u32>| {
        let rows = text_rows(&image, &xs, block, &is_block);
        let code = rows.last().unwrap();
        let first = rows.iter().find(|run| {
            extent_where(&image, xs.clone(), logical_range(run), |pixel| {
                !is_block(pixel)
            })
            .0
            .start
                < across.start + 100
        });
        (
            logical(first.unwrap().start - block.start),
            logical(block.end - code.end),
            rows.len(),
        )
    };
    let (above, below, lines) = space(without);
    assert_eq!(lines, 1, "the code and no label");
    // The code's letters have no descenders, so they sit a little above the middle of their
    // line.
    assert!((above - below).abs() < 4., "{above} {below}");
    let (labelled_above, _, labelled_lines) = space(with_language);
    assert_eq!(labelled_lines, 2, "the label and the code");
    assert!(labelled_above > above + 10., "{labelled_above} {above}");
}

#[test]
fn a_code_block_has_its_code_as_far_from_its_left_edge_as_its_label_ends_from_its_right() {
    let (_cx, _window, image) = rendered_shot_in(
        "shot-markdown-code-inset",
        "```\nMMMM\n```\n",
        900.,
        WindowAppearance::Light,
    );
    let is_block = near(crate::look::hsla(Theme::light().window_background).into());
    let [block] = &boxes(&image, &is_block)[..] else {
        panic!("one code block");
    };
    let across = extent_where(&image, TEXT, logical_range(block), &is_block).0;
    let corner = crate::look::CORNER_RADIUS;
    let xs = logical(across.start) + corner..logical(across.end) - corner;
    let ink = extent_where(&image, xs, logical_range(block), |pixel| !is_block(pixel)).0;
    // The ink of an M starts a pixel and a half right of its place in SF Mono at 12 pixels.
    let inset = logical(ink.start - across.start);
    let padding = crate::look::CODE_BLOCK_PADDING_X;
    assert!(
        (padding..padding + 2.).contains(&inset),
        "the code's ink starts {inset} inside the block"
    );
}

#[test]
fn a_rule_is_a_short_bar_in_the_middle_of_the_sheet_and_no_line_spans_the_sheet() {
    for (name, appearance) in [
        ("shot-markdown-rule-light", WindowAppearance::Light),
        ("shot-markdown-rule-dark", WindowAppearance::Dark),
    ] {
        let (_cx, _window, image) =
            rendered_shot_in(name, "Above\n\n---\n\nBelow\n", 900., appearance);
        let theme = theme(appearance);
        // The edges of the letters at the left blend into every color, so the bar is looked
        // for right of them.
        let (xs, ys) = extent_where(
            &image,
            400.0..TEXT.end,
            BODY,
            near(text_mix(&theme, 0.16).into()),
        );
        let (width, height) = (logical(xs.end - xs.start), logical(ys.end - ys.start));
        assert!(
            (width - 40.).abs() <= 1. && (height - 3.).abs() <= 1.,
            "{name}: {width} {height}"
        );
        let middle = logical(xs.start + xs.end) / 2.;
        assert!(
            (middle - f32::midpoint(TEXT.start, TEXT.end)).abs() <= 1.,
            "{name}: {middle}"
        );
        let background = theme.terminal_background;
        let spans =
            device(&BODY).find(|&y| !area_has(&image, TEXT, row(logical(y)), is(background)));
        assert_eq!(spans, None, "{name}");
    }
}

#[test]
fn frontmatter_with_a_long_value_wraps_it_in_its_column_and_its_values_start_at_one_x() {
    let mut app = app_with_real_text();
    let long = "a long description of the repo ".repeat(8);
    let text = format!("---\ntitle: Ruta\ndescription: {long}\ntags: terminals\n---\n\nText.\n");
    let repo = testing::repo("markdown-frontmatter", &[("a.md", &text)]);
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    // GPUI looks a debug selector up by a static name.
    let rows: Vec<_> = [
        ("frontmatter-key-0", "frontmatter-value-0"),
        ("frontmatter-key-1", "frontmatter-value-1"),
        ("frontmatter-key-2", "frontmatter-value-2"),
    ]
    .into_iter()
    .map(|(key, value)| {
        let mut bounds = |selector| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
        };
        (bounds(key), bounds(value))
    })
    .collect();
    let (_, first) = rows[0];
    for (index, (key, value)) in rows.iter().enumerate() {
        assert_eq!(value.left(), first.left(), "value {index}");
        assert_eq!(value.top(), key.top(), "row {index}");
        assert!(key.right() < value.left(), "key {index}");
    }
    assert!(rows[0].1.bottom() <= rows[1].1.top() && rows[1].1.bottom() <= rows[2].1.top());
    // The first value has one line, and the long one wraps onto more lines that hold all of its
    // text, with no ellipsis.
    let (_, wrapped) = rows[1];
    let lines = (wrapped.size.height / first.size.height).round();
    assert!(lines >= 2., "{wrapped:?} {first:?}");
    let full = cx.update(|window, cx| {
        let run = gpui::TextRun {
            len: long.trim_end().len(),
            font: gpui::font(crate::look::MARKDOWN_FONT),
            color: gpui::Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = px(crate::look::frontmatter_size(cx));
        f32::from(
            window
                .text_system()
                .layout_line(long.trim_end(), size, &[run], None)
                .width,
        )
    });
    assert!(
        f32::from(wrapped.size.width) * lines >= full,
        "{wrapped:?} {full}"
    );
}

#[test]
fn frontmatter_with_a_quoted_value_and_lists_shows_their_source_text_in_the_value_column() {
    let mut app = app_with_real_text();
    let text = "---\ntitle: \"Ruta: a terminal\"\ntags: [one, two]\n\
                authors:\n  - Jan\n  - Ann\nsummary: >-\n  Folded\n  text\n---\n\nText.\n";
    let repo = testing::repo("markdown-frontmatter-source", &[("a.md", text)]);
    let (window, mut cx) = open(&repo, &mut app);
    open_rendered(&window, &["a.md"], &mut cx);
    // GPUI looks a debug selector up by a static name.
    let rows: Vec<_> = [
        ("frontmatter-key-0", "frontmatter-value-0"),
        ("frontmatter-key-1", "frontmatter-value-1"),
        ("frontmatter-key-2", "frontmatter-value-2"),
        ("frontmatter-key-3", "frontmatter-value-3"),
    ]
    .into_iter()
    .map(|(key, value)| {
        let mut bounds = |selector| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
        };
        (bounds(key), bounds(value))
    })
    .collect();
    let (_, first) = rows[0];
    for (index, (key, value)) in rows.iter().enumerate() {
        assert_eq!(value.left(), first.left(), "value {index}");
        assert_eq!(value.top(), key.top(), "row {index}");
    }
    // The block list keeps its two lines, without the indent that only places them under
    // their key.
    let (_, list) = rows[2];
    assert_eq!((list.size.height / first.size.height).round(), 2.);
    let shown = rendered_text(&window, &mut cx).unwrap();
    assert!(
        shown.starts_with(
            "title: \"Ruta: a terminal\"\ntags: [one, two]\nauthors: - Jan\n- Ann\n\
             summary: Folded text\n"
        ),
        "{shown}"
    );
}

/// A table, a code block, a quote and a rule, which fit on the sheet together.
const ALL_BOXES: &str = "| Key | Value |\n| --- | --- |\n| one | two |\n\n\
                         ```rust\nfn main() {}\n```\n\n> A quote.\n\n---\n";

#[test]
fn no_line_is_drawn_in_the_preview_of_markdown_with_a_table_a_code_block_a_quote_and_a_rule() {
    for (name, appearance) in [
        ("shot-markdown-lines-light", WindowAppearance::Light),
        ("shot-markdown-lines-dark", WindowAppearance::Dark),
    ] {
        let (_cx, _window, image) = rendered_shot_in(name, ALL_BOXES, 900., appearance);
        let theme = theme(appearance);
        let sheet = theme.terminal_background;
        // Between the sheet's left edge and the boxes there is only the sheet.
        assert!(area_is(&image, 284.0..TEXT.start, BODY, sheet), "{name}");
        // Down a strip inside each box, past its corners, each pixel is the sheet or the
        // background of a box, so no line runs along a box's top or bottom.
        let fills = [
            near(crate::look::hsla(sheet).into()),
            near(text_mix(&theme, 0.045).into()),
            near(text_mix(&theme, 0.09).into()),
            near(crate::look::hsla(theme.window_background).into()),
        ];
        let stray = count(&image, MARGIN, BODY, |pixel| {
            !fills.iter().any(|fill| fill(pixel))
        });
        assert_eq!(stray, 0, "{name}");
        // The quote's bar is 3 pixels wide in a 20 % mix, with the sheet right of it, and its
        // text is a 70 % mix.
        let bar = near(text_mix(&theme, 0.2).into());
        let (bar_xs, quote) = extent_where(&image, TEXT.start..MARGIN.start, BODY, &bar);
        assert_eq!(logical(bar_xs.end - bar_xs.start), 3., "{name}: {bar_xs:?}");
        let quote = logical_range(&quote);
        assert!(
            area_is(&image, 311.0..MARGIN.end, quote.clone(), sheet),
            "{name}"
        );
        let text = TEXT.start + 16.0..TEXT.end;
        assert!(
            area_has(
                &image,
                text.clone(),
                quote.clone(),
                near(text_mix(&theme, 0.7).into())
            ),
            "{name}"
        );
        assert!(
            !area_has(
                &image,
                text,
                quote,
                near(crate::look::hsla(theme.foreground).into())
            ),
            "{name}"
        );
    }
}
