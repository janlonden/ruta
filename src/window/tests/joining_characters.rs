//! Screenshot tests of joining characters, which meet across lines and columns.

use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::*;
use crate::colors::Theme;

/// Writes `bytes` into the focused terminal's screen as if its program had printed them, once
/// the shell has printed its prompt, and paints the window again.
fn print(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, bytes: &str) {
    wait_until("a prompt", cx, window, |this, cx| {
        let id = this.arrangement().focused().unwrap();
        let view = this.terminal(id).unwrap().read(cx);
        let term = view.pty().term().lock();
        term.renderable_content()
            .display_iter
            .any(|cell| !cell.c.is_whitespace())
    });
    window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let view = this.terminal(id).unwrap().read(cx);
            let mut term = view.pty().term().lock();
            let mut processor: Processor<StdSyncHandler> = Processor::new();
            processor.advance(&mut *term, bytes.as_bytes());
        })
        .unwrap();
    cx.update_window(window.into(), |_, window, _| window.refresh())
        .unwrap();
    cx.run_until_parked();
}

/// The smallest rectangle of device pixels, as ranges of x and y, that holds every pixel of
/// the color.
fn extent(image: &RgbaImage, color: Rgb) -> (Range<u32>, Range<u32>) {
    let pixels: Vec<(u32, u32)> = image
        .enumerate_pixels()
        .filter(|(_, _, pixel)| {
            let [r, g, b, _] = pixel.0;
            Rgb { r, g, b } == color
        })
        .map(|(x, y, _)| (x, y))
        .collect();
    let xs = pixels.iter().map(|&(x, _)| x);
    let ys = pixels.iter().map(|&(_, y)| y);
    (
        xs.clone().min().unwrap()..xs.max().unwrap() + 1,
        ys.clone().min().unwrap()..ys.max().unwrap() + 1,
    )
}

/// Whether the device pixel at `column` and `line` has the color.
fn has_color(image: &RgbaImage, column: u32, line: u32, color: Rgb) -> bool {
    let [red, green, blue, _] = image.get_pixel(column, line).0;
    Rgb {
        r: red,
        g: green,
        b: blue,
    } == color
}

#[test]
fn full_blocks_meet_across_lines_and_columns() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-joining-blocks"));
    let red = Theme::light().ansi[1];
    // Four full blocks across from the top left one and three under it, with the cursor
    // hidden and sent home, so anything the shell prints later lands away from them.
    print(
        &mut cx,
        window,
        "\x1b[?25l\x1b[2J\x1b[5;3H\x1b[31m████\x1b[6;3H█\x1b[7;3H█\x1b[8;3H█\x1b[0m\x1b[H",
    );
    let image = screenshot(&mut cx, window);
    dump(&image, "joining-blocks");

    let (xs, ys) = extent(&image, red);
    // Four lines of 18 pixels are higher than four columns of about 7 are wide.
    assert!(ys.len() > xs.len(), "the blocks span {xs:?} by {ys:?}");
    let column = xs.start + 1;
    let gaps: Vec<u32> = ys
        .clone()
        .filter(|&y| !has_color(&image, column, y, red))
        .collect();
    assert_eq!(
        gaps,
        Vec::<u32>::new(),
        "rows between lines without the block's color"
    );
    let line = ys.start + 1;
    let seams: Vec<u32> = xs
        .clone()
        .filter(|&x| !has_color(&image, x, line, red))
        .collect();
    assert_eq!(
        seams,
        Vec::<u32>::new(),
        "columns between blocks without the block's color"
    );
}

/// Whether the device pixels in `run` that have the color follow each other with no gap.
fn unbroken(run: impl Iterator<Item = bool>) -> bool {
    let colored: Vec<usize> = run
        .enumerate()
        .filter(|&(_, colored)| colored)
        .map(|(index, _)| index)
        .collect();
    match (colored.first(), colored.last()) {
        (Some(first), Some(last)) => last - first + 1 == colored.len(),
        _ => false,
    }
}

#[test]
fn the_sides_of_a_box_meet_across_lines_and_columns() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-joining-box"));
    let blue = Theme::light().ansi[4];
    print(
        &mut cx,
        window,
        "\x1b[?25l\x1b[2J\x1b[5;3H\x1b[34m╭────╮\x1b[6;3H│    │\x1b[7;3H│    │\x1b[8;3H╰────╯\x1b[0m\x1b[H",
    );
    let image = screenshot(&mut cx, window);
    dump(&image, "joining-box");

    let (xs, ys) = extent(&image, blue);
    assert!(ys.len() > 2 * 18, "the box spans {xs:?} by {ys:?}");
    for x in [xs.start, xs.end - 1] {
        let side = ys.clone().map(|y| has_color(&image, x, y, blue));
        assert!(unbroken(side), "the side at x {x} has a gap");
    }
    for y in [ys.start, ys.end - 1] {
        let side = xs.clone().map(|x| has_color(&image, x, y, blue));
        assert!(unbroken(side), "the side at y {y} has a gap");
    }
}

#[test]
fn a_powerline_arrow_carries_on_from_the_background_beside_it_to_a_point() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-joining-powerline"));
    let blue = Theme::light().ansi[4];
    // A prompt segment with a blue background, then an arrow in the same blue.
    print(
        &mut cx,
        window,
        "\x1b[?25l\x1b[2J\x1b[5;3H\x1b[44m    \x1b[0;34m\u{e0b0}\x1b[0m\x1b[H",
    );
    let image = screenshot(&mut cx, window);
    dump(&image, "joining-powerline");

    let (xs, ys) = extent(&image, blue);
    for y in ys.clone() {
        let row = xs.clone().map(|x| has_color(&image, x, y, blue));
        assert!(unbroken(row), "the row at y {y} has a gap");
    }
    let tip = xs.end - 1;
    let tip_rows: Vec<u32> = ys
        .clone()
        .filter(|&y| has_color(&image, tip, y, blue))
        .collect();
    let third = ys.len() as u32 / 3;
    assert!(
        tip_rows
            .iter()
            .all(|&y| ys.start + third <= y && y < ys.end - third),
        "the point is at rows {tip_rows:?} of {ys:?}"
    );
}
