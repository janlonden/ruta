//! What the command palette lists in a window and how its scopes change, from
//! `docs/design.md`, section "Command palette".

use gpui::TestAppContext;

use super::system::{SIZES, set_font_size};
use super::*;
use crate::palette::Scope;

/// The palette's entries of the commands that act on the sidebar's selected entry or the file
/// in the preview.
const PATH_COMMANDS: [&str; 4] = [
    "Copy path",
    "Open in editor",
    "Show in file manager",
    "Open with default app",
];

/// Which of `PATH_COMMANDS` the palette lists.
fn listed_path_commands(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Vec<String> {
    palette_labels(window, cx)
        .into_iter()
        .filter(|label| PATH_COMMANDS.contains(&label.as_str()))
        .collect()
}

#[gpui::test]
fn the_palette_leaves_out_the_commands_on_a_path_while_no_entry_or_file_shows(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-no-path"), cx);
    press("cmd-shift-p", &mut cx);
    assert_eq!(listed_path_commands(&window, &mut cx), Vec::<String>::new());
}

#[gpui::test]
fn the_palette_lists_the_commands_on_a_path_while_the_sidebar_shows(cx: &mut TestAppContext) {
    let (window, mut cx) = open(&testing::folder("palette-sidebar-path"), cx);
    press("cmd-shift-p", &mut cx);
    assert_eq!(listed_path_commands(&window, &mut cx), PATH_COMMANDS);
}

#[gpui::test]
fn the_palette_lists_the_commands_on_a_path_while_the_preview_is_open(cx: &mut TestAppContext) {
    let (window, mut cx, _) = window_with_file(
        "palette-preview-path",
        "notes.txt",
        b"notes\n",
        size(px(800.), px(600.)),
        cx,
    );
    press("cmd-shift-p", &mut cx);
    assert_eq!(listed_path_commands(&window, &mut cx), PATH_COMMANDS);
}

/// The scope that the open palette shows.
fn scope(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Scope {
    window
        .read_with(cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().scope()
        })
        .unwrap()
}

#[gpui::test]
fn tab_shows_the_next_scope_and_shift_tab_the_one_before_and_the_query_stays(
    cx: &mut TestAppContext,
) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-tab"), cx);
    for font_size in SIZES {
        set_font_size(font_size, &mut cx);
        press("cmd-shift-p", &mut cx);
        assert_eq!(scope(&window, &mut cx), Scope::All);
        cx.simulate_input("sh");
        press("tab", &mut cx);
        assert_eq!(
            scope(&window, &mut cx),
            Scope::Terminals,
            "at size {font_size}"
        );
        assert_eq!(palette_labels(&window, &mut cx), ["sh"]);
        assert!(cx.debug_bounds("palette-heading-0").is_none());
        press("tab", &mut cx);
        assert_eq!(scope(&window, &mut cx), Scope::Commands);
        assert!(
            palette_labels(&window, &mut cx)
                .iter()
                .all(|label| label.to_lowercase().contains("sh")),
        );
        press("shift-tab", &mut cx);
        assert_eq!(scope(&window, &mut cx), Scope::Terminals);
        assert!(palette_has_keyboard(&window, &mut cx));
        press("escape", &mut cx);
    }
}

#[gpui::test]
fn a_click_on_a_scope_shows_it_and_the_palette_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-scope-click"), cx);
    press("cmd-shift-p", &mut cx);
    click("palette-scope-Commands", 1, &mut cx);
    assert_eq!(scope(&window, &mut cx), Scope::Commands);
    assert!(palette_has_keyboard(&window, &mut cx));
    assert_eq!(palette_labels(&window, &mut cx)[0], "New terminal");
}

#[gpui::test]
fn enter_on_a_terminals_row_gives_it_the_focus_or_restores_it(cx: &mut TestAppContext) {
    let (window, mut cx) = open_without_sidebar(&testing::folder("palette-terminals"), cx);
    let first = focused(&window, &mut cx);
    press("cmd-t", &mut cx);
    let second = focused(&window, &mut cx);
    press("cmd-shift-p", &mut cx);
    assert_eq!(palette_labels(&window, &mut cx)[..2], ["sh", "sh"]);
    press("enter", &mut cx);
    assert_eq!(focused(&window, &mut cx), first);
    assert!(has_keyboard(&window, first, &mut cx));

    let before = rects(&window, &mut cx);
    press("cmd-m", &mut cx);
    assert_eq!(minimized(&window, &mut cx).len(), 1);
    assert_eq!(focused(&window, &mut cx), second);
    press("cmd-shift-p tab down", &mut cx);
    press("enter", &mut cx);
    assert_eq!(minimized(&window, &mut cx), Vec::new());
    assert_eq!(rects(&window, &mut cx), before);
    assert_eq!(focused(&window, &mut cx), first);
}
