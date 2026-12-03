//! The preview as a sheet over the grid, with the terminals drawn behind a veil
//! (`docs/design.md`, Look): its size and place, and a click on the veil.

use gpui::{Bounds, ImgResourceLoader, Modifiers, Resource, Size, TestAppContext, point};

use super::sidebar::entries;
use super::*;

mod diff_and_image;
mod rows;

/// The bounds of the sheet, once the preview has drawn.
fn sheet(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds("preview-sheet")
        .expect("the sheet is drawn")
}

/// The bounds of the grid, where the terminals and the veil lie.
fn grid(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("grid").expect("the grid is drawn")
}

/// Whether the preview shows one kind of file.
type IsKind = fn(&Preview) -> bool;

#[gpui::test]
fn the_sheet_has_the_same_bounds_for_a_text_a_markdown_file_a_diff_a_small_image_and_a_message(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo(
        "sheet-kinds",
        &[("a.txt", "a\n"), ("b.md", "# B\n"), ("d.bin", "\0\0\0")],
    );
    let magenta = Rgb {
        r: 255,
        g: 0,
        b: 255,
    };
    testing::write_bytes(&repo, "c.png", &png(1, 1, magenta));
    testing::git(&repo, &["add", "c.png"]);
    testing::git(&repo, &["commit", "-q", "-m", "c"]);
    // The one change, which the changes list selects.
    testing::write(&repo, "a.txt", "a\nmore\n");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt", "b.md", "c.png", "d.bin"]
    });
    // Enter opens the selected entry, and Esc gives the keyboard back to the sidebar.
    let kinds: [(&str, IsKind); 5] = [
        ("cmd-shift-e enter", |shown| {
            matches!(shown, Preview::Text { .. })
        }),
        ("escape down enter", |shown| {
            matches!(shown, Preview::Markdown { .. })
        }),
        ("escape down enter", |shown| {
            matches!(shown, Preview::Image(_))
        }),
        ("escape down enter", |shown| {
            matches!(shown, Preview::Message(_))
        }),
        ("escape cmd-shift-g enter", |shown| {
            matches!(shown, Preview::Diff(_))
        }),
    ];
    let bounds: Vec<Bounds<Pixels>> = kinds
        .into_iter()
        .map(|(keys, is_kind)| {
            cx.simulate_keystrokes(&crate::test_keys(keys));
            wait_for(keys, &mut cx, |cx| {
                preview(&window, cx).is_some_and(|shown| is_kind(&shown))
            });
            sheet(&mut cx)
        })
        .collect();
    assert!(bounds.iter().all(|each| *each == bounds[0]), "{bounds:?}");
}

/// A window of `width` by 800 logical pixels with the sidebar hidden, showing the text of
/// `a.txt` in the preview.
fn window_with_preview(
    name: &str,
    width: f32,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, cx, _) = window_with_file(name, "a.txt", b"a\n", size(px(width), px(800.)), cx);
    (window, cx)
}

/// A window of `window_size` with the sidebar hidden, showing `file` with `bytes`, the one
/// file of its folder, in the preview. Returns the file's path too.
fn window_with_file(
    name: &str,
    file: &str,
    bytes: &[u8],
    window_size: Size<Pixels>,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(name, &[]);
    testing::write_bytes(&repo, file, bytes);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(window_size);
    open_from_file_search(&window, &mut cx);
    (window, cx, repo.join(file))
}

/// The bounds of the sheet, the grid and the sheet's body in a window of `window_size` that
/// shows the image `file` with `bytes`, once GPUI has decoded the image.
fn sheet_of_image(
    name: &str,
    file: &str,
    bytes: &[u8],
    window_size: Size<Pixels>,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>, Bounds<Pixels>) {
    let (_, mut cx, path) = window_with_file(name, file, bytes, window_size, cx);
    let image = Resource::Path(path.into());
    wait_for("the image decodes", &mut cx, |cx| {
        cx.update(|_, cx| matches!(cx.fetch_asset::<ImgResourceLoader>(&image), Some(Ok(_))))
    });
    let sheet = sheet(&mut cx);
    let body = cx.debug_bounds("preview-body").expect("the body is drawn");
    (sheet, grid(&mut cx), body)
}

/// The bounds of the sheet and the grid in a window of 1600 by 800 pixels that shows a PNG of
/// `width` by 40 pixels.
fn sheet_of_png(
    name: &str,
    width: u32,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let (sheet, grid, _) = sheet_of_image(
        name,
        "a.png",
        &gray_png(width, 40),
        size(px(1600.), px(800.)),
        cx,
    );
    (sheet, grid)
}

/// A PNG file of `width` by `height` gray pixels.
fn gray_png(width: u32, height: u32) -> Vec<u8> {
    let gray = Rgb {
        r: 128,
        g: 128,
        b: 128,
    };
    png(width, height, gray)
}

