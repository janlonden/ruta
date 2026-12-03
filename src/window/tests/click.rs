//! The mouse in the sidebar, the toolbar, the preview, the palette and the file search, the
//! sidebar's scroll, and the sizes of the sidebar's rows and the preview's rows at larger
//! font sizes.

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, Point, ScrollDelta, ScrollEvent, TestAppContext,
    TouchPhase, point,
};

use super::*;
use crate::look::{self, ROW_HEIGHT};
use crate::sidebar::{Entry, View};
use crate::testing::write;

fn entries(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            this.sidebar(cx)
                .entries()
                .iter()
                .map(|entry| match entry {
                    Entry::Change(change) => change.path.display().to_string(),
                    Entry::File { file, .. } => file.path.display().to_string(),
                })
                .collect()
        })
        .unwrap()
}

fn selected(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    let index = window
        .read_with(cx, |this, cx| this.sidebar(cx).selected())
        .unwrap()?;
    entries(window, cx).get(index).cloned()
}

fn preview_path(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            this.preview().map(|view| {
                view.read(cx)
                    .path()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
        })
        .unwrap()
}

pub(super) fn click(selector: &'static str, count: usize, cx: &mut VisualTestContext) {
    let position = cx.debug_bounds(selector).unwrap().center();
    click_at(position, count, cx);
}

/// Moves the pointer to `position` and clicks the left button there `count` times, as a double
/// click does for 2.
pub(super) fn click_at(position: Point<gpui::Pixels>, count: usize, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, None, Modifiers::default());
    for click_count in 1..=count {
        cx.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    }
    cx.run_until_parked();
}

/// A repo with a folder, two files and a changed file, and a window with its entries listed.
fn window_in_repo(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let repo = testing::repo(
        name,
        &[
            ("a.txt", "a\n"),
            ("b.txt", "b\n"),
            ("dir/x.txt", "x\n"),
            ("dir/y.txt", "y\n"),
        ],
    );
    write(&repo, "a.txt", "a\nmore\n");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx).len() == 3
    });
    (window, cx, repo)
}

#[gpui::test]
fn a_click_selects_an_entry_and_moves_the_keyboard_to_the_sidebar(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-select", cx);
    assert!(!sidebar_has_keyboard(&window, &mut cx));
    // The entries are dir, a.txt and b.txt.
    click("sidebar-entry-2", 1, &mut cx);
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("b.txt"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    // The arrow keys continue from the clicked entry.
    cx.simulate_keystrokes("up");
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("a.txt"));
}

#[gpui::test]
fn a_double_click_opens_the_preview_of_a_file_and_the_diff_of_a_change(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-open", cx);
    click("sidebar-entry-2", 2, &mut cx);
    assert_eq!(preview_path(&window, &mut cx).as_deref(), Some("b.txt"));
    wait_for("the file loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Text { .. }))
    });
    click("preview-Close", 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx), None);

    click("sidebar-label-changes", 1, &mut cx);
    assert_eq!(
        window
            .read_with(&cx, |this, cx| this.sidebar(cx).view())
            .unwrap(),
        View::ChangesList
    );
    wait_for("the changes list has the change", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    click("sidebar-entry-0", 2, &mut cx);
    wait_for("the diff loads", &mut cx, |cx| {
        matches!(preview(&window, cx), Some(Preview::Diff(_)))
    });
}

#[gpui::test]
fn the_arrow_and_a_double_click_on_the_name_open_and_close_a_folder(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-folder", cx);
    click("sidebar-arrow-0", 1, &mut cx);
    wait_for("the folder opens", &mut cx, |cx| {
        entries(&window, cx).len() == 5
    });
    assert_eq!(preview_path(&window, &mut cx), None);

    // The name of the folder, not its arrow.
    let entry = cx.debug_bounds("sidebar-entry-0").unwrap();
    let name = point(entry.left() + px(60.), entry.center().y);
    click_at(name, 2, &mut cx);
    wait_for("the folder closes", &mut cx, |cx| {
        entries(&window, cx).len() == 3
    });
}

