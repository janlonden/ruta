//! The preview as a sheet over the grid, with the terminals drawn behind a veil
//! (`docs/design.md`, Look): its size and place, and a click on the veil.

use gpui::{Bounds, ImgResourceLoader, Modifiers, Resource, Size, TestAppContext, point};

use super::system::{SIZES, assert_near, set_font_size};
use super::*;

mod diff_and_image;
mod rows;
mod side_by_side;

/// The bounds of the sheet, once the preview has drawn.
fn sheet(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    bounds("preview-sheet", cx)
}

/// The bounds of the grid, where the terminals and the veil lie.
fn grid(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    bounds("grid", cx)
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

/// The bounds of the sheet, the window's one terminal and the sheet's body in a window of
/// `window_size` that shows the image `file` with `bytes`, once GPUI has decoded the image.
fn sheet_of_image(
    name: &str,
    file: &str,
    bytes: &[u8],
    window_size: Size<Pixels>,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>, Bounds<Pixels>) {
    let (window, mut cx, path) = window_with_file(name, file, bytes, window_size, cx);
    let image = Resource::Path(path.into());
    wait_for("the image decodes", &mut cx, |cx| {
        cx.update(|_, cx| matches!(cx.fetch_asset::<ImgResourceLoader>(&image), Some(Ok(_))))
    });
    let sheet = sheet(&mut cx);
    let body = bounds("preview-body", &mut cx);
    (sheet, focused_box(&window, &mut cx), body)
}

/// The bounds of the sheet and the window's one terminal in a window of 1600 by 800 pixels that
/// shows a PNG of `width` by 40 pixels.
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
    assert_eq!(f32::from(sheet.size.width), 704.);
    assert_eq!(sheet.center().x, grid.center().x);
}

#[gpui::test]
fn a_wide_image_widens_the_sheet_to_its_width_and_the_bodys_padding(cx: &mut TestAppContext) {
    let (sheet, grid) = sheet_of_png("sheet-image-wide", 1000, cx);
    assert_eq!(f32::from(sheet.size.width), 1024.);
    assert_eq!(sheet.center().x, grid.center().x);
    // The terminal's top is the toolbar's bottom and its bottom lies 8 above the window's, so
    // the sheet keeps 24 from both.
    assert_eq!(f32::from(sheet.top() - grid.top()), 24.);
    assert_eq!(f32::from(grid.bottom() - sheet.bottom()), 16.);
}

