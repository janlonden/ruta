//! The switch of segments that shows a diff side by side or unified, and the sheet that widens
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
fn a_click_on_a_segment_of_the_switch_shows_the_diff_in_that_form(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-switch", cx);
    open_diff(&window, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::Unified));

    click("preview-Side by side", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));
    click("preview-Side by side", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));

    click("preview-Unified", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::Unified));
}

/// The sheet widens to the terminals' width less 24 at each side, on the window's middle.
#[gpui::test]
fn side_by_side_widens_the_sheet_to_the_terminals_less_24_at_each_side(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-sheet", cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    open_diff(&window, &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 704.);

    click("preview-Side by side", 1, &mut cx);
    let (widened, room) = (sheet(&mut cx), focused_box(&window, &mut cx));
    assert_eq!(widened.size.width, room.size.width - px(48.));
    assert_eq!(widened.center().x, px(800.));

    click("preview-Unified", 1, &mut cx);
    assert_eq!(f32::from(sheet(&mut cx).size.width), 704.);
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

#[gpui::test]
fn a_side_by_side_diff_beside_the_grid_shows_in_the_panels_width(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_two_changes("side-by-side-beside", cx);
    cx.simulate_resize(size(px(1600.), px(800.)));
    open_diff(&window, &mut cx);
    click("preview-Move", 1, &mut cx);
    let (panel, grid_before) = (bounds("preview-panel", &mut cx), grid(&mut cx));

    click("preview-Side by side", 1, &mut cx);
    assert_eq!(diff_form(&window, &mut cx), Some(DiffForm::SideBySide));
    assert_eq!(bounds("preview-panel", &mut cx), panel);
    assert_eq!(grid(&mut cx), grid_before);
}