#[gpui::test]
fn a_click_on_an_entry_replaces_an_open_preview(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-replace", cx);
    click("sidebar-entry-1", 2, &mut cx);
    assert_eq!(preview_path(&window, &mut cx).as_deref(), Some("a.txt"));
    click("sidebar-entry-2", 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx).as_deref(), Some("b.txt"));
    // A click on a folder leaves the preview alone.
    click("sidebar-entry-0", 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx).as_deref(), Some("b.txt"));
    // Closing it gives the keyboard back to the sidebar, where the preview opened from.
    click("preview-Close", 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx), None);
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

/// A window with the preview of a.txt open and the keyboard in the sidebar, after a click on
/// the folder above it.
fn preview_with_the_keyboard_in_the_sidebar(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx, _) = window_in_repo(name, cx);
    click("sidebar-entry-1", 2, &mut cx);
    click("sidebar-entry-0", 1, &mut cx);
    assert_eq!(preview_path(&window, &mut cx).as_deref(), Some("a.txt"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    (window, cx)
}

#[gpui::test]
fn focus_right_from_the_sidebar_closes_the_preview_and_the_terminal_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = preview_with_the_keyboard_in_the_sidebar("click-preview-focus", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(preview_path(&window, &mut cx), None);
    let terminal = focused(&window, &mut cx);
    assert!(has_keyboard(&window, terminal, &mut cx));
}

#[gpui::test]
fn cmd_b_from_the_sidebar_closes_the_preview_and_the_terminal_has_the_keyboard(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = preview_with_the_keyboard_in_the_sidebar("click-preview-hide", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    assert_eq!(preview_path(&window, &mut cx), None);
    let terminal = focused(&window, &mut cx);
    assert!(has_keyboard(&window, terminal, &mut cx));
}

/// A repo with more files than the sidebar shows at once, and a window with them listed and
/// the first one selected by a click.
fn window_with_many_files(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, PathBuf) {
    let files: Vec<(String, &str)> = (0..80).map(|i| (format!("f{i:02}.txt"), "x\n")).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let repo = testing::repo(name, &files);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar lists the files", &mut cx, |cx| {
        entries(&window, cx).len() == 80
    });
    click("sidebar-entry-0", 1, &mut cx);
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("f00.txt"));
    (window, cx, repo)
}

