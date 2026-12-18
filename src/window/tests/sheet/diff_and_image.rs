//! Screenshots of a diff and an image on the sheet (`docs/design.md`, Look), in a window of
//! 1400 by 800 logical pixels with the sidebar. The usual sheet spans x = 350 to 1050 and
//! y = 68 to 776, and an image drawn wider than its body widens it. The body lies 12 pixels in
//! from the sheet's left and right edges, between the row with the file's name and the row of
//! actions.

use std::collections::HashMap;

use super::*;
use crate::actions::{OpenEntry, ShowChangesList};
use crate::colors::Theme;

/// The x and y of the sheet's body.
const BODY: (Range<f32>, Range<f32>) = (362.0..1038.0, 112.0..732.0);

/// A file of 60 lines, of which every seventh is longer than 80 characters.
fn source() -> String {
    (1..=60)
        .map(|line| {
            if line % 7 == 0 {
                format!(
                    "let line_{line} = \"a line that runs past eighty characters, so the diff \
                     scrolls it sideways\";\n"
                )
            } else {
                format!("let line_{line} = {line};\n")
            }
        })
        .collect()
}

/// `source` with a long line added, a line removed beside a changed one, and another line
/// removed, in three hunks.
fn changed() -> String {
    source()
        .lines()
        .enumerate()
        .flat_map(|(index, line)| match index {
            3 => vec![
                "let added = \"an added line that is longer than eighty characters, to see \
                 where it ends\";"
                    .to_string(),
                line.to_string(),
            ],
            25 | 50 => vec![],
            26 => vec![format!("{line} // changed")],
            _ => vec![line.to_string()],
        })
        .map(|line| line + "\n")
        .collect()
}

/// Opens a window in a repo with `a.rs`, in dark or light mode, lets `change` change the repo,
/// and opens the first change in the preview.
fn open_first_change(
    name: &str,
    dark: bool,
    change: impl FnOnce(&Path),
) -> (HeadlessAppContext, WindowHandle<RutaWindow>) {
    let repo = testing::repo(name, &[("a.rs", &source())]);
    change(&repo);
    let (mut cx, window) = open_headless(&repo, size(px(1400.), px(800.)), |this, _| this);
    follow_appearance(&mut cx, window, appearance(dark));
    wait_until(
        "the sidebar lists the change",
        &mut cx,
        window,
        |this, cx| this.sidebar(cx).changed_files() > 0,
    );
    dispatch(&mut cx, window, ShowChangesList);
    dispatch(&mut cx, window, OpenEntry);
    wait_until("the preview loads", &mut cx, window, |this, cx| {
        this.preview()
            .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
    });
    (cx, window)
}

/// The color that most pixels of the row of device pixels at `y` have, between `xs`.
fn background_of_row(image: &RgbaImage, xs: &Range<f32>, y: u32) -> Rgb {
    let counts = device(xs).fold(HashMap::new(), |mut counts, x| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        *counts.entry((r, g, b)).or_insert(0) += 1;
        counts
    });
    let ((r, g, b), _) = counts.into_iter().max_by_key(|&(_, count)| count).unwrap();
    Rgb { r, g, b }
}

/// Whether `pixel` is the green of an added line or the red of a removed one.
fn is_added_or_removed(pixel: Rgb) -> bool {
    let (r, g, b) = (i32::from(pixel.r), i32::from(pixel.g), i32::from(pixel.b));
    (g > r + 6 && g > b) || (r > g + 6 && r > b)
}

/// Opens the diff of `changed` and checks that each row of the body has the sheet's background
/// behind the line numbers and behind the text, unless it is an added or a removed line.
fn the_diff_has_the_sheets_background(theme: &Theme, dark: bool) {
    let name = &shot("diff", dark);
    let (mut cx, window) = open_first_change(name, dark, |repo| {
        testing::write(repo, "a.rs", &changed());
    });
    let image = screenshot(&mut cx, window);
    dump(&image, name);
    let (_, ys) = BODY;
    // Left of the line numbers, and right of the short lines of code.
    let strips = [362.0..370.0, 972.0..1038.0];
    let backgrounds: Vec<Rgb> = device(&ys)
        .flat_map(|y| strips.iter().map(move |xs| (xs, y)))
        .map(|(xs, y)| background_of_row(&image, xs, y))
        .collect();
    assert!(
        backgrounds.iter().any(|&each| is_added_or_removed(each)),
        "the diff shows its added and removed lines"
    );
    let other = backgrounds
        .into_iter()
        .find(|&each| each != theme.terminal_background && !is_added_or_removed(each));
    assert_eq!(other, None);
    // An added line's background spans the body, so GPUI Kit keeps no frame of its own around
    // the diff.
    let (xs, _) = extent_where(&image, BODY.0, BODY.1, is_added_or_removed);
    assert_eq!(xs, device(&BODY.0));
}

