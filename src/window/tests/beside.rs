//! The Preview beside the grid, from `docs/design.md`, sections "Sidebar", "Keyboard" and
//! "Look", at font size 12 and 16: where the panel lies, the button and the commands that move
//! it, the keyboard beside it, and a window too narrow for it.

use gpui::{Modifiers, TestAppContext};

use super::system::{SIZES, assert_near, set_font_size};
use super::*;
use crate::actions::{MinimizeTerminal, RenameTerminal, ShowPreviewBeside, ShowPreviewOver};

/// The panel's width at `font_size`: 400 at the default font size, grown with the font size in
/// whole pixels.
fn panel_width(font_size: f32) -> f32 {
    (400. * font_size / 12.).round()
}

/// A window of `width` by 800 pixels with the sidebar hidden, showing `a.txt` in the preview
/// beside the grid, moved there by the button in its header.
fn window_beside(
    name: &str,
    width: f32,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx, _) =
        window_with_file(name, "a.txt", b"a\n", size(px(width), px(800.)), cx);
    click("preview-Move", 1, &mut cx);
    (window, cx)
}

/// Checks that the panel's top is level with the focused terminal's top, that the panel is 8
/// from that terminal and from the right and bottom edges of a window `width` by 800 pixels, and
/// that no veil shows.
fn assert_beside(
    window: &WindowHandle<RutaWindow>,
    width: f32,
    font_size: f32,
    cx: &mut VisualTestContext,
) {
    let panel = bounds("preview-panel", cx);
    let terminal = focused_box(window, cx);
    let at = |what: &str| format!("{what} at size {font_size}");
    assert_near(
        panel.top(),
        f32::from(terminal.top()),
        &at("the panel's top"),
    );
    assert_near(
        panel.left() - terminal.right(),
        8.,
        &at("the space between the grid and the panel"),
    );
    assert_near(px(width) - panel.right(), 8., &at("the space at the right"));
    assert_near(px(800.) - panel.bottom(), 8., &at("the space under it"));
    assert_near(
        panel.size.width,
        panel_width(font_size),
        &at("the panel's width"),
    );
    assert!(cx.debug_bounds("preview-veil").is_none(), "the veil shows");
    assert!(
        cx.debug_bounds("preview-sheet").is_none(),
        "the sheet shows"
    );
}

#[gpui::test]
fn beside_the_grid_the_panel_is_level_with_the_grid_8_from_it_and_from_the_windows_edges(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-place", 1600., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        assert_beside(&window, 1600., font_size, &mut cx);
    }
}

