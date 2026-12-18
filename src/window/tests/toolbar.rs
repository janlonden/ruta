//! The Toolbar's parts at font size 12 and 16, with the sidebar shown and hidden: the Palette
//! field's middle is the window's middle, the field is as wide as what it shows, the Update
//! button ends where the grid ends, and the
//! sidebar button, the field and the Update button share one top and one height with 8 above
//! and below. No part overlaps another or passes the window's edges at any width, and the
//! field's key stays while something draws over the window.

use gpui::{Bounds, Modifiers, TestAppContext, TestDispatcher};

use super::system::{SIZES, set_font_size};
use super::*;
use crate::actions::ToggleSidebar;

/// A branch longer than any field has room for.
const LONG_BRANCH: &str =
    "feature/ABC-1234-make-the-toolbar-handle-very-long-branch-names-gracefully";

/// The debug selectors of the Toolbar's parts, from left to right.
const PARTS: [&str; 4] = [
    "sidebar-button",
    "palette-field",
    "notifications-button",
    "update-button",
];

/// A test app whose windows lay text out with the platform's fonts, as the app does.
pub(super) fn app_with_real_text() -> TestAppContext {
    TestAppContext::build_with_text_system(TestDispatcher::new(0), None, crate::test_text_system())
}

/// A window in a repo on `LONG_BRANCH`.
fn crowded_window(
    sidebar: bool,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let repo = testing::repo("toolbar-crowded", &[("a.txt", "a\n")]);
    testing::git(&repo, &["switch", "-q", "-c", LONG_BRANCH]);
    let (window, mut cx) = if sidebar {
        open(&repo, cx)
    } else {
        open_without_sidebar(&repo, cx)
    };
    wait_for("the field shows the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.branch_label(cx).map(AsRef::as_ref) == Some(LONG_BRANCH)
            })
            .unwrap()
    });
    (window, cx)
}

/// The Toolbar's parts that show at `width`, with their bounds, from left to right.
fn parts_at(width: f32, cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    cx.simulate_resize(size(px(width), px(600.)));
    cx.run_until_parked();
    let mut parts: Vec<_> = PARTS
        .into_iter()
        .filter_map(|part| cx.debug_bounds(part).map(|bounds| (part, bounds)))
        .collect();
    parts.sort_by(|(_, a), (_, b)| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    parts
}

/// Sets an Update, as a check would, so the Toolbar has the Update button.
fn find_update(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        crate::updates::set_update(Some(crate::update::Update::example()), cx);
    });
}

/// Offers the hook with a missing settings file and starts Claude Code as a terminal would, so
/// the Toolbar has the Notifications button.
fn offer_claude_notifications(cx: &mut VisualTestContext) {
    let path = testing::folder("toolbar-claude-notifications").join("settings.json");
    cx.update(|_, cx| {
        crate::claude_notifications::start_at(path, cx);
        crate::claude_notifications::claude_code_started(cx);
    });
    cx.run_until_parked();
}

/// Checks that no part of the Toolbar passes the window's edges at each width, and that the
/// field is at least 8 from its neighbours and the buttons 8 apart, with the Update button when
/// `update` and the Notifications button when `claude_notifications`, at `font_size`.
fn assert_parts_fit(sidebar: bool, update: bool, claude_notifications: bool, font_size: f32) {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(sidebar, &mut app);
    set_font_size(font_size, &mut cx);
    if update {
        find_update(&mut cx);
    }
    if claude_notifications {
        offer_claude_notifications(&mut cx);
    }
    for width in [400., 600., 800., 1100., 1800.] {
        let parts = parts_at(width, &mut cx);
        for (part, bounds) in &parts {
            assert!(
                f32::from(bounds.left()) >= 0. && f32::from(bounds.right()) <= width,
                "{part} passes the edge at {width} at size {font_size}: {bounds:?}"
            );
        }
        for pair in parts.windows(2) {
            let [(left_part, left), (right_part, right)] = pair else {
                unreachable!("windows(2) gives pairs");
            };
            // The layout rounds each edge to a device pixel, half a pixel on the test's screen.
            assert!(
                f32::from(right.left() - left.right()) >= 8. - 1.,
                "{left_part} is within 8 of {right_part} at {width} at size {font_size}: \
                 {left:?} and {right:?}"
            );
        }
    }
}