/// The rows of device pixels from the body's top to the first row of an added or removed
/// line, whose background spans the body.
fn above_the_first_change(image: &RgbaImage) -> Range<f32> {
    let (xs, ys) = BODY;
    let (_, changed) = extent_where(
        image,
        xs.start..xs.start + 4.,
        ys.clone(),
        is_added_or_removed,
    );
    ys.start..changed.start as f32 / SCALE
}

#[test]
fn a_diff_shows_no_row_of_kits_above_its_first_hunk() {
    for (theme, dark) in [(Theme::light(), false), (Theme::dark(), true)] {
        let name = &shot("diff-top", dark);
        let (mut cx, window) = open_first_change(name, dark, |repo| {
            testing::write(repo, "a.rs", &changed());
        });
        let image = screenshot(&mut cx, window);
        dump(&image, name);
        // GPUI Kit's row names the file and counts its added and removed lines at its right
        // end. Lines 1 to 3 are short, so above the first added line the right end of the
        // body is empty.
        let right_end = BODY.0.end - 80.0..BODY.0.end;
        assert!(area_is(
            &image,
            right_end,
            above_the_first_change(&image),
            theme.terminal_background
        ));
    }
}

#[test]
fn a_diff_has_one_background_apart_from_its_added_and_removed_lines_in_light_mode() {
    the_diff_has_the_sheets_background(&Theme::light(), false);
}

#[test]
fn a_diff_has_one_background_apart_from_its_added_and_removed_lines_in_dark_mode() {
    the_diff_has_the_sheets_background(&Theme::dark(), true);
}

/// The x of the window, where an image on a sheet of any width lies.
const WINDOW_ACROSS: Range<f32> = 0.0..1400.0;

/// Opens an untracked PNG of `width` by `height` pixels in one color, and returns the
/// rectangle of device pixels that the color covers once the image has decoded.
fn image_extent(name: &str, width: u32, height: u32, dark: bool) -> (Range<u32>, Range<u32>) {
    const MAGENTA: Rgb = Rgb {
        r: 200,
        g: 40,
        b: 160,
    };
    let (mut cx, window) = open_first_change(name, dark, |repo| {
        testing::write_bytes(repo, "b.png", &png(width, height, MAGENTA));
    });
    let (_, ys) = BODY;
    let mut image = screenshot(&mut cx, window);
    testing::wait_for("the image decodes", || {
        cx.run_until_parked();
        repaint(&mut cx, window);
        image = screenshot(&mut cx, window);
        area_has(&image, WINDOW_ACROSS, ys.clone(), is(MAGENTA))
    });
    dump(&image, name);
    extent_where(&image, WINDOW_ACROSS, ys, is(MAGENTA))
}

/// The name of a screenshot in dark or light mode.
fn shot(name: &str, dark: bool) -> String {
    format!("shot-sheet-{name}-{}", if dark { "dark" } else { "light" })
}

/// Whether an image's extent covers `body` from edge to edge. A device pixel at each edge may
/// blend the image with the sheet.
fn spans(extent: &Range<u32>, body: Range<f32>) -> bool {
    let body = device(&body);
    extent.start.abs_diff(body.start) <= 1 && extent.end.abs_diff(body.end) <= 1
}

/// Whether an image's extent is `pixels` logical pixels long. The image sits in the middle of
/// the body, which can put its edges between device pixels, where they blend with the sheet.
fn is_long(extent: &Range<u32>, pixels: u32) -> bool {
    extent.len().abs_diff((pixels as f32 * SCALE) as usize) <= 2
}