#[gpui::test]
fn an_image_no_wider_than_the_usual_body_gets_the_usual_sheet(cx: &mut TestAppContext) {
    let (sheet, grid) = sheet_of_png("sheet-image-narrow", 600, cx);
    assert_eq!(f32::from(sheet.size.width), 700.);
    assert_eq!(sheet.center().x, grid.center().x);
}

#[gpui::test]
fn a_wide_image_widens_the_sheet_to_its_width_and_the_bodys_padding(cx: &mut TestAppContext) {
    let (sheet, grid) = sheet_of_png("sheet-image-wide", 1000, cx);
    assert_eq!(f32::from(sheet.size.width), 1024.);
    assert_eq!(sheet.center().x, grid.center().x);
    assert_eq!(f32::from(sheet.top() - grid.top()), 28.);
    assert_eq!(f32::from(grid.bottom() - sheet.bottom()), 28.);
}

#[gpui::test]
fn an_image_wider_than_the_grid_widens_the_sheet_to_28_pixels_from_each_side(
    cx: &mut TestAppContext,
) {
    let (sheet, grid) = sheet_of_png("sheet-image-very-wide", 2400, cx);
    assert_eq!(f32::from(sheet.left() - grid.left()), 28.);
    assert_eq!(f32::from(grid.right() - sheet.right()), 28.);
}

#[gpui::test]
fn an_svg_widens_the_sheet_to_the_width_that_it_declares(cx: &mut TestAppContext) {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="40"></svg>"#;
    let (sheet, _, _) = sheet_of_image(
        "sheet-image-svg",
        "a.svg",
        svg,
        size(px(1600.), px(800.)),
        cx,
    );
    assert_eq!(f32::from(sheet.size.width), 1024.);
}

#[gpui::test]
fn a_tall_image_gets_a_sheet_as_wide_as_it_is_drawn_and_never_narrower_than_the_usual_sheet(
    cx: &mut TestAppContext,
) {
    let image = gray_png(1000, 2000);
    // At 800 pixels high the body is about 609 high, where the image is drawn about 305 wide.
    let (sheet, _, body) = sheet_of_image(
        "sheet-image-tall-low-window",
        "a.png",
        &image,
        size(px(1600.), px(800.)),
        cx,
    );
    assert!(f32::from(body.size.height) / 2. < 676.);
    assert_eq!(f32::from(sheet.size.width), 700.);

    // At 1800 pixels high the image is drawn wider than the usual body, and the body is as
    // wide as the image, with no space beside it.
    let (sheet, grid, body) = sheet_of_image(
        "sheet-image-tall-high-window",
        "a.png",
        &image,
        size(px(1600.), px(1800.)),
        cx,
    );
    let drawn = f32::from(body.size.height) / 2.;
    assert!(drawn > 676., "{drawn}");
    assert!(
        (f32::from(body.size.width) - drawn).abs() <= 0.5,
        "{body:?}"
    );
    assert!(
        (f32::from(sheet.size.width) - (drawn + 24.)).abs() <= 0.5,
        "{sheet:?}"
    );
    // The sheet's width is a fraction of a pixel, which GPUI rounds at its edges.
    assert!(f32::from(sheet.center().x - grid.center().x).abs() <= 0.5);
}

/// Opens `a.txt`, the one file of the window's folder, from the file search.
pub(super) fn open_from_file_search(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the file search finds the file", cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.file_search()
                    .is_some_and(|view| view.read(cx).search().matches().count() == 1)
            })
            .unwrap()
    });
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the file loads", cx, |cx| preview(window, cx).is_some());
}