#[test]
fn the_toolbars_parts_fit_beside_the_sidebar_at_every_width() {
    assert_parts_fit(true, false, false, 12.);
}

#[test]
fn the_toolbars_parts_fit_without_the_sidebar_at_every_width() {
    assert_parts_fit(false, false, false, 12.);
}

#[test]
fn the_toolbars_parts_and_both_buttons_fit_at_every_width() {
    assert_parts_fit(true, true, true, 12.);
    assert_parts_fit(false, true, true, 12.);
}

#[test]
fn the_toolbars_parts_and_both_buttons_fit_at_every_width_at_font_size_48() {
    assert_parts_fit(false, true, true, 48.);
}

/// Screen check 3 found the folder cut to a part of its ellipsis just before the field hides:
/// at font size 12 the third dot cut in a window 420 wide and a sliver at 410, and at 16 two
/// dots at 500. The folder shows at least 12 characters, or the field hides, also while the keys
/// bar's key beside the sidebar button takes room. On the window's middle the field at font
/// size 12 keeps the room for 12 characters down to the least window width on Linux and
/// Windows, so only at 16 does every platform reach the width where it hides.
#[test]
fn the_field_shows_at_least_12_characters_of_the_folder_or_hides_at_every_width() {
    for font_size in SIZES {
        let mut app = app_with_real_text();
        let (window, mut cx) = crowded_window(true, &mut app);
        set_font_size(font_size, &mut cx);
        find_update(&mut cx);
        offer_claude_notifications(&mut cx);
        let floor = cx.update(|_, cx| look::scaled(look::FOLDER_FLOOR, cx));
        let mut hid = false;
        for keys_bar in [false, true] {
            if keys_bar {
                window.update(&mut cx, RutaWindow::show_keys_bar).unwrap();
            }
            for width in (400..=1100).rev().step_by(2) {
                let width = f32::from(width as u16);
                cx.simulate_resize(size(px(width), px(600.)));
                cx.run_until_parked();
                let Some(folder) = cx.debug_bounds("palette-field-folder") else {
                    hid = true;
                    continue;
                };
                // The layout rounds each edge to a device pixel, half a pixel on the test's
                // screen.
                assert!(
                    f32::from(folder.size.width) >= floor - 1.,
                    "the folder is {} wide in a window {width} wide at size {font_size} with \
                     the keys bar {keys_bar}",
                    f32::from(folder.size.width)
                );
            }
        }
        assert!(
            hid || font_size < 16.,
            "the field hides in a narrow window at size {font_size}"
        );
    }
}

/// While the keys bar shows, the sidebar button's key lies beside the button, and the field and
/// the buttons at the right end keep 8 from it at every width.
#[test]
fn the_toolbars_parts_keep_8_from_the_sidebar_buttons_key_while_the_keys_bar_shows() {
    for sidebar in [true, false] {
        let mut app = app_with_real_text();
        let (window, mut cx) = crowded_window(sidebar, &mut app);
        find_update(&mut cx);
        offer_claude_notifications(&mut cx);
        window.update(&mut cx, RutaWindow::show_keys_bar).unwrap();
        for width in [400., 600., 800., 1100.] {
            let parts = parts_at(width, &mut cx);
            let key = bounds("sidebar-button-key", &mut cx);
            for (part, bounds) in parts.iter().filter(|(part, _)| *part != "sidebar-button") {
                // The layout rounds each edge to a device pixel, half a pixel on the test's
                // screen.
                assert!(
                    f32::from(bounds.left() - key.right()) >= 8. - 1.,
                    "{part} is within 8 of the key at {width} with the sidebar {sidebar}: \
                     {bounds:?} and {key:?}"
                );
            }
        }
    }
}

