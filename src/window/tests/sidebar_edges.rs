//! The sidebar's rows line up with the grid: the first row starts level with the first
//! terminal's top, and the entries end as far from the grid as terminals are from each other.
//! Where no window buttons sit at the toolbar's left end, the sidebar's labels start where the
//! text of its entries starts (`docs/design.md`, Look).

use gpui::{Bounds, TestAppContext};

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