#[gpui::test]
fn with_the_shelf_the_panel_still_ends_8_above_the_bottom_and_the_shelf_is_as_wide_as_the_grid(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("beside-shelf", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    open_from_file_search(&window, &mut cx);
    click("preview-Move", 1, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        assert_beside(&window, 1600., font_size, &mut cx);
        let terminal = focused_box(&window, &mut cx);
        let shelf = bounds("shelf", &mut cx);
        assert_near(
            shelf.right(),
            f32::from(terminal.right()),
            &format!("the Shelf's right edge at size {font_size}"),
        );
    }
}

#[gpui::test]
fn over_the_grid_with_the_shelf_the_sheet_ends_24_above_the_windows_bottom_edge(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("over-shelf", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    open_from_file_search(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        assert_near(
            px(800.) - bounds("preview-sheet", &mut cx).bottom(),
            24.,
            &format!("the space under the sheet at size {font_size}"),
        );
    }
}

#[gpui::test]
fn the_button_moves_the_preview_and_a_new_window_opens_the_next_file_in_the_same_place(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-button", 1600., cx);
    assert!(cx.debug_bounds("preview-panel").is_some());
    click("preview-Move", 1, &mut cx);
    assert!(cx.debug_bounds("preview-panel").is_none());
    assert!(cx.debug_bounds("preview-sheet").is_some());
    assert!(cx.debug_bounds("preview-veil").is_some());
    click("preview-Move", 1, &mut cx);
    assert!(cx.debug_bounds("preview-panel").is_some());
    press("escape", &mut cx);
    assert_eq!(preview(&window, &mut cx), None);

    let folder = window
        .read_with(&cx, RutaWindow::focused_folder)
        .unwrap()
        .unwrap();
    let (other, mut other_cx) = open_without_sidebar(&folder, &mut cx);
    other_cx.simulate_resize(size(px(1600.), px(800.)));
    open_from_file_search(&other, &mut other_cx);
    assert_beside(&other, 1600., 12., &mut other_cx);
}

#[gpui::test]
fn the_commands_move_the_preview_and_the_palette_lists_them(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_file(
        "beside-commands",
        "a.txt",
        b"a\n",
        size(px(1600.), px(800.)),
        cx,
    );
    cx.dispatch_action(ShowPreviewBeside);
    cx.run_until_parked();
    assert_beside(&window, 1600., 12., &mut cx);
    cx.dispatch_action(ShowPreviewOver);
    cx.run_until_parked();
    assert!(cx.debug_bounds("preview-sheet").is_some());
    assert!(cx.debug_bounds("preview-panel").is_none());

    press("escape cmd-shift-p", &mut cx);
    let labels = palette_labels(&window, &mut cx);
    for label in [
        "Show the preview beside the grid",
        "Show the preview over the window",
    ] {
        assert!(labels.iter().any(|shown| shown == label), "{labels:?}");
    }
}

#[gpui::test]
fn beside_the_grid_a_click_in_a_terminal_gives_it_the_keyboard_and_the_preview_stays(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-click", 1600., cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    assert!(preview_has_keyboard(&window, &mut cx));
    let id = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
    assert!(preview(&window, &mut cx).is_some());
    assert!(cx.debug_bounds("preview-panel").is_some());
}

#[gpui::test]
fn focus_right_on_the_grids_right_edge_moves_the_keyboard_to_the_preview_and_focus_left_returns_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-keys", 1600., cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let left = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    press("cmd-d", &mut cx);
    let right = focused(&window, &mut cx);
    assert_ne!(left, right);
    assert!(preview(&window, &mut cx).is_some());

    // The left terminal isn't on the right edge, so the key moves to its neighbour.
    press("cmd-alt-left cmd-alt-right", &mut cx);
    assert!(has_keyboard(&window, right, &mut cx));
    press("cmd-alt-right", &mut cx);
    assert!(preview_has_keyboard(&window, &mut cx));
    assert_eq!(focused(&window, &mut cx), right);
    press("cmd-alt-left", &mut cx);
    assert!(has_keyboard(&window, right, &mut cx));
    assert!(preview(&window, &mut cx).is_some());
}

/// A press on the preview's header or footer keeps the keyboard where it is, except from an
/// open rename field, which the press ends as a press elsewhere does.
#[gpui::test]
fn beside_the_grid_a_press_on_the_previews_header_or_footer_cancels_the_rename_field(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-rename", 1600., cx);
    // GPUI tells a view that the keyboard left it only while its window is active.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let terminal = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    let footer = bounds("preview-footer", &mut cx);
    for (part, at) in [
        ("the file name", bounds("preview-name", &mut cx).center()),
        (
            "the footer's empty part",
            gpui::point(footer.left() + px(4.), footer.center().y),
        ),
    ] {
        cx.dispatch_action(RenameTerminal);
        assert!(cx.debug_bounds("rename-field").is_some());
        cx.simulate_input("renamed");
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("rename-field").is_none(),
            "after a press on {part}"
        );
        assert_eq!(
            title(&window, terminal, &mut cx),
            "sh",
            "after a press on {part}"
        );
    }
}

/// Screen check 8 typed "echo left" 0.4 s after a click in a terminal beside the preview, and
/// the terminal lost its first letter. Here the keys follow the click with no time between,
/// once on a terminal that isn't focused and once on the focused one.
#[gpui::test]
fn beside_the_grid_keys_typed_at_once_after_a_click_in_a_terminal_all_reach_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-type-at-once", 1600., cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let left = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    press("cmd-d", &mut cx);
    let right = focused(&window, &mut cx);
    let right_center = focused_box(&window, &mut cx).center();
    press("cmd-alt-left", &mut cx);
    let left_center = focused_box(&window, &mut cx).center();
    // Each time the keyboard goes from the left terminal through the right one to the preview,
    // which leaves the right one focused.
    for (id, center, presses, line) in [
        (
            left,
            left_center,
            "cmd-alt-right cmd-alt-right",
            "echo left",
        ),
        (
            right,
            right_center,
            "cmd-alt-right cmd-alt-right",
            "echo right",
        ),
    ] {
        press(presses, &mut cx);
        assert!(preview_has_keyboard(&window, &mut cx));
        click_at(center, 1, &mut cx);
        type_line(line, &mut cx);
        wait_for(line, &mut cx, |cx| {
            screen_text(&window, id, cx).contains(line)
        });
    }
}

/// Screen check 8 found the preview beside a grid 392 wide in a window 816 wide, where the
/// panel is 400.
#[gpui::test]
fn a_window_too_narrow_for_the_panel_beside_the_grid_shows_the_preview_over_the_grid(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-narrow", 1600., cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let panel = panel_width(font_size);
        // The terminal starts 8 from the window's left edge and ends 8 before the panel, which
        // ends 8 before the right edge, so at this width the terminal is as wide as the panel.
        let fits = 2. * panel + 24.;
        for width in [fits - 8., fits - 1.] {
            cx.simulate_resize(size(px(width), px(800.)));
            cx.run_until_parked();
            assert!(
                cx.debug_bounds("preview-panel").is_none(),
                "beside a grid {} wide in a window {width} wide at size {font_size}",
                f32::from(focused_box(&window, &mut cx).size.width)
            );
            assert!(cx.debug_bounds("preview-sheet").is_some(), "{width}");
        }
        cx.simulate_resize(size(px(fits), px(800.)));
        assert_beside(&window, fits, font_size, &mut cx);
        assert_near(
            focused_box(&window, &mut cx).size.width,
            panel,
            &format!("the grid beside the panel at size {font_size}"),
        );
    }
}

