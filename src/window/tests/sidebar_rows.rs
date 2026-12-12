//! The look of the sidebar's rows in screenshots: the selected entry's background under the
//! pointer, and the ellipsis of an entry too long for its row (`docs/design.md`, Sidebar and
//! Look). Each test takes the four looks of the details audit.

use gpui::{
    FontWeight, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, Point, point,
};

use super::*;
use crate::actions::ShowChangesList;
use crate::look::{self, ENTRY_PADDING, PART_GAP, ROW_HEIGHT, SIDEBAR_INSET, SIDEBAR_WIDTH};
use crate::testing::write;

/// Light and dark, at the default font size and at 16, a change of 4.
const LOOKS: [(bool, i32); 4] = [(false, 0), (true, 0), (false, 4), (true, 4)];

/// How far a pixel's channels lie from a color's, summed, for it to count as drawn on it.
const INK: u32 = 150;

fn set_look(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<RutaWindow>,
    (dark, change): (bool, i32),
) {
    follow_appearance(cx, window, appearance(dark));
    cx.update(|cx| settings::set_font_size_change(change, cx));
    repaint(cx, window);
}

/// Where the sidebar's lines lie at the current font size, and the width of a character, in
/// logical pixels.
struct Rows {
    top: f32,
    height: f32,
    width: f32,
    character: f32,
}

impl Rows {
    fn of(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> Rows {
        cx.update_window(window.into(), |_, window, cx| Rows {
            top: look::toolbar_height(cx),
            height: look::scaled(ROW_HEIGHT, cx),
            width: look::scaled(SIDEBAR_WIDTH, cx),
            character: look::text_width("m", FontWeight::NORMAL, window, cx),
        })
        .unwrap()
    }

    fn line(&self, index: usize) -> Range<f32> {
        let top = self.top + index as f32 * self.height;
        top..top + self.height
    }

    /// Where an entry's text starts, after its one-character mark.
    fn text_start(&self) -> f32 {
        SIDEBAR_INSET + ENTRY_PADDING + self.character + PART_GAP
    }
}

fn theme(cx: &mut HeadlessAppContext) -> crate::colors::Theme {
    cx.update(|cx| look::theme(cx).clone())
}

fn distance(pixel: Rgb, color: Rgb) -> u32 {
    u32::from(pixel.r.abs_diff(color.r))
        + u32::from(pixel.g.abs_diff(color.g))
        + u32::from(pixel.b.abs_diff(color.b))
}

/// A pixel within a step of antialiasing of the core of a glyph in `color`.
fn close_to(color: Rgb) -> impl Fn(Rgb) -> bool {
    move |pixel| distance(pixel, color) <= 72
}

/// The color of an entry's background on `line`, left of its text.
fn background_of(image: &RgbaImage, line: &Range<f32>) -> Rgb {
    let x = ((SIDEBAR_INSET + 1.) * SCALE) as u32;
    let y = (f32::midpoint(line.start, line.end) * SCALE) as u32;
    let [red, green, blue, _] = image.get_pixel(x, y).0;
    Rgb {
        r: red,
        g: green,
        b: blue,
    }
}

/// A click with the left button at `at`, after which the pointer stays there.
fn click(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, at: Point<Pixels>) {
    let modifiers = Modifiers::default();
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers,
    };
    send(cx, window, PlatformInput::MouseMove(moved));
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers,
        click_count: 1,
        first_mouse: false,
    };
    send(cx, window, PlatformInput::MouseDown(down));
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers,
        click_count: 1,
    };
    send(cx, window, PlatformInput::MouseUp(up));
    repaint(cx, window);
}

/// Whether the text drawn in a rectangle given in logical pixels on `background` ends in an
/// ellipsis. The dots of an ellipsis sit on the baseline, so the last half character holds
/// ink only low in the text's height, where a cut letter reaches higher.
fn ends_in_ellipsis(
    image: &RgbaImage,
    xs: Range<f32>,
    ys: Range<f32>,
    character: f32,
    background: Rgb,
) -> bool {
    let ink = |pixel| distance(pixel, background) > INK;
    let (columns, rows) = extent_where(image, xs, ys.clone(), ink);
    let last = (columns.end as f32 - character / 2. * SCALE) / SCALE..columns.end as f32 / SCALE;
    let (_, dots) = extent_where(image, last, ys, ink);
    let text_height = rows.end - rows.start;
    let middle = rows.start + text_height / 2;
    (dots.end - dots.start) * 4 <= text_height && dots.start > middle
}

