//! What the command palette lists in a window, from `docs/design.md`, section "Command
//! palette".

use gpui::TestAppContext;

use super::*;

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