#[gpui::test]
fn an_image_wider_than_the_grid_widens_the_sheet_to_24_pixels_from_each_side(
    cx: &mut TestAppContext,
) {
    let (sheet, grid) = sheet_of_png("sheet-image-very-wide", 2400, cx);
    assert_eq!(f32::from(sheet.left() - grid.left()), 24.);
    assert_eq!(f32::from(grid.right() - sheet.right()), 24.);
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
    assert!(f32::from(body.size.height) / 2. < 680.);
    assert_eq!(f32::from(sheet.size.width), 704.);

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
    assert!(drawn > 680., "{drawn}");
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

/// Checks that `sheet` starts 24 pixels under the toolbar and ends 24 above the bottom edge of
/// a window 800 pixels high.
fn assert_24_under_the_toolbar_and_above_the_bottom(
    sheet: Bounds<Pixels>,
    cx: &mut VisualTestContext,
) {
    assert_eq!(f32::from(sheet.top() - bounds("toolbar", cx).bottom()), 24.);
    assert_eq!(800. - f32::from(sheet.bottom()), 24.);
}

/// Clicks the veil at `x` pixels from the grid's left edge, halfway down the grid.
fn click_veil(x: f32, cx: &mut VisualTestContext) {
    let grid = grid(cx);
    let at = point(grid.left() + px(x), grid.center().y);
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn in_a_wide_window_the_sheet_is_704_pixels_wide_in_the_middle_of_the_grid(
    cx: &mut TestAppContext,
) {
    let (_, mut cx) = window_with_preview("sheet-wide", 1600., cx);
    let (sheet, grid) = (sheet(&mut cx), grid(&mut cx));
    assert_eq!(f32::from(sheet.size.width), 704.);
    assert_eq!(sheet.center().x, grid.center().x);
    assert_24_under_the_toolbar_and_above_the_bottom(sheet, &mut cx);
}

#[gpui::test]
fn in_a_narrow_window_the_sheet_keeps_24_pixels_at_each_side(cx: &mut TestAppContext) {
    let (window, mut cx) = window_with_preview("sheet-narrow", 600., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let (sheet, terminal) = (sheet(&mut cx), focused_box(&window, &mut cx));
        let at = |what: &str| format!("{what} at size {font_size}");
        assert_near(
            sheet.left() - terminal.left(),
            24.,
            &at("the space at the left"),
        );
        assert_near(
            terminal.right() - sheet.right(),
            24.,
            &at("the space at the right"),
        );
        assert_24_under_the_toolbar_and_above_the_bottom(sheet, &mut cx);
    }
}

/// Screen check 8 found the sheet 701 wide, from 371 to 1072, over the terminals from 351 to
/// 1092 in a window 1100 wide with the sidebar at font size 16.
#[gpui::test]
fn beside_the_sidebar_at_font_size_16_the_sheet_keeps_24_pixels_from_the_terminals(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sheet-beside-sidebar", &[]);
    testing::write(&repo, "a.txt", "a\n");
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1100.), px(800.)));
    set_font_size(16., &mut cx);
    open_from_file_search(&window, &mut cx);
    let (sheet, terminal) = (sheet(&mut cx), focused_box(&window, &mut cx));
    assert!(terminal.size.width < px(939. + 48.), "{terminal:?}");
    assert_near(sheet.left() - terminal.left(), 24., "the space at the left");
    assert_near(
        terminal.right() - sheet.right(),
        24.,
        "the space at the right",
    );
}

