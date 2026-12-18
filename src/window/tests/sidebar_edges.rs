//! The sidebar lines up with the grid: the switch at its top starts level with the first
//! terminal's top, and the first entry starts 8 under the switch, as the terminals start 8 under
//! the toolbar's controls. The entries' content
//! starts where the window buttons start, and their boxes end as far from the grid as terminals
//! are from each other. A folder's children start their arrow under its icon, a dragged entry
//! has an entry's height, and a click on a segment of the switch shows its view
//! (`docs/design.md`, Sidebar).

use gpui::{Bounds, Modifiers, MouseButton, TestAppContext, point};

use super::toolbar::app_with_real_text;
use super::*;
use crate::actions::{ShowChangesList, ShowFileTree};
use crate::sidebar::View;
use crate::testing::write;
use crate::window::edges::tests::drag_sidebar_edge;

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

/// The font sizes that each test checks, as changes of the default 12: 12 and 16.
const SIZE_CHANGES: [i32; 2] = [0, 4];

#[gpui::test]
fn the_switch_starts_level_with_the_first_terminal_and_the_first_entry_8_under_the_switch_at_12_and_16(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, left) = window_with_two_terminals("sidebar-edges-top", cx);
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.dispatch_action(ShowFileTree);
        let terminal = terminal_bounds(left, "unfocused", &mut cx);
        let switch = bounds("sidebar-switch", &mut cx);
        assert_eq!(
            switch.top(),
            terminal.top(),
            "the switch at a change of {change}"
        );
        assert_eq!(
            bounds("sidebar-entry-0", &mut cx).top() - switch.bottom(),
            px(8.),
            "the file tree at a change of {change}"
        );
        cx.dispatch_action(ShowChangesList);
        assert_eq!(
            bounds("sidebar-heading-0", &mut cx).top() - switch.bottom(),
            px(8.),
            "the changes list at a change of {change}"
        );
    }
}

#[gpui::test]
fn the_entries_content_starts_16_from_the_windows_left_edge_at_12_and_16(cx: &mut TestAppContext) {
    let (_, mut cx, _) = window_with_two_terminals("sidebar-edges-left", cx);
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        cx.dispatch_action(ShowFileTree);
        assert_eq!(
            bounds("sidebar-mark-0", &mut cx).left(),
            px(16.),
            "the file tree at a change of {change}"
        );
        cx.dispatch_action(ShowChangesList);
        assert_eq!(
            bounds("sidebar-mark-0", &mut cx).left(),
            px(16.),
            "the changes list at a change of {change}"
        );
    }
}

/// Every gap is 4, 8, 12, 16 or 24 (`docs/design.md`, Look).
#[gpui::test]
fn an_entrys_name_starts_8_after_its_arrow_and_icon_at_12_and_16(cx: &mut TestAppContext) {
    let (_, mut cx, _) = window_with_two_terminals("sidebar-edges-name", cx);
    cx.dispatch_action(ShowFileTree);
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        assert_eq!(
            bounds("sidebar-name-0", &mut cx).left() - bounds("sidebar-mark-0", &mut cx).right(),
            px(8.),
            "at a change of {change}"
        );
    }
}

#[gpui::test]
fn an_entrys_box_ends_8_from_the_grid_and_the_switch_spans_the_entries_at_12_and_16(
    cx: &mut TestAppContext,
) {
    let (_, mut cx, left) = window_with_two_terminals("sidebar-edges-right", cx);
    press("cmd-shift-e", &mut cx);
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        let entry = bounds("sidebar-entry-0", &mut cx);
        let switch = bounds("sidebar-switch", &mut cx);
        let terminal = terminal_bounds(left, "unfocused", &mut cx);
        assert_eq!(
            terminal.left() - entry.right(),
            px(8.),
            "at a change of {change}"
        );
        assert_eq!(entry.left(), px(8.), "at a change of {change}");
        assert_eq!(
            (switch.left(), switch.right()),
            (entry.left(), entry.right()),
            "at a change of {change}"
        );
    }
}

#[gpui::test]
fn a_click_on_a_segment_of_the_switch_shows_its_view_at_12_and_16(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_terminals("sidebar-edges-switch", cx);
    let view = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| this.sidebar(cx).view())
            .unwrap()
    };
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        click("sidebar-segment-changes", 1, &mut cx);
        assert_eq!(view(&mut cx), View::ChangesList, "at a change of {change}");
        assert!(
            bounds("sidebar-segment-changes", &mut cx).size.width > px(0.),
            "at a change of {change}"
        );
        click("sidebar-segment-files", 1, &mut cx);
        assert_eq!(view(&mut cx), View::FileTree, "at a change of {change}");
    }
}

#[gpui::test]
fn a_click_on_a_segment_of_the_switch_leaves_the_keyboard_in_the_focused_terminal(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, _) = window_with_two_terminals("sidebar-edges-switch-keyboard", cx);
    let terminal = focused(&window, &mut cx);
    assert!(has_keyboard(&window, terminal, &mut cx));
    for segment in ["sidebar-segment-changes", "sidebar-segment-files"] {
        click(segment, 1, &mut cx);
        assert!(has_keyboard(&window, terminal, &mut cx), "after {segment}");
    }
}

/// The sidebar's least width doesn't follow the switch's labels, so at that width "Changes"
/// with a count of three digits gives way, and the segments stay inside the switch.
#[test]
fn at_the_least_width_the_switch_holds_changes_with_a_count_of_three_digits_at_12_and_16() {
    let mut app = app_with_real_text();
    let repo = testing::repo("sidebar-edges-narrow-switch", &[("a.txt", "a\n")]);
    for index in 0..123 {
        write(&repo, &format!("new-{index}.txt"), "a\n");
    }
    let (window, mut cx) = open(&repo, &mut app);
    wait_for("the sidebar counts the changes", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| this.sidebar(cx).changed_files() == 123)
            .unwrap()
    });
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        drag_sidebar_edge(-1000., &mut cx);
        let switch = bounds("sidebar-switch", &mut cx);
        let files = bounds("sidebar-segment-files", &mut cx);
        let changes = bounds("sidebar-segment-changes", &mut cx);
        assert!(
            files.left() >= switch.left() + px(2.) && changes.right() <= switch.right() - px(2.),
            "at a change of {change} the segments {files:?} and {changes:?} leave the switch \
             {switch:?}"
        );
        assert!(changes.left() >= files.right(), "at a change of {change}");
    }
}

#[test]
fn a_folders_child_starts_its_arrow_under_the_folders_icon_at_12_and_16() {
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
    for change in SIZE_CHANGES {
        cx.update(|_, cx| settings::set_font_size_change(change, cx));
        assert_eq!(
            bounds("sidebar-arrow-1", &mut cx).left(),
            bounds("sidebar-icon-0", &mut cx).left(),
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