/// Above font size 24 the sidebar button is narrower than a control is high, and the field
/// that it limits starts 8 after the button's box.
#[gpui::test]
fn at_font_size_36_the_field_starts_8_after_the_sidebar_buttons_box(cx: &mut TestAppContext) {
    let (_window, mut cx) = open_without_sidebar(&testing::folder("toolbar-button-end"), cx);
    cx.simulate_resize(size(px(1000.), px(700.)));
    set_font_size(36., &mut cx);
    let button = bounds("sidebar-button", &mut cx);
    assert!(
        f32::from(button.size.width) < super::system::control(36.),
        "{button:?}"
    );
    assert_close(
        bounds("palette-field", &mut cx).left(),
        button.right() + px(8.),
        "the field's left edge",
    );
}

/// Checks `actual` against `wanted` within the half pixel that the layout rounds an edge to.
fn assert_close(actual: Pixels, wanted: Pixels, what: &str) {
    assert!(
        (f32::from(actual) - f32::from(wanted)).abs() <= 0.5,
        "{what} is {actual:?}, not {wanted:?}"
    );
}

/// At font size 12 and 16, with the sidebar shown and hidden: the field's middle is the
/// window's middle, the Update button ends where the rightmost terminal's box ends, and the sidebar
/// button, the field and the Update button share one top and one height, 8 under the window's
/// top and 8 above the Toolbar's bottom. On Windows the window buttons lie between the Update
/// button and the window's right edge.
#[gpui::test]
fn the_field_lies_on_the_windows_middle_and_the_controls_share_one_top_and_height(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("toolbar-places"), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    find_update(&mut cx);
    let terminal = focused(&window, &mut cx);
    for sidebar in [true, false] {
        for font_size in SIZES {
            set_font_size(font_size, &mut cx);
            let shown = window
                .read_with(&cx, |this, cx| this.sidebar_state(cx).shown)
                .unwrap();
            if shown != sidebar {
                cx.dispatch_action(ToggleSidebar);
                cx.run_until_parked();
            }
            let what = |part: &str| format!("{part} at {font_size} with the sidebar {sidebar}");
            let field = bounds("palette-field", &mut cx);
            assert_close(field.center().x, px(550.), &what("the field's middle"));

            let terminal_box = bounds(format!("terminal-{}: focused", terminal.0).leak(), &mut cx);
            let update = bounds("update-button", &mut cx);
            assert_close(
                update.right(),
                terminal_box.right() - px(window_buttons::width()),
                &what("the Update button's end"),
            );

            let toolbar = cx.update(|_, cx| look::toolbar_height(cx));
            let control = super::system::control(font_size);
            for (part, bounds) in [
                ("the sidebar button", bounds("sidebar-button", &mut cx)),
                ("the field", field),
                ("the Update button", update),
            ] {
                assert_close(bounds.top(), px(8.), &what(&format!("{part}'s top")));
                assert_close(
                    bounds.size.height,
                    px(control),
                    &what(&format!("{part}'s height")),
                );
                assert_close(
                    bounds.bottom(),
                    px(toolbar - 8.),
                    &what(&format!("{part}'s bottom")),
                );
            }
        }
    }
}

