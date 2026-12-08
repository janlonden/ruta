//! Screenshot tests of the cursor's shape, from the config file and from a program's DECSCUSR,
//! and of its blink.

use std::time::Duration;

use super::*;
use crate::colors::Theme;

/// Applies a config file's text to a screenshot window as if the file had just changed.
fn change_config(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, text: &str) {
    cx.update(|cx| settings::apply(Config::parse(text, Platform::current()), cx));
    repaint(cx, window);
}

/// The character cell of the focused terminal's cursor, in logical pixels, from the last paint.
fn cursor_cell(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> Bounds<Pixels> {
    window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            this.terminal(id).unwrap().read(cx).cursor_bounds().unwrap()
        })
        .unwrap()
}

/// What the cursor draws in its character cell, as the width and the height in device pixels
/// of the pixels that differ from the terminal's background, and whether the middle of the
/// character cell is covered.
fn drawn(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, name: &str) -> Drawn {
    let cell = cursor_cell(cx, window);
    let image = screenshot(cx, window);
    dump(&image, name);
    let background = Theme::light().terminal_background;
    let xs = f32::from(cell.left())..f32::from(cell.right());
    let ys = f32::from(cell.top())..f32::from(cell.bottom());
    let differs = |pixel| pixel != background;
    let (columns, rows) = if area_has(&image, xs.clone(), ys.clone(), differs) {
        extent_where(&image, xs, ys, differs)
    } else {
        (0..0, 0..0)
    };
    let middle = cell.center();
    let [r, g, b, _] = image
        .get_pixel(
            (f32::from(middle.x) * SCALE) as u32,
            (f32::from(middle.y) * SCALE) as u32,
        )
        .0;
    Drawn {
        width: columns.len() as f32,
        height: rows.len() as f32,
        cell_width: f32::from(cell.size.width) * SCALE,
        cell_height: f32::from(cell.size.height) * SCALE,
        covers_middle: Rgb { r, g, b } != background,
    }
}

#[derive(Debug)]
struct Drawn {
    width: f32,
    height: f32,
    cell_width: f32,
    cell_height: f32,
    covers_middle: bool,
}

impl Drawn {
    /// Whether the cursor is a bar of 2 logical pixels down the whole character cell. A cell
    /// that starts between device pixels adds one device pixel of blend.
    fn is_bar(&self) -> bool {
        self.width <= 5. && self.height >= self.cell_height - 1. && !self.covers_middle
    }

    /// Whether the cursor is a line of 2 logical pixels across the whole character cell.
    fn is_underline(&self) -> bool {
        self.height <= 5. && self.width >= self.cell_width - 1. && !self.covers_middle
    }

    /// Whether the cursor draws nothing.
    fn is_hidden(&self) -> bool {
        self.width == 0. && self.height == 0.
    }

    /// Whether the cursor fills the whole character cell.
    fn is_block(&self) -> bool {
        self.width >= self.cell_width - 1.
            && self.height >= self.cell_height - 1.
            && self.covers_middle
    }
}

/// A clear screen with the cursor away from the corner, where nothing else draws. The `x` in
/// the corner lets `print` find text on the screen again.
const CLEAR: &str = "\x1b[2J\x1b[Hx\x1b[3;5H";

#[test]
fn the_cursor_is_a_bar_or_an_underline_when_the_config_file_says_so() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-cursor-shape"));
    print(&mut cx, window, CLEAR);
    let block = drawn(&mut cx, window, "cursor-block");
    assert!(block.is_block(), "{block:?}");

    change_config(&mut cx, window, "[cursor]\nshape = \"bar\"\n");
    let bar = drawn(&mut cx, window, "cursor-bar");
    assert!(bar.is_bar(), "{bar:?}");

    change_config(&mut cx, window, "[cursor]\nshape = \"underline\"\n");
    let underline = drawn(&mut cx, window, "cursor-underline");
    assert!(underline.is_underline(), "{underline:?}");
}

#[test]
fn a_programs_cursor_wins_over_the_config_file_until_the_program_resets_it() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-cursor-program"));
    change_config(&mut cx, window, "[cursor]\nshape = \"bar\"\n");
    // A steady block, which is also the cursor of a config file that sets none.
    print(&mut cx, window, &format!("{CLEAR}\x1b[2 q"));
    let program = drawn(&mut cx, window, "cursor-program-block");
    assert!(program.is_block(), "{program:?}");

    change_config(&mut cx, window, "[cursor]\nshape = \"underline\"\n");
    let after_change = drawn(&mut cx, window, "cursor-program-block-after-change");
    assert!(after_change.is_block(), "{after_change:?}");

    print(&mut cx, window, "\x1b[0 q");
    let reset = drawn(&mut cx, window, "cursor-program-reset");
    assert!(reset.is_underline(), "{reset:?}");
}

/// Moves the clock on by `duration` and paints the window again.
fn advance(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, duration: Duration) {
    cx.advance_clock(duration);
    cx.run_until_parked();
    repaint(cx, window);
}

/// Types `a` into the focused terminal, and waits until the shell's echo of it shows without
/// moving the clock, so the key and the output that moves the cursor start the blink over at
/// the same time.
fn type_a(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) {
    let keystroke = gpui::Keystroke {
        modifiers: gpui::Modifiers::default(),
        key: "a".into(),
        key_char: Some("a".into()),
    };
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_keystroke(keystroke, cx);
    })
    .unwrap();
    testing::wait_for("the shell echoes the key", || {
        cx.run_until_parked();
        window
            .read_with(cx, |this, cx| {
                let id = this.arrangement().focused().unwrap();
                let view = this.terminal(id).unwrap().read(cx);
                let term = view.pty().term().lock();
                term.renderable_content()
                    .display_iter
                    .any(|cell| cell.c == 'a')
            })
            .unwrap()
    });
    repaint(cx, window);
}

#[test]
fn a_blinking_cursor_hides_and_shows_until_a_key_starts_it_over_and_blink_off_keeps_it_shown() {
    let (mut cx, window) = screenshot_window(&testing::folder("shot-cursor-blink"));
    print(&mut cx, window, CLEAR);
    change_config(&mut cx, window, "[cursor]\nshape = \"bar\"\nblink = true\n");
    let half = Duration::from_millis(530);
    let shown = |cx: &mut HeadlessAppContext, name| drawn(cx, window, name).is_bar();
    let hidden = |cx: &mut HeadlessAppContext, name| drawn(cx, window, name).is_hidden();

    assert!(shown(&mut cx, "cursor-blink-start"));
    advance(&mut cx, window, half);
    assert!(hidden(&mut cx, "cursor-blink-off"));
    advance(&mut cx, window, half);
    assert!(shown(&mut cx, "cursor-blink-on"));
    advance(&mut cx, window, half);
    assert!(hidden(&mut cx, "cursor-blink-off-again"));

    // Without the key, the cursor would stay hidden until 530 milliseconds after it hid.
    type_a(&mut cx, window);
    assert!(shown(&mut cx, "cursor-blink-key"));
    advance(&mut cx, window, Duration::from_millis(300));
    assert!(shown(&mut cx, "cursor-blink-key-later"));
    advance(&mut cx, window, Duration::from_millis(230));
    assert!(hidden(&mut cx, "cursor-blink-key-off"));

    change_config(&mut cx, window, "[cursor]\nshape = \"bar\"\n");
    assert!(shown(&mut cx, "cursor-steady"));
    advance(&mut cx, window, half);
    assert!(shown(&mut cx, "cursor-steady-later"));
}
