//! The boxes over the window and the Preview's sheet over the window sit on the window's middle
//! with the Sidebar shown, at font size 12 and 16, and cover the Sidebar where they reach it
//! (`docs/design.md`, Look).

use gpui::{Bounds, Modifiers, TestAppContext, point};

use super::system::{SIZES, set_font_size};
use super::*;
use crate::look::SHEET_MARGIN;

const HEIGHT: f32 = 800.;

/// A window `width` by 800 pixels in `folder`, with the sidebar shown.
fn window_of(
    folder: &Path,
    width: f32,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx) = open(folder, cx);
    cx.simulate_resize(size(px(width), px(HEIGHT)));
    assert!(cx.debug_bounds("sidebar").is_some(), "the sidebar shows");
    (window, cx)
}

fn window_width(cx: &mut VisualTestContext) -> f32 {
    f32::from(cx.update(|window, _| window.viewport_size().width))
}

/// Checks that `bounds` has its middle on the window's middle and is `width` wide.
fn assert_on_windows_middle(
    what: &str,
    bounds: Bounds<Pixels>,
    width: f32,
    cx: &mut VisualTestContext,
) {
    let middle = window_width(cx) / 2.;
    let at = format!("{what}: {bounds:?} in a window {} wide", 2. * middle);
    assert!(
        (f32::from(bounds.center().x) - middle).abs() <= 0.5,
        "{at} has its middle on the window's middle"
    );
    assert!(
        (f32::from(bounds.size.width) - width).abs() <= 0.5,
        "{at} is {width} wide"
    );
}

/// The width of a box `usual` wide at the default font size, at `font_size`, and narrower where
/// it would come within the sheet's margin of the window's sides.
fn box_width(usual: f32, font_size: f32, cx: &mut VisualTestContext) -> f32 {
    (usual * font_size / 12.).min(window_width(cx) - 2. * SHEET_MARGIN)
}

/// The width of the Command palette's box at `font_size`: 580 at the default font size, and
/// narrower where it would come within 8 of the window's sides or of the macOS window buttons.
fn palette_width(font_size: f32, cx: &mut VisualTestContext) -> f32 {
    let middle = window_width(cx) / 2.;
    let left_end = crate::look::window_buttons_end(cfg!(target_os = "macos"));
    let room = (middle - left_end - 8.).min(middle - 8.);
    (580. * font_size / 12.).round().min(2. * room)
}