fn scrolled(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> f32 {
    window
        .read_with(cx, |this, cx| this.sidebar_view().read(cx).scrolled())
        .unwrap()
}

/// Turns the wheel over the sidebar far enough that the first entries leave the view.
fn wheel_down(cx: &mut VisualTestContext) {
    let over = cx.debug_bounds("sidebar-entry-1").unwrap().center();
    cx.simulate_event(ScrollEvent {
        position: over,
        delta: ScrollDelta::Lines(point(0., -20.)),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
}

#[gpui::test]
fn the_wheel_scrolls_the_sidebar(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_many_files("click-wheel", cx);
    assert_eq!(scrolled(&window, &mut cx), 0.);
    wheel_down(&mut cx);
    assert!(scrolled(&window, &mut cx) > 0.);
}

#[gpui::test]
fn a_relist_that_keeps_the_selection_keeps_the_scroll_of_the_wheel(cx: &mut TestAppContext) {
    let (window, mut cx, repo) = window_with_many_files("click-wheel-relist", cx);
    wheel_down(&mut cx);
    let wheeled = scrolled(&window, &mut cx);
    assert!(wheeled > 0.);
    // A file after the last one, as a build writes it, leaves the selection on its line.
    write(&repo, "f99.txt", "x\n");
    wait_for("the sidebar lists the new file", &mut cx, |cx| {
        entries(&window, cx).len() == 81
    });
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("f00.txt"));
    assert_eq!(scrolled(&window, &mut cx), wheeled);
}

#[gpui::test]
fn a_move_of_the_selection_by_keyboard_scrolls_it_into_view(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_many_files("click-wheel-key", cx);
    wheel_down(&mut cx);
    let wheeled = scrolled(&window, &mut cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("f01.txt"));
    let row = window
        .read_with(&cx, |_, cx| look::scaled(ROW_HEIGHT, cx))
        .unwrap();
    assert!(wheeled > row);
    // The second entry is at the top of the list.
    assert_eq!(scrolled(&window, &mut cx), row);
}

#[gpui::test]
fn the_commands_label_opens_the_command_palette(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-commands", cx);
    assert!(!palette_is_open(&window, &mut cx));
    click("commands-label", 1, &mut cx);
    assert!(palette_is_open(&window, &mut cx));
    // A second click on the label, which the palette's backdrop covers, closes it.
    let toolbar = cx.debug_bounds("commands-label").unwrap().center();
    click_at(toolbar, 1, &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_outside_the_palette_closes_it(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-palette", cx);
    click("commands-label", 1, &mut cx);
    let outside = point(px(5.), px(500.));
    click_at(outside, 1, &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_click_on_a_palette_entry_runs_it(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-palette-run", cx);
    click("commands-label", 1, &mut cx);
    // The first entry is New terminal.
    click("palette-row-0", 1, &mut cx);
    assert!(!palette_is_open(&window, &mut cx));
    assert_eq!(rects(&window, &mut cx).len(), 2);
}

#[gpui::test]
fn a_click_on_a_file_search_entry_opens_the_file(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("click-search", cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the search lists the files", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.file_search()
                    .is_some_and(|view| view.read(cx).search().matches().count() == 4)
            })
            .unwrap()
    });
    click("file-search-row-0", 1, &mut cx);
    assert!(
        window
            .read_with(&cx, |this, _| this.file_search().is_none())
            .unwrap()
    );
    assert!(preview_path(&window, &mut cx).is_some());
}

#[gpui::test]
fn the_sidebar_row_height_and_width_grow_with_the_font_size(cx: &mut TestAppContext) {
    let (_, mut cx, _) = window_in_repo("font-sidebar", cx);
    let entry = cx.debug_bounds("sidebar-entry-0").unwrap();
    change_config("[font]\nsize = 24", &mut cx);
    let doubled = cx.debug_bounds("sidebar-entry-0").unwrap();
    assert_eq!(
        f32::from(doubled.size.height),
        2. * f32::from(entry.size.height)
    );
    // The entry ends 2 gaps short of each edge, and the gaps keep their pixels.
    let edges = 4. * look::GAP;
    assert_eq!(
        f32::from(doubled.size.width) + edges,
        2. * (f32::from(entry.size.width) + edges)
    );
}

#[gpui::test]
fn at_72_pixels_the_sidebar_row_and_the_preview_rows_hold_their_text(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_in_repo("font-72", cx);
    change_config("[font]\nsize = 72", &mut cx);
    let entry = cx.debug_bounds("sidebar-entry-0").unwrap();
    // A line of text at 72 pixels is 1.5 times that high, and the row is 26 / 12 times it.
    assert!(f32::from(entry.size.height) >= 72. * 1.5);
    click("sidebar-entry-1", 2, &mut cx);
    wait_for("the preview opens", &mut cx, |cx| {
        preview_path(&window, cx).is_some()
    });
    let sheet = cx.debug_bounds("preview-sheet").unwrap();
    let (title_row, actions_row) = cx.update(|_, cx| {
        (
            look::scaled(look::PREVIEW_TITLE_ROW_HEIGHT, cx),
            look::scaled(look::PREVIEW_ACTIONS_ROW_HEIGHT, cx),
        )
    });
    let close = cx.debug_bounds("preview-Close").unwrap();
    assert!(f32::from(close.size.height) <= title_row);
    assert!(f32::from(close.bottom() - sheet.top()) <= title_row);
    let copy = cx.debug_bounds("preview-Copy path").unwrap();
    assert!(f32::from(copy.size.height) <= actions_row);
    assert!(f32::from(sheet.bottom() - copy.top()) <= actions_row);
}
