//! The Shelf under the grid, from `docs/design.md`, section "Minimized terminals", at font size
//! 12 and 16: where it lies, where its first entry and that entry's mark start, what a click on
//! an entry does and the "+N" entry.

use gpui::{Bounds, Modifiers, MouseButton, TestAppContext};

use super::*;
use crate::actions::{MinimizeTerminal, RenameTerminal};

/// The font sizes that each test checks: the default and a larger one, where the heights grow.
const SIZES: [f32; 2] = [12., 16.];

/// A control's height at `font_size`: 28 at the default font size, grown with the font size in
/// whole pixels.
fn control(font_size: f32) -> f32 {
    (28. * font_size / 12.).round()
}

/// A window 1100 by 700 pixels, with the sidebar when `sidebar`.
fn window_at(
    name: &str,
    sidebar: bool,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let folder = testing::folder(name);
    let (window, cx) = if sidebar {
        open(&folder, cx)
    } else {
        open_without_sidebar(&folder, cx)
    };
    cx.simulate_resize(size(px(1100.), px(700.)));
    (window, cx)
}

fn set_font_size(font_size: f32, cx: &mut VisualTestContext) {
    change_config(&format!("[font]\nsize = {font_size}"), cx);
}

/// The box of terminal `id` as the window draws it.
fn terminal_box(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Bounds<Pixels> {
    let focused = focused(window, cx) == id;
    bounds(
        format!("terminal-{}: {}", id.0, focus_word(focused)).leak(),
        cx,
    )
}

fn assert_near(actual: Pixels, wanted: f32, what: &str) {
    let actual = f32::from(actual);
    assert!(
        (actual - wanted).abs() < 0.01,
        "{what} is {actual}, not {wanted}"
    );
}

#[gpui::test]
fn without_a_minimized_terminal_the_grid_ends_8_above_the_windows_bottom_edge(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_at("shelf-none", false, cx);
    let id = focused(&window, &mut cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let terminal = terminal_box(&window, id, &mut cx);
        assert_near(
            px(700.) - terminal.bottom(),
            8.,
            &format!("the space under the grid at size {font_size}"),
        );
        assert!(cx.debug_bounds("shelf").is_none(), "the Shelf shows");
    }
}

#[gpui::test]
fn the_shelf_is_a_control_high_8_under_the_grid_and_8_above_the_windows_bottom_edge(
    cx: &mut TestAppContext,
) {
    for sidebar in [false, true] {
        let name = if sidebar {
            "shelf-place-sidebar"
        } else {
            "shelf-place"
        };
        let (window, mut cx) = window_at(name, sidebar, cx);
        let left = focused(&window, &mut cx);
        press("cmd-t", &mut cx);
        cx.dispatch_action(MinimizeTerminal);
        for font_size in SIZES {
            set_font_size(font_size, &mut cx);
            let terminal = terminal_box(&window, left, &mut cx);
            let shelf = bounds("shelf", &mut cx);
            let entry = bounds("minimized-0", &mut cx);
            let mark = bounds("minimized-mark-0", &mut cx);
            let at = |what: &str| format!("{what} at size {font_size}, sidebar {sidebar}");
            assert_near(
                shelf.size.height,
                control(font_size),
                &at("the Shelf's height"),
            );
            assert_near(
                shelf.top() - terminal.bottom(),
                8.,
                &at("the space over it"),
            );
            assert_near(px(700.) - shelf.bottom(), 8., &at("the space under it"));
            assert_near(
                shelf.left(),
                f32::from(terminal.left()),
                &at("its left edge"),
            );
            assert_near(
                shelf.right(),
                f32::from(terminal.right()),
                &at("its right edge"),
            );
            assert_near(
                entry.left(),
                f32::from(terminal.left()),
                &at("the entry's left"),
            );
            assert_near(
                entry.size.height,
                control(font_size),
                &at("the entry's height"),
            );
            assert_near(mark.left() - entry.left(), 12., &at("the mark's inset"));
        }
    }
}

/// Every gap is 4, 8, 12, 16 or 24 (`docs/design.md`, Look).
#[gpui::test]
fn a_shelf_entrys_title_starts_8_after_its_mark(cx: &mut TestAppContext) {
    let (_, mut cx) = window_at("shelf-gap", false, cx);
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let mark = bounds("minimized-mark-0", &mut cx);
        let title = bounds("minimized-title-0", &mut cx);
        assert_near(
            title.left() - mark.right(),
            8.,
            &format!("the space after the mark at size {font_size}"),
        );
    }
}

#[gpui::test]
fn a_click_on_a_shelf_entry_restores_its_terminal(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("shelf-click", false, cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-t", &mut cx);
        let restored = focused(&window, &mut cx);
        cx.dispatch_action(MinimizeTerminal);
        assert_eq!(minimized(&window, &mut cx).len(), 1);

        click("minimized-0", 1, &mut cx);
        assert!(
            minimized(&window, &mut cx).is_empty(),
            "at size {font_size}"
        );
        assert_eq!(focused(&window, &mut cx), restored);
        assert!(has_keyboard(&window, restored, &mut cx));
        assert!(cx.debug_bounds("shelf").is_none(), "the empty Shelf shows");
    }
}