#[gpui::test]
fn in_a_window_too_narrow_for_the_panel_the_button_offers_the_place_beside_the_grid(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-narrow-button", 1600., cx);
    cx.simulate_resize(size(px(700.), px(800.)));
    assert!(cx.debug_bounds("preview-sheet").is_some());
    // The button moves the preview from where it shows, over the window, so it keeps the place
    // beside the grid for when the window has room again.
    click("preview-Move", 1, &mut cx);
    assert!(cx.debug_bounds("preview-sheet").is_some());
    cx.simulate_resize(size(px(1600.), px(800.)));
    assert_beside(&window, 1600., 12., &mut cx);
}

#[gpui::test]
fn each_shell_gets_its_new_size_when_the_panel_shows_and_when_it_goes(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_file(
        "beside-shells",
        "a.txt",
        b"a\n",
        size(px(1600.), px(800.)),
        cx,
    );
    let id = focused(&window, &mut cx);
    let (over, _) = columns_and_rows(&window, id, &mut cx);
    click("preview-Move", 1, &mut cx);
    let (beside, _) = columns_and_rows(&window, id, &mut cx);
    let character = window
        .update(&mut cx, |_, window, cx| {
            f32::from(crate::look::character_width(window, cx))
        })
        .unwrap();
    // The grid gives the panel and the space before it, 408 pixels.
    let lost = (over - beside) as f32;
    assert!((lost - 408. / character).abs() <= 1., "{over} to {beside}");
    let close = bounds("preview-Close", &mut cx).center();
    cx.simulate_click(close, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(columns_and_rows(&window, id, &mut cx).0, over);
}

/// A window 1600 by 800 pixels with the sidebar, showing `a.txt`, opened from the sidebar, in
/// the preview beside the grid. The window is active, so its views learn of the keyboard.
fn window_beside_from_sidebar(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let repo = testing::repo(name, &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt", "b.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
    wait_for("the file loads", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    click("preview-Move", 1, &mut cx);
    assert!(cx.debug_bounds("preview-panel").is_some());
    (window, cx)
}

#[gpui::test]
fn beside_the_grid_the_close_button_leaves_the_keyboard_in_the_terminal_that_has_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside_from_sidebar("beside-close-terminal", cx);
    let id = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));
    click("preview-Close", 1, &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn beside_the_grid_copy_path_from_the_sidebar_copies_its_selected_entry_and_the_footer_the_previews_file(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside_from_sidebar("beside-copy-path", cx);
    let folder = window
        .read_with(&cx, RutaWindow::focused_folder)
        .unwrap()
        .unwrap();
    let copied = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e down"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("b.txt"));
    assert!(preview(&window, &mut cx).is_some());

    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-c"));
    assert_eq!(
        copied(&mut cx),
        Some(folder.join("b.txt").display().to_string())
    );

    click("preview-Copy path", 1, &mut cx);
    assert_eq!(
        copied(&mut cx),
        Some(folder.join("a.txt").display().to_string())
    );
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn a_preview_that_goes_over_the_grid_takes_the_keyboard_from_the_terminal_under_it(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside("beside-goes-over", 1000., cx);
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    let id = focused(&window, &mut cx);
    click_at(focused_box(&window, &mut cx).center(), 1, &mut cx);
    assert!(has_keyboard(&window, id, &mut cx));

    // The grid beside the panel would be narrower than the panel.
    cx.simulate_resize(size(px(800.), px(800.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("preview-sheet").is_some());
    assert!(preview_has_keyboard(&window, &mut cx));

    // Back beside the grid, the preview keeps the keyboard.
    cx.simulate_resize(size(px(1000.), px(800.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("preview-panel").is_some());
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn beside_the_grid_a_click_on_the_sidebars_switch_leaves_the_keyboard_in_the_preview(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside_from_sidebar("beside-switch", cx);
    assert!(preview_has_keyboard(&window, &mut cx));
    click("sidebar-segment-changes", 1, &mut cx);
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn beside_the_grid_the_close_button_gives_the_keyboard_that_the_window_has_to_the_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_beside_from_sidebar("beside-close-window", cx);
    // The 8 pixels under the grid belong to no part, so the window takes the keyboard there.
    let under_grid = gpui::point(focused_box(&window, &mut cx).center().x, px(796.));
    click_at(under_grid, 1, &mut cx);
    let id = focused(&window, &mut cx);
    assert!(!has_keyboard(&window, id, &mut cx));
    assert!(!sidebar_has_keyboard(&window, &mut cx));
    assert!(!preview_has_keyboard(&window, &mut cx));

    click("preview-Close", 1, &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(has_keyboard(&window, id, &mut cx));
}