/// With the Preview beside the grid, at font size 12 and 16 and with the sidebar shown and
/// hidden, the field's middle is the window's middle, and the Update button ends where the panel
/// ends.
#[gpui::test]
fn beside_the_preview_the_field_lies_on_the_windows_middle_and_the_update_button_ends_with_the_panel(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _) = window_with_file(
        "toolbar-beside",
        "a.txt",
        b"a\n",
        size(px(1600.), px(800.)),
        cx,
    );
    click("preview-Move", 1, &mut cx);
    find_update(&mut cx);
    for sidebar in [false, true] {
        let shown = window
            .read_with(&cx, |this, cx| this.sidebar_state(cx).shown)
            .unwrap();
        if shown != sidebar {
            cx.dispatch_action(ToggleSidebar);
            cx.run_until_parked();
        }
        for font_size in SIZES {
            set_font_size(font_size, &mut cx);
            let what = |part: &str| format!("{part} at {font_size} with the sidebar {sidebar}");
            assert!(
                cx.debug_bounds("preview-panel").is_some(),
                "{}",
                what("the panel shows")
            );
            assert_close(
                bounds("palette-field", &mut cx).center().x,
                px(800.),
                &what("the field's middle"),
            );
            assert_close(
                bounds("update-button", &mut cx).right(),
                bounds("preview-panel", &mut cx).right() - px(window_buttons::width()),
                &what("the Update button's end"),
            );
        }
    }
}

/// A window `width` wide at `font_size` in a repo named `folder` on `branch`, with the sidebar
/// shown or hidden, once the field shows the branch.
fn window_on_branch(
    folder: &str,
    branch: &str,
    sidebar: bool,
    width: f32,
    font_size: f32,
    app: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let repo = testing::repo(folder, &[("a.txt", "a\n")]);
    testing::git(&repo, &["switch", "-q", "-c", branch]);
    let (window, mut cx) = if sidebar {
        open(&repo, app)
    } else {
        open_without_sidebar(&repo, app)
    };
    cx.simulate_resize(size(px(width), px(700.)));
    set_font_size(font_size, &mut cx);
    wait_for("the field shows the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.branch_label(cx).map(AsRef::as_ref) == Some(branch)
            })
            .unwrap()
    });
    (window, cx)
}

/// Checks that the field shows the folder and `branch` whole, each as wide as its text.
fn assert_text_whole(
    window: &WindowHandle<RutaWindow>,
    branch: &str,
    at: &str,
    cx: &mut VisualTestContext,
) {
    let label = window
        .read_with(cx, RutaWindow::focused_folder_label)
        .unwrap()
        .expect("the field shows a folder");
    for (part, text) in [
        ("palette-field-folder", label.as_str()),
        ("palette-field-branch", branch),
    ] {
        let whole =
            cx.update(|window, cx| look::text_box_width(text, look::TEXT_WEIGHT, window, cx));
        assert_close(
            bounds(part, cx).size.width,
            px(whole),
            &format!("{part} {at}"),
        );
    }
}

/// At font size 12 and 16, with the sidebar shown and hidden, a short folder and branch give a
/// narrower field than a long folder and branch, both lie on the window's middle, and the short
/// field shows its folder and branch whole. The folder is in the run's temporary folder, whose
/// path may leave the long field too little room to show it whole.
#[test]
fn a_short_folder_and_branch_give_a_narrower_field_than_long_ones() {
    let field = |folder: &str, branch: &str, sidebar: bool, font_size: f32, whole: bool| {
        let mut app = app_with_real_text();
        let (window, mut cx) =
            window_on_branch(folder, branch, sidebar, 1800., font_size, &mut app);
        let at = format!("of {folder} at {font_size} with the sidebar {sidebar}");
        let field = bounds("palette-field", &mut cx);
        assert_close(
            field.center().x,
            px(900.),
            &format!("the field's middle {at}"),
        );
        if whole {
            assert_text_whole(&window, branch, &at, &mut cx);
        }
        field.size.width
    };
    for sidebar in [true, false] {
        for font_size in SIZES {
            let short = field("f", "b", sidebar, font_size, true);
            let long = field(
                "toolbar-a-folder-with-a-longer-name",
                "feature/a-longer-branch",
                sidebar,
                font_size,
                false,
            );
            assert!(
                short < long,
                "the short field is {short:?} and the long one {long:?} at {font_size} with the \
                 sidebar {sidebar}"
            );
        }
    }
}

