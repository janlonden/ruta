//! The pill that switches a diff between side by side and unified, and the sheet that widens
//! for side by side (`docs/design.md`, Look).

use super::*;
use crate::preview::DiffForm;

/// How the diff in the preview shows, or `None` while the preview shows no diff.
fn diff_form(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<DiffForm> {
    window.read_with(cx, RutaWindow::diff_form).unwrap()
}

/// A window in a repo where `a.txt` and `b.txt` changed, with the changes list in the sidebar,
/// and the repo's folder.
fn window_with_two_changes(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(name, &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    testing::write(&repo, "a.txt", "a\nmore a\n");
    testing::write(&repo, "b.txt", "b\nmore b\n");
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g"));
    wait_for("the changes list shows both changes", &mut cx, |cx| {
        entries(&window, cx) == ["Unstaged a.txt", "Unstaged b.txt"]
    });
    (window, cx, repo)
}

/// Opens the diff of the selected change with Enter, from the sidebar.
fn open_diff(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) {
    press("enter", cx);
    wait_for("the diff shows", cx, |cx| diff_form(window, cx).is_some());
}

#[gpui::test]
fn the_pill_names_the_mode_it_switches_to_and_a_click_on_it_switches(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-pill", cx);
    open_diff(&window, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::Unified));
    assert!(cx.debug_bounds("preview-Unified").is_none());

    click("preview-Side by side", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));
    assert!(cx.debug_bounds("preview-Side by side").is_none());

    click("preview-Unified", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::Unified));
    assert!(cx.debug_bounds("preview-Unified").is_none());
}

#[gpui::test]
fn side_by_side_widens_the_sheet_to_28_pixels_from_each_side_of_the_grid(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-sheet", cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    open_diff(&window, &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 700.);

    click("preview-Side by side", 1, &mut cx);
    let (widened, room) = (sheet(&mut cx), grid(&mut cx));
    assert_eq!(f32::from(widened.left() - room.left()), 28.);
    assert_eq!(f32::from(room.right() - widened.right()), 28.);

    click("preview-Unified", 1, &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 700.);
}

#[gpui::test]
fn the_next_diff_opens_in_the_mode_of_the_last_switch(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-next-diff", cx);
    open_diff(&window, &mut cx);
    click("preview-Side by side", 1, &mut cx);

    press("escape down", &mut cx);
    assert_eq!(diff_form(&window, &mut cx), None);
    open_diff(&window, &mut cx);
    assert_eq!(
        selected(&window, &mut cx).as_deref(),
        Some("Unstaged b.txt")
    );
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));
    assert!(cx.debug_bounds("preview-Unified").is_some());
}

#[gpui::test]
fn a_diff_that_refreshes_after_its_file_changes_stays_side_by_side(cx: &mut TestAppContext) {
    let (window, mut cx, repo) = window_with_two_changes("side-by-side-refresh", cx);
    open_diff(&window, &mut cx);
    click("preview-Side by side", 1, &mut cx);

    testing::write(&repo, "a.txt", "a\nmore a\nstill more\n");
    wait_for(
        "the diff shows the new line",
        &mut cx,
        |cx| matches!(preview(&window, cx), Some(Preview::Diff(diff)) if diff.contains("+still more")),
    );
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));
}
