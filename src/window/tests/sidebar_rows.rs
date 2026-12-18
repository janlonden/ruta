//! The look of the sidebar's rows in screenshots: the selected entry's background under the
//! pointer, and the ellipsis of an entry too long for its row (`docs/design.md`, Sidebar and
//! Look). Each test takes the four looks of the details audit.

use gpui::{
    FontWeight, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, Point, point,
};

use super::*;
use crate::actions::ShowChangesList;
use crate::colors::Theme;
use crate::look::{
    self, ARROW_GAP, ENTRY_PADDING, GAP, PART_GAP, ROW_CORNER, SIDEBAR_INSET, SIDEBAR_SWITCH_GAP,
    SIDEBAR_TOP_INSET, SIDEBAR_WIDTH,
};
use crate::testing::write;

/// Where the sidebar's lines lie at the current font size, and the width of a character, in
/// logical pixels.
struct Rows {
    top: f32,
    height: f32,
    width: f32,
    character: f32,
    icon: f32,
}

impl Rows {
    fn of(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> Rows {
        cx.update_window(window.into(), |_, window, cx| Rows {
            // The row of the sidebar and the grid starts a gap above the toolbar's bottom, and
            // the lines start under the switch.
            top: look::toolbar_height(cx) - GAP
                + SIDEBAR_TOP_INSET
                + look::control_height(cx)
                + SIDEBAR_SWITCH_GAP,
            height: look::control_height(cx),
            width: look::scaled(SIDEBAR_WIDTH, cx),
            character: look::text_width("m", FontWeight::NORMAL, window, cx),
            icon: look::parts::icon_size(cx),
        })
        .unwrap()
    }

    fn line(&self, index: usize) -> Range<f32> {
        let top = self.top + index as f32 * self.height;
        top..top + self.height
    }

    /// Where the name of an entry of the file tree starts, after the room of an arrow and the
    /// icon.
    fn file_text_start(&self) -> f32 {
        SIDEBAR_INSET + ENTRY_PADDING + self.icon + ARROW_GAP + self.icon + PART_GAP
    }

    /// Where the name of a change starts, after its one-character status letter.
    fn change_text_start(&self) -> f32 {
        SIDEBAR_INSET + ENTRY_PADDING + self.character + PART_GAP
    }
}

fn theme(cx: &mut HeadlessAppContext) -> crate::colors::Theme {
    cx.update(|cx| look::theme(cx).clone())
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
            ellipsis_at(
                &image,
                End::End,
                rows.file_text_start()..rows.width,
                line,
                rows.character,
                background
            ),
            "in the look {look:?}"
        );
    }
}

#[test]
fn a_change_shows_its_file_name_first_and_its_folder_dim_after_it_with_its_start_cut() {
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
        let name_end = rows.change_text_start() + 8. * rows.character;
        assert!(
            area_has(
                &image,
                rows.change_text_start()..name_end,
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
        // The end of a path names the folder, so the folder starts with the ellipsis and
        // keeps its end, as in the file search.
        assert!(
            ellipsis_at(
                &image,
                End::Start,
                folder.clone(),
                line.clone(),
                rows.character,
                background
            ),
            "a folder cut at its start in the look {look:?}"
        );
        assert!(
            !ellipsis_at(&image, End::End, folder, line, rows.character, background),
            "a folder that keeps its end in the look {look:?}"
        );
    }
}

/// Sends the pointer to `at` with the left button held, as a drag does.
fn drag_to(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>, at: Point<Pixels>) {
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    };
    send(cx, window, PlatformInput::MouseMove(moved));
}

/// How many device pixels of the box color lie in the square at the top left corner of a box
/// near `left` and `top`, as wide as an entry's corner, which holds none of the entry's text. The layout rounds the box's edges to
/// device pixels, so the square starts where the box's straight edges start, past its corner.
fn box_pixels_in_corner(image: &RgbaImage, left: f32, top: f32, theme: &Theme) -> usize {
    let box_color = theme.box_background;
    let is_box = |x: u32, y: u32| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        distance(Rgb { r, g, b }, box_color) <= 6
    };
    let corner = (ROW_CORNER * SCALE) as u32;
    let (left, top) = ((left * SCALE) as u32 - 2, (top * SCALE) as u32 - 2);
    let top = (top..top + corner)
        .find(|&y| is_box(left + 2 * corner, y))
        .expect("the box's top edge");
    let left = (left..left + corner)
        .find(|&x| is_box(x, top + corner + 2))
        .expect("the box's left edge");
    (top..top + corner)
        .flat_map(|y| (left..left + corner).map(move |x| (x, y)))
        .filter(|&(x, y)| is_box(x, y))
        .count()
}

#[test]
fn a_dragged_entry_has_the_corner_of_the_entry_it_came_from() {
    let repo = testing::repo("shot-sidebar-drag-corner", &[("a.txt", "a\n")]);
    let (mut cx, window) = screenshot_window_with_sidebar(&repo);
    wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
        this.sidebar(cx).lines().len() == 1
    });
    for (index, look) in LOOKS.into_iter().enumerate() {
        set_look(&mut cx, window, look);
        let rows = Rows::of(&mut cx, window);
        let line = rows.line(0);
        let from = point(px(rows.width / 2.), px(f32::midpoint(line.start, line.end)));
        // A click gives the sidebar the keyboard, so the entry has the box's background, as
        // the dragged entry has.
        click(&mut cx, window, from);
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        send(&mut cx, window, PlatformInput::MouseDown(down));
        // GPUI holds the dragged entry where the pointer was on the entry at the first move,
        // so the second move puts the entry's top left corner `down` under its place in the
        // sidebar, over the sidebar's empty space.
        let start = point(from.x, from.y + px(5.));
        drag_to(&mut cx, window, start);
        let down = 4. * rows.height;
        let to = point(start.x, start.y + px(down));
        drag_to(&mut cx, window, to);
        repaint(&mut cx, window);
        let image = screenshot(&mut cx, window);
        dump(&image, &format!("sidebar-drag-corner-{index}"));
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        send(&mut cx, window, PlatformInput::MouseUp(up));

        let theme = theme(&mut cx);
        let entry = box_pixels_in_corner(&image, SIDEBAR_INSET, line.start, &theme);
        let dragged = box_pixels_in_corner(&image, SIDEBAR_INSET, line.start + down, &theme);
        // The edge of a curve can fall on either side of a device pixel, so the counts may
        // differ by a few pixels.
        assert!(
            entry.abs_diff(dragged) <= 6,
            "the entry's corner has {entry} pixels of the box and the dragged entry's \
             {dragged} in the look {look:?}"
        );
    }
}