/// Clicks the veil at `x` pixels from the grid's left edge, halfway down the grid.
fn click_veil(x: f32, cx: &mut VisualTestContext) {
    let grid = grid(cx);
    let at = point(grid.left() + px(x), grid.center().y);
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn in_a_wide_window_the_sheet_is_700_pixels_wide_in_the_middle_of_the_grid(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = window_with_preview("sheet-wide", 1600., cx);
    let (sheet, grid) = (sheet(&mut cx), grid(&mut cx));
    assert_eq!(f32::from(sheet.size.width), 700.);
    assert_eq!(sheet.center().x, grid.center().x);
    assert_eq!(f32::from(sheet.top() - grid.top()), 28.);
    assert_eq!(f32::from(grid.bottom() - sheet.bottom()), 28.);
}

#[gpui::test]
fn in_a_narrow_window_the_sheet_keeps_28_pixels_at_each_side(cx: &mut TestAppContext) {
    let (_, mut cx) = window_with_preview("sheet-narrow", 600., cx);
    let (sheet, grid) = (sheet(&mut cx), grid(&mut cx));
    assert_eq!(f32::from(sheet.left() - grid.left()), 28.);
    assert_eq!(f32::from(grid.right() - sheet.right()), 28.);
    assert_eq!(f32::from(sheet.top() - grid.top()), 28.);
    assert_eq!(f32::from(grid.bottom() - sheet.bottom()), 28.);
}

#[gpui::test]
fn the_sheet_grows_with_the_font_size(cx: &mut TestAppContext) {
    let (_, mut cx) = window_with_preview("sheet-font-size", 2000., cx);
    change_config("[font]\nsize = 18", &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 1050.);
}

#[gpui::test]
fn a_click_on_the_veil_closes_a_preview_from_the_sidebar_and_the_sidebar_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sheet-veil-sidebar", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
    wait_for("the file loads", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    click_veil(10., &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn a_click_on_the_veil_closes_a_preview_from_the_file_search_and_the_terminal_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_with_preview("sheet-veil-search", 1600., cx);
    click_veil(10., &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    let id = focused(&window, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_click_on_the_veil_closes_a_preview_from_a_link_and_the_terminal_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sheet-veil-link", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    let id = focused(&window, &mut cx);
    type_line("clear; echo a.tx''t", &mut cx);
    wait_for("the shell prints the path", &mut cx, |cx| {
        screen_text(&window, id, cx).starts_with("a.txt")
    });
    let path = super::mouse::text_point(1., 0.);
    let modifier = super::links::link_modifier();
    cx.simulate_mouse_move(path, None, modifier);
    cx.simulate_click(path, modifier);
    wait_for("the preview opens", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    click_veil(10., &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn a_click_on_the_veil_reaches_no_terminal(cx: &mut TestAppContext) {
    let repo = testing::repo("sheet-veil-terminal", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    // GPUI tells a view that it got the keyboard only while its window is active.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-alt-left"));
    let left = focused(&window, &mut cx);
    assert_eq!(rects(&window, &mut cx).len(), 2);
    open_from_file_search(&window, &mut cx);
    // The right terminal lies under this point of the veil.
    let right_edge = f32::from(grid(&mut cx).size.width) - 10.;
    click_veil(right_edge, &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert_eq!(focused(&window, &mut cx), left);
    assert!(has_keyboard(&window, left, &mut cx));
}

/// Screenshots of the veil, in a window of 1400 by 400 logical pixels with the sidebar. The
/// grid starts at x = 260, and the sheet at x = 478 in the middle of it.
mod screenshots {
    use super::*;
    use crate::actions::{OpenEntry, ShowFileTree};
    use crate::colors::{Theme, mix};

    /// The strip of the focused terminal left of the sheet, below the toolbar.
    const BESIDE_SHEET: (Range<f32>, Range<f32>) = (270.0..470.0, 44.0..396.0);

    /// Whether `pixel` is within a step of rounding of `color`.
    fn near(color: Rgb) -> impl Fn(Rgb) -> bool {
        move |pixel: Rgb| {
            [(pixel.r, color.r), (pixel.g, color.g), (pixel.b, color.b)]
                .iter()
                .all(|&(a, b)| a.abs_diff(b) <= 2)
        }
    }

    /// Prints a row of red blocks in the focused terminal, opens the preview of `a.txt`, and
    /// checks that the blocks show through the veil, faded towards the window's background.
    fn blocks_show_through_the_veil(name: &str, theme: &Theme, dark: bool) {
        let repo = testing::repo(name, &[("a.txt", "a\n")]);
        let (mut cx, window) = open_headless(&repo, size(px(1400.), px(400.)), |this, _| this);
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
        let red = theme.ansi[1];
        print(
            &mut cx,
            window,
            &format!("\x1b[2J\x1b[H\x1b[31m{}\x1b[0m", "█".repeat(40)),
        );
        let (xs, ys) = BESIDE_SHEET;
        let before = screenshot(&mut cx, window);
        assert!(area_has(&before, xs.clone(), ys.clone(), is(red)));

        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).preview().is_some())
        });
        let after = screenshot(&mut cx, window);
        dump(&after, name);
        // The veil is the window's background at 72 % opacity, so 28 % of the red shows.
        let veiled = mix(red, theme.window_background, 0.28);
        assert!(!area_has(&after, xs.clone(), ys.clone(), is(red)));
        assert!(area_has(&after, xs, ys, near(veiled)));
    }

    #[test]
    fn a_terminals_text_shows_through_the_veil_beside_the_sheet_in_light_mode() {
        blocks_show_through_the_veil("shot-veil-light", &Theme::light(), false);
    }

    #[test]
    fn a_terminals_text_shows_through_the_veil_beside_the_sheet_in_dark_mode() {
        blocks_show_through_the_veil("shot-veil-dark", &Theme::dark(), true);
    }
}