#[test]
fn a_small_image_keeps_its_size_on_the_usual_sheet() {
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("small-image", dark), 48, 32, dark);
        assert!(is_long(&xs, 48), "{xs:?}");
        assert!(is_long(&ys, 32), "{ys:?}");
        assert!(xs.start >= device(&BODY.0).start && xs.end <= device(&BODY.0).end);
    }
}

#[test]
fn a_wide_image_widens_the_sheet_and_keeps_its_size() {
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("wide-image", dark), 900, 300, dark);
        assert!(is_long(&xs, 900), "{xs:?}");
        assert!(is_long(&ys, 300), "{ys:?}");
    }
}

#[test]
fn an_image_wider_than_the_widest_sheet_is_scaled_down_to_its_body() {
    // The terminals span x = 264 to 1392. The sheet is as wide as them less 24 at each side,
    // from 160 to 1240 on the window's middle, with its body 12 pixels inside the sheet.
    let widest_body = 172.0..1228.0;
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("very-wide-image", dark), 2400, 400, dark);
        assert!(spans(&xs, widest_body.clone()), "{xs:?}");
        assert!(ys.len().abs_diff(xs.len() / 6) <= 2, "{ys:?}");
    }
}

#[test]
fn a_tall_image_is_scaled_down_to_the_bodys_height() {
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("tall-image", dark), 400, 1600, dark);
        assert!(spans(&ys, BODY.1), "{ys:?}");
        assert!(xs.len().abs_diff(ys.len() / 4) <= 2, "{xs:?}");
    }
}

#[test]
fn an_image_1000_by_2000_is_scaled_down_to_the_bodys_height_on_the_usual_sheet() {
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("image-1000-by-2000", dark), 1000, 2000, dark);
        assert!(spans(&ys, BODY.1), "{ys:?}");
        assert!(xs.len().abs_diff(ys.len() / 2) <= 2, "{xs:?}");
        assert!(xs.start >= device(&BODY.0).start && xs.end <= device(&BODY.0).end);
    }
}

#[test]
fn a_wide_image_taller_than_the_body_gets_a_sheet_as_wide_as_it_is_drawn() {
    // At the body's 620 pixels of height, 1600 by 1000 is drawn about 992 wide, less than the
    // widest body of 1064.
    for dark in [false, true] {
        let (xs, ys) = image_extent(&shot("wide-and-tall-image", dark), 1600, 1000, dark);
        assert!(spans(&ys, BODY.1), "{ys:?}");
        assert!(is_long(&xs, 992), "{xs:?}");
    }
}

/// Opens a PNG file that holds text, which GPUI can't decode, and returns the rectangle of
/// device pixels in the body that differ from the sheet once the message shows.
fn broken_image_message(name: &str, theme: &Theme, dark: bool) -> (Range<u32>, Range<u32>) {
    let (mut cx, window) = open_first_change(name, dark, |repo| {
        testing::write(repo, "broken.png", "not a png");
    });
    let (xs, ys) = BODY;
    let not_sheet = |pixel: Rgb| pixel != theme.terminal_background;
    let mut image = screenshot(&mut cx, window);
    testing::wait_for("the message shows", || {
        cx.run_until_parked();
        repaint(&mut cx, window);
        image = screenshot(&mut cx, window);
        area_has(&image, xs.clone(), ys.clone(), not_sheet)
    });
    dump(&image, name);
    extent_where(&image, xs, ys, not_sheet)
}

/// Whether `extent`'s middle lies within 2 logical pixels of `body`'s middle.
fn in_the_middle(extent: &Range<u32>, body: &Range<f32>) -> bool {
    let middle = (extent.start + extent.end) as f32 / 2. / SCALE;
    (middle - f32::midpoint(body.start, body.end)).abs() <= 2.
}

#[test]
fn an_image_that_cant_be_shown_has_its_message_in_the_middle_of_the_body() {
    for (theme, dark) in [(Theme::light(), false), (Theme::dark(), true)] {
        let (xs, ys) = broken_image_message(&shot("broken-image", dark), &theme, dark);
        assert!(in_the_middle(&xs, &BODY.0), "{xs:?}");
        assert!(in_the_middle(&ys, &BODY.1), "{ys:?}");
    }
}