#[test]
fn a_clicked_sidebar_entry_under_the_pointer_has_the_background_of_a_box() {
    let repo = testing::repo("shot-sidebar-click", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let (mut cx, window) = screenshot_window_with_sidebar(&repo);
    wait_until(
        "the sidebar lists the files",
        &mut cx,
        window,
        |this, cx| this.sidebar(cx).lines().len() == 2,
    );
    for (index, look) in LOOKS.into_iter().enumerate() {
        set_look(&mut cx, window, look);
        let rows = Rows::of(&mut cx, window);
        let line = rows.line(index % 2);
        click(
            &mut cx,
            window,
            point(px(rows.width / 2.), px(f32::midpoint(line.start, line.end))),
        );
        let image = screenshot(&mut cx, window);
        dump(&image, &format!("sidebar-click-{index}"));
        // The entry's left edge between its corners, where no text is drawn.
        let edge = SIDEBAR_INSET..SIDEBAR_INSET + 2.;
        assert!(
            area_is(
                &image,
                edge,
                line.start + 8.0..line.end - 8.,
                theme(&mut cx).box_background
            ),
            "in the look {look:?}"
        );
    }
}

#[test]
fn a_name_too_long_for_its_row_in_the_file_tree_ends_in_an_ellipsis() {
    let name = "a-file-with-a-rather-long-name-that-does-not-fit-in-the-sidebar-at-all.txt";
    let repo = testing::repo("shot-sidebar-long-name", &[(name, "a\n")]);
    let (mut cx, window) = screenshot_window_with_sidebar(&repo);
    wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
        this.sidebar(cx).lines().len() == 1
    });
    for (index, look) in LOOKS.into_iter().enumerate() {
        set_look(&mut cx, window, look);
        let rows = Rows::of(&mut cx, window);
        let line = rows.line(0);
        let image = screenshot(&mut cx, window);
        dump(&image, &format!("sidebar-long-name-{index}"));
        let background = background_of(&image, &line);
        assert!(
            ends_in_ellipsis(
                &image,
                rows.text_start()..rows.width,
                line,
                rows.character,
                background
            ),
            "in the look {look:?}"
        );
    }
}

#[test]
fn a_change_shows_its_file_name_first_and_its_folder_dim_and_cut_after_it() {
    let path = "a/very/deep/folder/structure/with/many/levels/file.txt";
    let repo = testing::repo("shot-sidebar-deep-change", &[(path, "a\n")]);
    write(&repo, path, "a\nb\n");
    let (mut cx, window) = screenshot_window_with_sidebar(&repo);
    wait_until(
        "the sidebar lists the change",
        &mut cx,
        window,
        |this, cx| this.sidebar(cx).changed_files() == 1,
    );
    dispatch(&mut cx, window, ShowChangesList);
    for (index, look) in LOOKS.into_iter().enumerate() {
        set_look(&mut cx, window, look);
        let rows = Rows::of(&mut cx, window);
        // The entry is under the heading "Unstaged".
        let line = rows.line(1);
        let image = screenshot(&mut cx, window);
        dump(&image, &format!("sidebar-deep-change-{index}"));
        let theme = theme(&mut cx);
        let background = background_of(&image, &line);
        let name_end = rows.text_start() + 8. * rows.character;
        assert!(
            area_has(
                &image,
                rows.text_start()..name_end,
                line.clone(),
                close_to(theme.foreground)
            ),
            "file.txt in the look {look:?}"
        );
        // The counts, "+1 −0", end the row.
        let (counts_xs, _) = extent_where(
            &image,
            name_end..rows.width,
            line.clone(),
            close_to(theme.green()),
        );
        let folder = name_end + PART_GAP..counts_xs.start as f32 / SCALE - PART_GAP;
        assert!(
            area_has(&image, folder.clone(), line.clone(), close_to(theme.dim)),
            "a dim folder in the look {look:?}"
        );
        assert!(
            !area_has(
                &image,
                folder.clone(),
                line.clone(),
                close_to(theme.foreground)
            ),
            "only the dim folder in the look {look:?}"
        );
        assert!(
            ends_in_ellipsis(&image, folder, line, rows.character, background),
            "a cut folder in the look {look:?}"
        );
    }
}
