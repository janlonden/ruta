//! The sidebar's rows line up with the grid: the first row starts level with the first
//! terminal's top, and the entries end as far from the grid as terminals are from each other.
//! A folder's children start their arrow where its name starts, and a dragged entry has an
//! entry's height. Where no window buttons sit at the toolbar's left end, the sidebar's labels
//! start where the text of its entries starts (`docs/design.md`, Look).

use gpui::{Bounds, Modifiers, MouseButton, TestAppContext, point};

use super::toolbar::app_with_real_text;
use super::*;
use crate::actions::{ShowChangesList, ShowFileTree};
use crate::testing::write;

/// A window in a repo with one changed file and two terminals side by side, with the
/// sidebar's file tree drawn. It returns the left terminal.
fn window_with_two_terminals(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let repo = testing::repo(name, &[("a.txt", "a\n")]);
    write(&repo, "a.txt", "a\nb\n");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the file and its change", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
            && window
                .read_with(cx, |this, cx| this.sidebar(cx).changed_files() == 1)
                .unwrap()
    });
    let left = focused(&window, &mut cx);
    press("cmd-d", &mut cx);
    assert_ne!(focused(&window, &mut cx), left);
    (window, cx, left)
}

fn terminal_bounds(id: TerminalId, focus: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    bounds(format!("terminal-{}: {focus}", id.0).leak(), cx)
}

#[gpui::test]
fn the_sidebars_first_row_starts_level_with_the_first_terminal_at_12_and_16(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, left) = window_with_two_terminals("sidebar-edges-top", cx);
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.dispatch_action(ShowFileTree);
        let terminal = terminal_bounds(left, "unfocused", &mut cx);
        assert_eq!(
            bounds("sidebar-entry-0", &mut cx).top(),
            terminal.top(),
            "the file tree at a change of {change}"
        );
        cx.dispatch_action(ShowChangesList);
        assert_eq!(
            bounds("sidebar-heading-0", &mut cx).top(),
            terminal.top(),
            "the changes list at a change of {change}"
        );
    }
}

#[gpui::test]
fn a_selected_entry_ends_as_far_from_the_grid_as_terminals_are_from_each_other(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, left) = window_with_two_terminals("sidebar-edges-right", cx);
    let right = focused(&window, &mut cx);
    press("cmd-shift-e", &mut cx);
    assert_eq!(
        window
            .read_with(&cx, |this, cx| this.sidebar(cx).selected())
            .unwrap(),
        Some(0)
    );
    let entry = bounds("sidebar-entry-0", &mut cx);
    let first = terminal_bounds(left, "unfocused", &mut cx);
    let second = terminal_bounds(right, "focused", &mut cx);
    assert_eq!(first.left() - entry.right(), second.left() - first.right());
}

#[test]
fn a_folders_child_starts_its_arrow_where_the_folders_name_starts_at_12_and_16() {
    let mut app = app_with_real_text();
    let repo = testing::repo("sidebar-edges-indent", &[("src/util/lib.rs", "")]);
    let (window, mut cx) = open(&repo, &mut app);
    wait_for("the sidebar lists the folder", &mut cx, |cx| {
        entries(&window, cx) == ["src"]
    });
    click_at(bounds("sidebar-arrow-0", &mut cx).center(), 1, &mut cx);
    wait_for("the folder opens", &mut cx, |cx| {
        entries(&window, cx) == ["src", "src/util"]
    });
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        assert_eq!(
            bounds("sidebar-arrow-1", &mut cx).left(),
            bounds("sidebar-name-0", &mut cx).left(),
            "at a change of {change}"
        );
    }
}

#[test]
fn a_dragged_entry_is_as_high_as_an_entry_with_its_name_in_the_middle_at_12_and_16() {
    let mut app = app_with_real_text();
    let repo = testing::repo("sidebar-edges-dragged", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, &mut app);
    wait_for("the sidebar lists the file", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        let entry = bounds("sidebar-entry-0", &mut cx);
        let from = entry.center();
        let to = point(from.x + px(200.), from.y + px(100.));
        cx.simulate_mouse_move(from, None, Modifiers::default());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        let dragged = bounds("sidebar-dragged-entry", &mut cx);
        let name = bounds("sidebar-dragged-name", &mut cx);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            dragged.size.height, entry.size.height,
            "the height at a change of {change}"
        );
        // The layout rounds each edge to a device pixel, half a pixel on the test's screen,
        // so the space above and under the name may differ by that.
        let above = f32::from(name.top() - dragged.top());
        let under = f32::from(dragged.bottom() - name.bottom());
        assert!(
            (above - under).abs() <= 0.5,
            "at a change of {change} the name has {above} above it and {under} under it"
        );
    }
}

#[gpui::test]
fn in_full_screen_the_sidebars_labels_start_where_its_text_starts_at_12_and_16(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("sidebar-edges-labels", &[("src/a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the file tree lists the folder", &mut cx, |cx| {
        entries(&window, cx) == ["src"]
    });
    cx.simulate_keystrokes(&crate::test_keys("ctrl-cmd-f"));
    assert!(cx.update(|window, _| window.is_fullscreen()));
    for change in [0, 4] {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        assert_eq!(
            bounds("sidebar-label-files", &mut cx).left(),
            bounds("sidebar-arrow-0", &mut cx).left(),
            "at a change of {change}"
        );
    }
}