#[gpui::test]
fn the_sheet_grows_with_the_font_size(cx: &mut TestAppContext) {
    let (_, mut cx) = window_with_preview("sheet-font-size", 2000., cx);
    change_config("[font]\nsize = 18", &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 1056.);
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

/// The keyboard comes back to the sidebar from a preview with an entry selected, as it does
/// when it moves there by Cmd+Shift+E, also after the sidebar followed the terminal to another
/// folder and lost its selection.
#[gpui::test]
fn a_preview_that_closes_to_a_sidebar_with_nothing_selected_selects_its_first_entry(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sheet-veil-first", &[("a.txt", "a\n")]);
    let other = testing::repo(
        "sheet-veil-first-other",
        &[("b.txt", "b\n"), ("c.txt", "c\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
    wait_for("the file loads", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    let id = focused(&window, &mut cx);
    let cd = format!("cd '{}'\r", other.display()).leak();
    write_to_shell(&window, id, cd.as_bytes(), &mut cx);
    wait_for("the sidebar follows the terminal", &mut cx, |cx| {
        entries(&window, cx) == ["b.txt", "c.txt"]
    });
    assert_eq!(selected(&window, &mut cx), None);
    click_veil(10., &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(sidebar_has_keyboard(&window, &mut cx));
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("b.txt"));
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
    testing::type_line_at_once("clear; echo a.tx''t", &mut cx);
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

#[gpui::test]
fn the_settings_opened_over_the_preview_take_their_clicks(cx: &mut TestAppContext) {
    use crate::settings_scope::{Row, Setting};
    let (window, mut cx) = window_with_preview("sheet-settings-over", 1600., cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-,"));
    let selector = format!("setting-label-{}", Setting::CheckForUpdates.key()).leak();
    click(selector, 1, &mut cx);
    assert_eq!(
        selected_setting(&window, &mut cx),
        Some(Row::Setting(Setting::CheckForUpdates))
    );
    assert!(preview(&window, &mut cx).is_some());
}

#[gpui::test]
fn a_click_beside_the_grid_closes_the_settings_over_the_preview_and_not_the_preview(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sheet-settings-beside-grid", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    press("cmd-t", &mut cx);
    cx.dispatch_action(crate::actions::MinimizeTerminal);
    open_from_file_search(&window, &mut cx);
    let settings_open = |cx: &mut VisualTestContext| settings_are_open(&window, cx);
    // Beside the Shelf's entry, and on the preview's footer under the grid.
    let entry = bounds("minimized-0", &mut cx);
    let beside_shelf = point(entry.right() + px(4.), entry.center().y);
    let footer = point(sheet(&mut cx).center().x, sheet(&mut cx).bottom() - px(4.));
    assert!(footer.y > grid(&mut cx).bottom());
    for at in [beside_shelf, footer] {
        press("cmd-,", &mut cx);
        assert!(settings_open(&mut cx));
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        assert!(!settings_open(&mut cx), "{at:?}");
        assert!(preview(&window, &mut cx).is_some(), "{at:?}");
    }
}

/// Screenshots of the veil, in a window of 1400 by 400 logical pixels with the sidebar. The
/// grid starts at x = 260, and the sheet at x = 478 in the middle of it.
mod screenshots {
    use super::*;
    use crate::actions::{OpenEntry, ShowFileTree};
    use crate::colors::{Theme, mix};

    /// The strip of the focused terminal left of the sheet, below the toolbar.
    const BESIDE_SHEET: (Range<f32>, Range<f32>) = (270.0..470.0, 44.0..396.0);

    /// Prints a row of red blocks in the focused terminal, opens the preview of `a.txt`, and
    /// checks that the blocks show through the veil, faded towards the window's background.
    fn blocks_show_through_the_veil(name: &str, theme: &Theme, dark: bool) {
        let repo = testing::repo(name, &[("a.txt", "a\n")]);
        let (mut cx, window) = open_headless(&repo, size(px(1400.), px(400.)), |this, _| this);
        follow_appearance(&mut cx, window, appearance(dark));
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
                .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
        });
        let after = screenshot(&mut cx, window);
        dump(&after, name);
        // The veil is the window's background at 72 % opacity, so 28 % of the red shows.
        let veiled = mix(red, theme.window_background, 0.28);
        assert!(!area_has(&after, xs.clone(), ys.clone(), is(red)));
        assert!(area_has(
            &after,
            xs,
            ys,
            near(crate::look::hsla(veiled).into())
        ));
    }

    #[test]
    fn a_terminals_text_shows_through_the_veil_beside_the_sheet_in_light_mode() {
        blocks_show_through_the_veil("shot-veil-light", &Theme::light(), false);
    }

    #[test]
    fn a_terminals_text_shows_through_the_veil_beside_the_sheet_in_dark_mode() {
        blocks_show_through_the_veil("shot-veil-dark", &Theme::dark(), true);
    }

    #[test]
    fn the_problems_box_is_painted_over_the_veil() {
        let repo = testing::repo("shot-veil-problems", &[("a.txt", "a\n")]);
        let (mut cx, window) = open_headless(&repo, size(px(1400.), px(400.)), |this, _| this);
        cx.update_window(window.into(), |_, _, cx| {
            let config = "[colors.light]\nbox-background = \"#ff00ff\"\n";
            settings::apply(Config::parse(config, Platform::current()), cx);
        })
        .unwrap();
        cx.update_window(window.into(), |_, _, cx| {
            // The file is refused, so the color of the last good settings stays.
            settings::apply(
                Config::parse("[grid]\ncolumns = 2\n", Platform::current()),
                cx,
            );
        })
        .unwrap();
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, |this, cx| {
            this.preview()
                .is_some_and(|view| view.read(cx).content(cx).preview().is_some())
        });
        let image = screenshot(&mut cx, window);
        dump(&image, "shot-veil-problems");
        let magenta = Rgb {
            r: 255,
            g: 0,
            b: 255,
        };
        // The box ends 8 pixels above the window's bottom, and its text ends 12 pixels above
        // that. The strip between them, clear of the corners and left of the sheet, which
        // starts at 478, has only the box color.
        assert!(area_is(&image, 280.0..470.0, 381.0..391.0, magenta));
    }
}