/// The bug review of ticket 15 found that in a window of odd width the field started between
/// two pixels, and the layout's rounding could cut a folder that fit with an ellipsis. In a
/// window 1801 wide at font size 13 and 15, with the sidebar shown and hidden, the field's
/// width and left edge are whole pixels, its middle lies within half a pixel of the window's,
/// and it shows its folder and branch whole.
#[test]
fn in_a_window_of_odd_width_the_field_lies_on_whole_pixels_and_shows_its_text_whole() {
    for sidebar in [true, false] {
        for font_size in [13., 15.] {
            let mut app = app_with_real_text();
            let (window, mut cx) = window_on_branch("f", "b", sidebar, 1801., font_size, &mut app);
            let at = format!("at {font_size} with the sidebar {sidebar}");
            let field = bounds("palette-field", &mut cx);
            for (edge, value) in [("left edge", field.left()), ("width", field.size.width)] {
                assert_eq!(
                    f32::from(value).fract(),
                    0.,
                    "the field's {edge} is {value:?} {at}"
                );
            }
            assert!(
                (f32::from(field.center().x) - 900.5).abs() <= 0.5,
                "the field's middle is {:?} {at}",
                field.center().x
            );
            assert_text_whole(&window, "b", &at, &mut cx);
        }
    }
}

/// The bug review of ticket 15 found that while the sidebar follows no folder, the field was
/// only as wide as the key caps with their space at each side. It is never narrower than with
/// a folder of 12 characters, its icon and the key.
#[gpui::test]
fn without_a_folder_the_field_is_as_wide_as_with_a_folder_of_12_characters(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open(&testing::folder("toolbar-no-folder"), cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    window
        .update(&mut cx, |this, _, cx| this.follow_no_folder(cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(
        window
            .read_with(&cx, RutaWindow::focused_folder_label)
            .unwrap(),
        None
    );
    let field = bounds("palette-field", &mut cx).size.width;
    let key = bounds("palette-field-key", &mut cx).size.width;
    let least = cx.update(|_, cx| {
        look::scaled(look::FOLDER_FLOOR, cx) + look::icon_size(cx) + 2. * f32::from(key)
    });
    assert!(
        f32::from(field) >= least,
        "the field is {field:?}, less than {least}"
    );
}

#[gpui::test]
fn the_sidebar_button_shows_and_hides_the_sidebar(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("toolbar-sidebar-button"), cx);
    let shown = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| this.sidebar_state(cx).shown)
            .unwrap()
    };
    assert!(shown(&mut cx));
    click("sidebar-button", 1, &mut cx);
    assert!(!shown(&mut cx));
    click("sidebar-button", 1, &mut cx);
    assert!(shown(&mut cx));
}

/// The bounds of the field's folder and of its key. The key goes when the field narrows, and
/// a key the window can't find for a frame drops it too.
pub(super) fn middle_of_toolbar(cx: &mut VisualTestContext) -> [Bounds<Pixels>; 2] {
    ["palette-field-folder", "palette-field-key"].map(|part| {
        cx.debug_bounds(part)
            .unwrap_or_else(|| panic!("the toolbar shows {part}"))
    })
}

#[gpui::test]
fn the_field_keeps_its_key_while_a_sidebar_entry_is_dragged(cx: &mut TestAppContext) {
    let repo = testing::repo("toolbar-drag-entry", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let terminal = focused(&window, &mut cx);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        cx.debug_bounds("sidebar-entry-0").is_some()
    });
    let still = middle_of_toolbar(&mut cx);

    let from = cx.debug_bounds("sidebar-entry-0").unwrap().center();
    let to = title_bounds(terminal, &mut cx).bottom_left() + gpui::point(px(40.), px(40.));
    let none = Modifiers::default();
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    // The toolbar reads the key from the frame before, so the second step shows the first.
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    cx.simulate_mouse_move(to + gpui::point(px(1.), px(0.)), MouseButton::Left, none);
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| cx.has_active_drag()),
        "the entry is dragged"
    );
    assert_eq!(middle_of_toolbar(&mut cx), still);

    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
}