#[gpui::test]
fn the_palette_and_choose_theme_sit_on_the_windows_middle(cx: &mut TestAppContext) {
    let (_window, mut cx) = window_of(&testing::folder("over-window-palette"), 1100., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = palette_width(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        assert_on_windows_middle(
            &format!("the palette at {font_size}"),
            palette,
            width,
            &mut cx,
        );
        type_line("choose theme", &mut cx);
        let themes = bounds("palette-box", &mut cx);
        assert_on_windows_middle(
            &format!("Choose theme at {font_size}"),
            themes,
            width,
            &mut cx,
        );
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_welcome_and_the_confirmation_sit_on_the_windows_middle(cx: &mut TestAppContext) {
    let (_window, mut cx) = window_of(&testing::folder("over-window-lists"), 1100., cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = box_width(420., font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        let welcome = bounds("welcome-box", &mut cx);
        assert_on_windows_middle(
            &format!("the welcome at {font_size}"),
            welcome,
            width,
            &mut cx,
        );
        press("escape cmd-shift-p", &mut cx);
        type_line("about", &mut cx);
        let about = bounds("confirmation-box", &mut cx);
        assert_on_windows_middle(&format!("About Ruta at {font_size}"), about, width, &mut cx);
        press("escape", &mut cx);
    }
}

/// In a window 500 wide the Welcome and the confirmation are narrower than their width, and the
/// sidebar no longer limits them, so they keep the sheet's margin from the window's sides.
#[gpui::test]
fn in_a_narrow_window_the_welcome_and_the_confirmation_keep_24_from_the_windows_sides(
    cx: &mut TestAppContext,
) {
    let (_window, mut cx) = window_of(&testing::folder("over-window-narrow"), 500., cx);
    cx.update(|_, cx| crate::confirmation_view::install(cx));
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = box_width(420., font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowWelcome);
        let welcome = bounds("welcome-box", &mut cx);
        assert_on_windows_middle(
            &format!("the welcome at {font_size}"),
            welcome,
            width,
            &mut cx,
        );
        press("escape cmd-shift-p", &mut cx);
        type_line("about", &mut cx);
        let about = bounds("confirmation-box", &mut cx);
        assert_on_windows_middle(&format!("About Ruta at {font_size}"), about, width, &mut cx);
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn the_problems_box_sits_on_the_windows_middle_as_wide_as_the_terminals(cx: &mut TestAppContext) {
    let (window, mut cx) = window_of(&testing::folder("over-window-problems"), 1100., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        // A problem keeps the last good settings, so the font size stays.
        change_config("[grid]\ncolumns = 2\n", &mut cx);
        let terminal = focused_box(&window, &mut cx);
        let problems = bounds("problems", &mut cx);
        let at = format!("the problems box at {font_size}");
        assert_on_windows_middle(&at, problems, f32::from(terminal.size.width), &mut cx);
        assert_eq!(
            problems.bottom(),
            terminal.bottom(),
            "{at} ends where the terminal ends"
        );
    }
}

#[gpui::test]
fn the_keys_bar_sits_on_the_windows_middle(cx: &mut TestAppContext) {
    let (_window, mut cx) = window_of(&testing::folder("over-window-keys"), 1100., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        cx.dispatch_action(crate::actions::ShowKeys);
        let bar = bounds("keys-bar", &mut cx);
        let width = f32::from(bar.size.width);
        assert!(
            width <= window_width(&mut cx) - 2. * SHEET_MARGIN,
            "{bar:?}"
        );
        assert_on_windows_middle(&format!("the keys bar at {font_size}"), bar, width, &mut cx);
        press("escape", &mut cx);
    }
}

/// The sheet is 704 wide at the default font size, and 939 at 16, which the grid beside the
/// sidebar in a window 1100 wide had no room for.
#[gpui::test]
fn the_sheet_of_a_file_sits_on_the_windows_middle_and_its_veil_covers_the_sidebar(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("over-window-sheet", &[]);
    testing::write(&repo, "a.txt", "a\n");
    let (window, mut cx) = window_of(&repo, 1100., cx);
    open_from_file_search(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = box_width(704., font_size, &mut cx);
        let sheet = bounds("preview-sheet", &mut cx);
        assert_on_windows_middle(&format!("the sheet at {font_size}"), sheet, width, &mut cx);
        let (sidebar, veil) = (bounds("sidebar", &mut cx), bounds("sidebar-veil", &mut cx));
        assert!(
            veil.left() <= sidebar.left() && veil.right() >= sidebar.right(),
            "the veil {veil:?} covers the sidebar {sidebar:?} at {font_size}"
        );
        assert_eq!(
            (veil.top(), veil.bottom()),
            (sidebar.top(), sidebar.bottom())
        );
    }
}

#[gpui::test]
fn the_sheet_of_a_diff_sits_on_the_windows_middle(cx: &mut TestAppContext) {
    let repo = testing::repo("over-window-diff", &[("a.txt", "a\n")]);
    testing::write(&repo, "a.txt", "a\nmore a\n");
    let (window, mut cx) = window_of(&repo, 1100., cx);
    press("cmd-shift-g", &mut cx);
    wait_for("the changes list shows the change", &mut cx, |cx| {
        entries(&window, cx) == ["Unstaged a.txt"]
    });
    press("enter", &mut cx);
    wait_for("the diff shows", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = box_width(704., font_size, &mut cx);
        let sheet = bounds("preview-sheet", &mut cx);
        assert_on_windows_middle(&format!("the diff at {font_size}"), sheet, width, &mut cx);
    }
}

#[gpui::test]
fn a_click_on_the_sidebar_closes_the_palette(cx: &mut TestAppContext) {
    let (window, mut cx) = window_of(&testing::folder("over-window-sidebar-click"), 1100., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        assert!(palette_is_open(&window, &mut cx));
        let sidebar = bounds("sidebar", &mut cx);
        cx.simulate_click(
            point(sidebar.left() + px(20.), sidebar.bottom() - px(20.)),
            Modifiers::default(),
        );
        cx.run_until_parked();
        assert!(!palette_is_open(&window, &mut cx), "at {font_size}");
    }
}

/// In a window 800 wide the palette reaches over the sidebar, and a click on the part of the
/// palette that lies over the sidebar stays in the palette.
#[gpui::test]
fn in_a_narrow_window_the_palette_covers_the_sidebar_and_keeps_its_width(cx: &mut TestAppContext) {
    let (window, mut cx) = window_of(&testing::folder("over-window-palette-narrow"), 800., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let width = palette_width(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        let palette = bounds("palette-box", &mut cx);
        assert_on_windows_middle(
            &format!("the palette at {font_size}"),
            palette,
            width,
            &mut cx,
        );
        let sidebar = bounds("sidebar", &mut cx);
        assert!(
            palette.left() < sidebar.right(),
            "{palette:?} reaches {sidebar:?}"
        );
        let over_sidebar = point(
            palette.left() + (sidebar.right() - palette.left()) / 2.,
            palette.bottom() - px(20.),
        );
        cx.simulate_click(over_sidebar, Modifiers::default());
        cx.run_until_parked();
        assert!(palette_is_open(&window, &mut cx), "at {font_size}");
        press("escape", &mut cx);
    }
}