/// The veil over the grid lets the Shelf show through, and a click on an entry restores its
/// terminal there too, which closes the Preview as the restore key does.
#[gpui::test]
fn a_click_on_a_shelf_entry_restores_its_terminal_also_while_the_preview_is_over_the_grid(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("shelf-veil", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_without_sidebar(&repo, cx);
    cx.simulate_resize(size(px(1100.), px(700.)));
    press("cmd-t", &mut cx);
    let restored = focused(&window, &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    open_from_file_search(&window, &mut cx);
    assert!(cx.debug_bounds("preview-veil").is_some());

    click("minimized-0", 1, &mut cx);
    assert!(
        minimized(&window, &mut cx).is_empty(),
        "nothing is minimized"
    );
    assert_eq!(focused(&window, &mut cx), restored);
    assert!(has_keyboard(&window, restored, &mut cx));
    assert!(cx.debug_bounds("preview-veil").is_none());
}

#[gpui::test]
fn more_entries_than_fit_end_in_a_more_entry_that_counts_the_rest(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("shelf-more", false, cx);
    for _ in 0..6 {
        press("cmd-t", &mut cx);
        cx.dispatch_action(MinimizeTerminal);
    }
    cx.simulate_resize(size(px(500.), px(700.)));
    let count = minimized(&window, &mut cx).len();
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        let shelf = bounds("shelf", &mut cx);
        let shown: Vec<_> = (0..count)
            .map_while(|position| cx.debug_bounds(format!("minimized-{position}").leak()))
            .collect();
        let more = bounds("minimized-more", &mut cx);
        let at = |what: &str| format!("{what} at size {font_size}");
        assert!(!shown.is_empty(), "{}", at("an entry shows"));
        assert!(shown.len() < count, "{}", at("an entry is left out"));
        let label = format!("minimized-more-label: +{}", count - shown.len());
        assert!(
            cx.debug_bounds(label.clone().leak()).is_some(),
            "{}",
            at(&format!("{label} shows"))
        );
        let last = shown.last().unwrap();
        assert_near(
            more.left() - last.right(),
            8.,
            &at("the space before \"+N\""),
        );
        assert!(
            more.right() <= shelf.right(),
            "{}",
            at("\"+N\" ends in the Shelf")
        );
        for pair in shown.windows(2) {
            assert_near(
                pair[1].left() - pair[0].right(),
                8.,
                &at("the space between two"),
            );
        }
    }
    super::menu::right_click(bounds("minimized-more", &mut cx).center(), &mut cx);
    assert!(
        window
            .read_with(&cx, |this, _| this.over_grid.open_box().is_none())
            .unwrap(),
        "a right-click on \"+N\" opens a box"
    );
    click("minimized-more", 1, &mut cx);
    assert!(palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_right_click_on_more_and_a_press_on_the_shelfs_empty_space_leave_the_keyboard_in_the_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = window_at("shelf-keyboard", false, cx);
    for _ in 0..6 {
        press("cmd-t", &mut cx);
        cx.dispatch_action(MinimizeTerminal);
    }
    cx.simulate_resize(size(px(500.), px(700.)));
    let terminal = focused(&window, &mut cx);
    assert!(has_keyboard(&window, terminal, &mut cx));
    let more = bounds("minimized-more", &mut cx);
    super::menu::right_click(more.center(), &mut cx);
    cx.run_until_parked();
    assert!(
        has_keyboard(&window, terminal, &mut cx),
        "after a right-click on \"+N\""
    );
    // The gap after the first entry, which the Shelf has on every platform.
    let first = bounds("minimized-0", &mut cx);
    let next = cx.debug_bounds("minimized-1").unwrap_or(more);
    let empty = gpui::point((first.right() + next.left()) / 2., first.center().y);
    for button in [MouseButton::Left, MouseButton::Right] {
        cx.simulate_mouse_down(empty, button, Modifiers::default());
        cx.simulate_mouse_up(empty, button, Modifiers::default());
        cx.run_until_parked();
        assert!(
            has_keyboard(&window, terminal, &mut cx),
            "after a press of {button:?} on the Shelf's empty space"
        );
    }
}

#[gpui::test]
fn a_press_on_the_shelfs_empty_space_cancels_the_rename_field(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("shelf-rename", false, cx);
    // GPUI tells a view that the keyboard left it only while its window is active.
    window
        .update(&mut cx, |_, window, _| window.activate_window())
        .unwrap();
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    let terminal = focused(&window, &mut cx);
    cx.dispatch_action(RenameTerminal);
    assert!(cx.debug_bounds("rename-field").is_some());
    cx.simulate_input("renamed");
    let entry = bounds("minimized-0", &mut cx);
    let empty = gpui::point(entry.right() + px(4.), entry.center().y);
    cx.simulate_mouse_down(empty, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(empty, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("rename-field").is_none());
    assert_eq!(title(&window, terminal, &mut cx), "sh");
}

#[gpui::test]
fn a_zoomed_terminal_covers_the_grid_and_leaves_the_shelf_in_sight(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("shelf-zoom", false, cx);
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    press("cmd-t", &mut cx);
    let zoomed = focused(&window, &mut cx);
    cx.dispatch_action(crate::actions::ZoomTerminal);
    let terminal = terminal_box(&window, zoomed, &mut cx);
    let shelf = bounds("shelf", &mut cx);
    assert_near(terminal.left(), 8., "the zoomed terminal's left edge");
    assert_near(
        shelf.top() - terminal.bottom(),
        8.,
        "the space over the Shelf",
    );
    assert!(cx.debug_bounds("minimized-0").is_some());
}

/// A title too wide for the Shelf shows 22 characters and the ellipsis, and its box is
/// as wide as that text, so its key is as far from it as from a whole title
/// (`docs/design.md`, Minimized terminals). The first title has a space as its 23rd
/// character, which the cut leaves out, and the second has none.
#[test]
fn a_cut_title_in_the_shelf_is_as_wide_as_its_22_characters_and_the_ellipsis() {
    let titles = [
        "A title that a program set which is far too long",
        "abcdefghijklmnopqrstuvwxyz0123456789",
    ];
    let mut app = super::toolbar::app_with_real_text();
    let (_window, mut cx) = open_without_sidebar(&testing::folder("shelf-cut-title"), &mut app);
    for title in titles {
        press("cmd-t", &mut cx);
        cx.dispatch_action(RenameTerminal);
        testing::type_at_once(title, &mut cx);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    }
    cx.simulate_resize(size(px(1800.), px(600.)));
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.run_until_parked();
        for (position, title) in titles.iter().enumerate() {
            let cut: String = title.chars().take(22).chain(['…']).collect();
            let width = cx
                .update(|window, cx| look::text_width(&cut, gpui::FontWeight::NORMAL, window, cx));
            let shown = cx
                .debug_bounds(format!("minimized-title-{position}").leak())
                .unwrap();
            // The layout rounds a box to whole pixels, and a character is 7.4 or more.
            assert!(
                (f32::from(shown.size.width) - width).abs() < 1.,
                "at a change of {change}, {title:?} is {shown:?} wide, and {cut:?} is {width}"
            );
        }
    }
}

/// The Shelf draws on every frame, and a cut shapes the title again, so the Shelf keeps a cut
/// title while the title and the font stay, also when another terminal is
/// minimized, and cuts it again at another font size. A cut that ran again would make a new
/// string.
#[test]
fn the_shelf_cuts_a_title_again_only_when_the_font_changes() {
    let title = "A title that a program set which is far too long";
    let mut app = super::toolbar::app_with_real_text();
    let (window, mut cx) = open_without_sidebar(&testing::folder("shelf-kept-cut"), &mut app);
    let minimize = |title: &str, cx: &mut VisualTestContext| {
        press("cmd-t", cx);
        cx.dispatch_action(RenameTerminal);
        testing::type_at_once(title, cx);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    };
    let shown = |cx: &mut VisualTestContext| {
        let position = minimized(&window, cx)
            .iter()
            .position(|terminal| terminal.title == title)
            .unwrap();
        window
            .read_with(cx, |this, _| this.shown_titles.titles()[position].clone())
            .unwrap()
    };
    minimize(title, &mut cx);
    let cut = shown(&mut cx);
    assert!(cut.ends_with('…'), "{cut:?} isn't cut");
    let same = |other: &SharedString| other.as_ptr() == cut.as_ptr();
    cx.simulate_resize(size(px(1200.), px(600.)));
    cx.run_until_parked();
    assert!(
        same(&shown(&mut cx)),
        "a frame with the same titles cuts again"
    );
    minimize("short", &mut cx);
    assert_eq!(minimized(&window, &mut cx).len(), 2);
    assert!(
        same(&shown(&mut cx)),
        "another minimized terminal cuts again"
    );
    cx.update(|_, cx| settings::set_font_size_change(4, cx));
    cx.run_until_parked();
    let bigger = shown(&mut cx);
    assert!(
        !same(&bigger) && bigger.ends_with('…'),
        "a change of the font size keeps {bigger:?}"
    );
}

#[gpui::test]
fn a_press_on_the_shelfs_empty_space_leaves_the_keyboard_in_the_sidebar(cx: &mut TestAppContext) {
    let (window, mut cx) = window_at("shelf-sidebar-keyboard", true, cx);
    press("cmd-t", &mut cx);
    cx.dispatch_action(MinimizeTerminal);
    press("cmd-shift-e", &mut cx);
    assert!(sidebar_has_keyboard(&window, &mut cx));
    let entry = bounds("minimized-0", &mut cx);
    let empty = gpui::point(entry.right() + px(4.), entry.center().y);
    for button in [MouseButton::Left, MouseButton::Right] {
        cx.simulate_mouse_down(empty, button, Modifiers::default());
        cx.simulate_mouse_up(empty, button, Modifiers::default());
        cx.run_until_parked();
        assert!(
            sidebar_has_keyboard(&window, &mut cx),
            "after a press of {button:?} on the Shelf's empty space"
        );
    }
}
