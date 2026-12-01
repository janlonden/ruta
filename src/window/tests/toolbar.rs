//! The toolbar's items fit in the window with a long branch and long minimized titles. The
//! window lays out with the real text system, so the text has its real widths.

use gpui::{Bounds, TestAppContext, TestDispatcher};

use super::*;
use crate::actions::{MinimizeTerminal, RenameTerminal};

/// A branch longer than any toolbar has room for.
const LONG_BRANCH: &str =
    "feature/ABC-1234-make-the-toolbar-handle-very-long-branch-names-gracefully";

/// Titles of 30 to 45 characters for the minimized terminals.
const LONG_TITLES: [&str; 4] = [
    "npm run dev -- --port 5173 --host 0.0.0.0",
    "cargo watch -x 'test --all-targets'",
    "tail -f /var/log/system.log | grep ruta",
    "ssh deploy@staging.example.com",
];

/// The debug selectors of the toolbar's items, from left to right.
const ITEMS: [&str; 10] = [
    "sidebar-label-files",
    "sidebar-label-changes",
    "toolbar-folder",
    "toolbar-branch",
    "commands-label",
    "minimized-0",
    "minimized-1",
    "minimized-2",
    "minimized-3",
    "minimized-more",
];

/// A test app whose windows lay text out with the platform's fonts, as the app does.
fn app_with_real_text() -> TestAppContext {
    TestAppContext::build_with_text_system(TestDispatcher::new(0), None, crate::test_text_system())
}

/// A window in a repo on `LONG_BRANCH` with four terminals minimized under `LONG_TITLES`.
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
    for title in LONG_TITLES {
        cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
        cx.dispatch_action(RenameTerminal);
        cx.simulate_input(title);
        cx.simulate_keystrokes("enter");
        cx.dispatch_action(MinimizeTerminal);
    }
    assert_eq!(minimized(&window, &mut cx).len(), LONG_TITLES.len());
    wait_for("the toolbar shows the branch", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.branch_label(cx).map(AsRef::as_ref) == Some(LONG_BRANCH)
            })
            .unwrap()
    });
    (window, cx)
}

/// The toolbar's items that show at `width`, with their bounds, from left to right.
fn items_at(width: f32, cx: &mut VisualTestContext) -> Vec<(&'static str, Bounds<Pixels>)> {
    cx.simulate_resize(size(px(width), px(600.)));
    cx.run_until_parked();
    let mut items: Vec<_> = ITEMS
        .into_iter()
        .filter_map(|item| cx.debug_bounds(item).map(|bounds| (item, bounds)))
        .collect();
    items.sort_by(|(_, a), (_, b)| f32::from(a.left()).total_cmp(&f32::from(b.left())));
    items
}

/// Checks that no two of the toolbar's items overlap and none passes the window's edges at
/// each width.
fn assert_items_fit(sidebar: bool) {
    let mut app = app_with_real_text();
    let (_window, mut cx) = crowded_window(sidebar, &mut app);
    for width in [400., 800., 1800.] {
        let items = items_at(width, &mut cx);
        assert!(
            items.iter().any(|(item, _)| *item == "minimized-more"),
            "the bar counts the entries it leaves out at {width}: {items:?}"
        );
        for (item, bounds) in &items {
            assert!(
                f32::from(bounds.left()) >= 0. && f32::from(bounds.right()) <= width,
                "{item} passes the edge at {width}: {bounds:?}"
            );
        }
        for pair in items.windows(2) {
            let [(left_item, left), (right_item, right)] = pair else {
                unreachable!("windows(2) gives pairs");
            };
            assert!(
                left.right() <= right.left(),
                "{left_item} overlaps {right_item} at {width}: {left:?} and {right:?}"
            );
        }
    }
}

#[test]
fn the_toolbar_items_fit_beside_the_sidebar_at_every_width() {
    assert_items_fit(true);
}

#[test]
fn the_toolbar_items_fit_without_the_sidebar_at_every_width() {
    assert_items_fit(false);
}
