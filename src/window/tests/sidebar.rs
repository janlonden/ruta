//! The sidebar, the preview and the file search in a window driven by the default keys.
//! Each terminal runs in a scratch git repo.

use gpui::TestAppContext;

use super::*;
use crate::actions::{
    MinimizeTerminal, OpenEntry, ShowChangesList, ShowFileTree, ShowInFileManager,
};
use crate::menu::Handoff;
use crate::preview::Image;
use crate::preview_view::Search;
use crate::sidebar::{Entry, SidebarState, View};
use crate::testing::{write, write_bytes};
use crate::window::sidebar::Handoffs;

/// The sidebar's root, or `None` before the first folder is found.
fn root(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| {
            let sidebar = this.sidebar(cx);
            sidebar.location().map(|location| location.root.clone())
        })
        .unwrap()
}

/// The entries of the sidebar's current view, as `<area> <path>` for a change and the path for
/// a file.
pub(super) fn entries(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            let sidebar = this.sidebar(cx);
            sidebar
                .entries()
                .iter()
                .map(|entry| match entry {
                    Entry::Change(change) => {
                        format!("{:?} {}", change.area, change.path.display())
                    }
                    Entry::File { file, .. } => file.path.display().to_string(),
                })
                .collect()
        })
        .unwrap()
}

fn state(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> SidebarState {
    window
        .read_with(cx, |this, cx| this.sidebar(cx).state())
        .unwrap()
}

/// The selected entry of the sidebar's current view, as `entries` writes it.
fn selected(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Option<String> {
    let index = window
        .read_with(cx, |this, cx| this.sidebar(cx).selected())
        .unwrap()?;
    entries(window, cx).get(index).cloned()
}

/// Waits for the file tree to list `files`, and opens the preview of the first one.
fn open_text_preview(
    window: &WindowHandle<RutaWindow>,
    files: &[&str],
    cx: &mut VisualTestContext,
) {
    wait_for("the sidebar shows the files", cx, |cx| {
        entries(window, cx) == files
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e enter"));
    wait_for("the text is shown", cx, |cx| {
        matches!(preview(window, cx), Some(Preview::Text { .. }))
    });
}

fn terminal_has_keyboard(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    let id = focused(window, cx);
    has_keyboard(window, id, cx)
}

pub(super) fn preview_has_keyboard(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> bool {
    window
        .update(cx, |this, window, cx| this.preview_has_keyboard(window, cx))
        .unwrap()
}

#[gpui::test]
fn running_cd_in_a_terminal_moves_the_sidebar_to_the_new_folder(cx: &mut TestAppContext) {
    let first = testing::repo("files-cd-first", &[("first.txt", "1\n")]);
    let second = testing::repo("files-cd-second", &[("src/second.rs", "2\n")]);
    let (window, mut cx) = open(&first, cx);
    wait_for("the sidebar shows the first repo", &mut cx, |cx| {
        entries(&window, cx) == ["first.txt"]
    });
    type_line(&format!("cd '{}'", second.join("src").display()), &mut cx);
    wait_for("the sidebar shows the second repo's root", &mut cx, |cx| {
        root(&window, cx) == Some(second.clone()) && entries(&window, cx) == ["src"]
    });
}

#[gpui::test]
fn focusing_a_terminal_in_another_worktree_shows_its_tree_and_changes(cx: &mut TestAppContext) {
    let repo = testing::repo("files-wt-main", &[("a.txt", "a\n")]);
    let worktree = testing::worktree(&repo, "files-wt-linked");
    write(&worktree, "a.txt", "a\nb\n");
    write(&repo, "b.txt", "b\n");
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    type_line(&format!("cd '{}'", worktree.display()), &mut cx);
    wait_for("the sidebar shows the worktree's tree", &mut cx, |cx| {
        root(&window, cx) == Some(worktree.clone()) && entries(&window, cx) == ["a.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g"));
    wait_for("the sidebar shows the worktree's change", &mut cx, |cx| {
        entries(&window, cx) == ["Unstaged a.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("escape cmd-alt-left"));
    wait_for("the sidebar shows the main repo's change", &mut cx, |cx| {
        root(&window, cx) == Some(repo.clone()) && entries(&window, cx) == ["Untracked b.txt"]
    });
}

#[gpui::test]
fn the_toolbar_shows_the_branch_and_follows_a_switch_and_a_folder_outside_a_repo(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("toolbar-branch", &[("a.txt", "a\n")]);
    let outside = testing::folder("toolbar-no-branch");
    let (window, mut cx) = open(&repo, cx);
    let branch = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                this.branch_label(cx).map(ToString::to_string)
            })
            .unwrap()
    };
    wait_for("the toolbar shows the branch", &mut cx, |cx| {
        branch(cx).as_deref() == Some("main")
    });
    testing::git(&repo, &["switch", "-q", "-c", "feature"]);
    wait_for("the toolbar shows the new branch", &mut cx, |cx| {
        branch(cx).as_deref() == Some("feature")
    });
    testing::git(&repo, &["switch", "-q", "--detach"]);
    let short = testing::short_head(&repo);
    wait_for("the toolbar shows the short hash", &mut cx, |cx| {
        branch(cx) == Some(short.clone())
    });
    type_line(&format!("cd '{}'", outside.display()), &mut cx);
    wait_for(
        "the toolbar shows no branch outside a repo",
        &mut cx,
        |cx| root(&window, cx) == Some(outside.clone()) && branch(cx).is_none(),
    );
}

#[gpui::test]
fn the_sidebar_lists_a_change_made_while_it_is_shown(cx: &mut TestAppContext) {
    let repo = testing::repo("files-watch", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the repo", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    write(&repo, "b.txt", "new\n");
    wait_for("the sidebar lists the new file", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt", "b.txt"]
    });
}

#[gpui::test]
fn cmd_b_hides_and_shows_the_sidebar_and_keeps_its_view(cx: &mut TestAppContext) {
    let repo = testing::repo("sidebar-toggle", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let shown = |view| SidebarState { shown: true, view };
    let hidden = |view| SidebarState { shown: false, view };
    assert_eq!(state(&window, &mut cx), shown(View::FileTree));
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g escape"));
    assert_eq!(state(&window, &mut cx), shown(View::ChangesList));
    cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    assert_eq!(state(&window, &mut cx), hidden(View::ChangesList));
    cx.simulate_keystrokes(&crate::test_keys("cmd-b"));
    assert_eq!(state(&window, &mut cx), shown(View::ChangesList));
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn cmd_shift_e_and_cmd_shift_g_show_the_hidden_sidebar_with_their_view(cx: &mut TestAppContext) {
    let repo = testing::repo("sidebar-show", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-b cmd-shift-g"));
    assert_eq!(
        state(&window, &mut cx),
        SidebarState {
            shown: true,
            view: View::ChangesList
        }
    );
    assert!(sidebar_has_keyboard(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("escape cmd-b cmd-shift-e"));
    assert_eq!(
        state(&window, &mut cx),
        SidebarState {
            shown: true,
            view: View::FileTree
        }
    );
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn cmd_shift_e_in_the_file_tree_keeps_the_keyboard_and_the_selection(cx: &mut TestAppContext) {
    let repo = testing::repo("sidebar-again", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the files", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt", "b.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e down cmd-shift-e"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("b.txt"));
}

#[gpui::test]
fn cmd_shift_e_in_the_file_tree_does_not_follow_the_folder(cx: &mut TestAppContext) {
    let first = testing::repo("sidebar-again-first", &[("first.txt", "1\n")]);
    let second = testing::repo("sidebar-again-second", &[("second.txt", "2\n")]);
    let (window, mut cx) = open(&first, cx);
    wait_for("the sidebar shows the first repo", &mut cx, |cx| {
        entries(&window, cx) == ["first.txt"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
    // The sidebar has the keyboard, so the line goes to the shell without the keys. The clock
    // stays still, so the folder timer doesn't move the sidebar.
    let cd = format!("cd '{}'\n", second.display());
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            this.terminal(id)
                .unwrap()
                .read(cx)
                .pty()
                .write(cd.into_bytes());
        })
        .unwrap();
    let folder = |cx: &mut VisualTestContext| {
        window
            .read_with(cx, |this, cx| {
                let id = this.arrangement().focused().unwrap();
                this.terminal(id).unwrap().read(cx).pty().folder()
            })
            .unwrap()
    };
    testing::wait_for("cd", || folder(&mut cx) == Some(second.clone()));
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
    cx.run_until_parked();
    assert_eq!(root(&window, &mut cx), Some(first.clone()));
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn focus_left_on_the_left_edge_moves_the_keyboard_to_the_sidebar(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-sidebar", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the repo", &mut cx, |cx| {
        entries(&window, cx) == ["a.txt"]
    });
    let terminal = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    assert_eq!(focused(&window, &mut cx), terminal);
    wait_for("the sidebar keeps the terminal's folder", &mut cx, |cx| {
        root(&window, cx) == Some(repo.clone())
    });
    assert_eq!(selected(&window, &mut cx), None);
}

#[gpui::test]
fn focus_left_on_the_left_edge_does_nothing_with_the_sidebar_hidden(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-sidebar-hidden", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-b cmd-alt-left"));
    assert!(terminal_has_keyboard(&window, &mut cx));
    assert!(!state(&window, &mut cx).shown);
}

#[gpui::test]
fn focus_right_in_the_sidebar_returns_the_keyboard_to_the_focused_terminal(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("focus-sidebar-back", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let left = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-alt-left"));
    assert_eq!(focused(&window, &mut cx), left);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert!(sidebar_has_keyboard(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(focused(&window, &mut cx), left);
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn focus_left_up_and_down_in_the_sidebar_do_nothing(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-sidebar-stay", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    // The focused terminal is the bottom right one, with neighbours to the left and above.
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-shift-d"));
    let terminal = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
    for key in ["cmd-alt-left", "cmd-alt-up", "cmd-alt-down"] {
        cx.simulate_keystrokes(&crate::test_keys(key));
        assert!(sidebar_has_keyboard(&window, &mut cx), "{key}");
        assert_eq!(focused(&window, &mut cx), terminal, "{key}");
    }
}

#[gpui::test]
fn the_focus_keys_do_nothing_in_the_preview(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-preview", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    // The focused terminal is the bottom right one, with neighbours to the left and above.
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-shift-d"));
    let terminal = focused(&window, &mut cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    for key in [
        "cmd-alt-left",
        "cmd-alt-up",
        "cmd-alt-down",
        "cmd-alt-right",
    ] {
        cx.simulate_keystrokes(&crate::test_keys(key));
        assert!(preview_has_keyboard(&window, &mut cx), "{key}");
        assert_eq!(focused(&window, &mut cx), terminal, "{key}");
    }
}

#[gpui::test]
fn cmd_t_in_the_preview_closes_it_and_the_new_terminal_has_the_keyboard(cx: &mut TestAppContext) {
    let repo = testing::repo("preview-new-terminal", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let first = focused(&window, &mut cx);
    open_text_preview(&window, &["a.txt"], &mut cx);

    cx.simulate_keystrokes(&crate::test_keys("cmd-t"));
    assert!(preview(&window, &mut cx).is_none());
    assert_ne!(focused(&window, &mut cx), first);
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn no_window_key_leaves_the_preview_drawn_without_the_keyboard(cx: &mut TestAppContext) {
    let repo = testing::repo("preview-window-keys", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    for key in [
        "cmd-t",
        "cmd-d",
        "cmd-shift-d",
        "cmd-alt-shift-left",
        "cmd-ctrl-left",
        "cmd-e",
        "cmd-m",
        "cmd-1",
        "cmd-shift-enter",
        "cmd-shift-enter",
        "cmd-shift-g",
        "cmd-shift-e",
        "cmd-alt-left",
        "cmd-alt-right",
        "cmd-shift-c",
        "cmd-b",
        "cmd-b",
        "cmd-w",
    ] {
        // `cmd-shift-g` leaves the changes list shown.
        cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
        open_text_preview(&window, &["a.txt"], &mut cx);
        cx.simulate_keystrokes(&crate::test_keys(key));
        cx.run_until_parked();
        let open = preview(&window, &mut cx).is_some();
        assert!(!open || preview_has_keyboard(&window, &mut cx), "{key}");
    }
}

#[gpui::test]
fn focus_right_in_a_palette_over_the_preview_changes_no_focus(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-palette-preview", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    // The focused terminal is the left one, with a neighbour to the right.
    cx.simulate_keystrokes(&crate::test_keys("cmd-d cmd-alt-left"));
    let terminal = focused(&window, &mut cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.dispatch_action(CommandPalette);
    assert!(palette_has_keyboard(&window, &mut cx));

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(focused(&window, &mut cx), terminal);
    assert!(!palette_is_open(&window, &mut cx));
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn the_preview_keeps_the_keyboard_when_the_shell_of_another_terminal_exits(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("preview-exit", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let first = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    open_text_preview(&window, &["a.txt"], &mut cx);

    exit_shell(&window, first, &mut cx);
    wait_for("the other terminal closes", &mut cx, |cx| {
        rects(&window, cx).len() == 1
    });
    assert!(preview(&window, &mut cx).is_some());
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn focus_left_from_the_palette_moves_the_keyboard_to_the_sidebar(cx: &mut TestAppContext) {
    let repo = testing::repo("focus-sidebar-palette", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("focus left", &mut cx);
    assert!(sidebar_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn typing_rea_in_the_file_tree_selects_the_readme(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "sidebar-typing",
        &[
            ("Cargo.toml", ""),
            ("README.md", "# Ruta\n"),
            ("rakefile", ""),
            ("src/main.rs", ""),
        ],
    );
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the files", &mut cx, |cx| {
        entries(&window, cx).len() == 4
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
    cx.simulate_input("rea");
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("README.md"));
    assert_eq!(entries(&window, &mut cx).len(), 4);
}

#[gpui::test]
fn a_click_on_a_label_switches_the_view(cx: &mut TestAppContext) {
    let repo = testing::repo("sidebar-click", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let label = cx.debug_bounds("sidebar-label-changes").unwrap();
    cx.simulate_click(label.center(), gpui::Modifiers::default());
    assert_eq!(state(&window, &mut cx).view, View::ChangesList);
    let label = cx.debug_bounds("sidebar-label-files").unwrap();
    cx.simulate_click(label.center(), gpui::Modifiers::default());
    assert_eq!(state(&window, &mut cx).view, View::FileTree);
}

#[gpui::test]
fn enter_on_a_change_opens_its_diff_and_esc_walks_back_to_the_terminal(cx: &mut TestAppContext) {
    let repo = testing::repo("files-diff", &[("a.txt", "a\n")]);
    write(&repo, "a.txt", "a\nb\n");
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-g"));
    wait_for("the sidebar lists the change", &mut cx, |cx| {
        entries(&window, cx) == ["Unstaged a.txt"]
    });
    assert!(sidebar_has_keyboard(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for(
        "the diff is shown",
        &mut cx,
        |cx| matches!(preview(&window, cx), Some(Preview::Diff(text)) if text.contains("+b\n")),
    );
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert_eq!(preview(&window, &mut cx), None);
    assert!(sidebar_has_keyboard(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn the_arrow_keys_open_a_folder_and_enter_shows_an_image(cx: &mut TestAppContext) {
    let repo = testing::repo("files-image", &[("img/logo.png", "png")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the folder", &mut cx, |cx| {
        entries(&window, cx) == ["img"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e right"));
    wait_for("the folder opens", &mut cx, |cx| {
        entries(&window, cx) == ["img", "img/logo.png"]
    });
    cx.simulate_keystrokes(&crate::test_keys("down enter"));
    wait_for("the image is shown", &mut cx, |cx| {
        preview(&window, cx)
            == Some(Preview::Image(Image {
                path: repo.join("img/logo.png"),
                width: None,
            }))
    });
}

#[gpui::test]
fn the_palette_closes_all_folders_and_keeps_the_top_folder_selected(cx: &mut TestAppContext) {
    let repo = testing::repo("files-close-all", &[("src/window/a.rs", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar shows the folder", &mut cx, |cx| {
        entries(&window, cx) == ["src"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e right"));
    wait_for("the folder opens", &mut cx, |cx| {
        entries(&window, cx) == ["src", "src/window"]
    });
    cx.simulate_keystrokes(&crate::test_keys("down right"));
    wait_for("the inner folder opens", &mut cx, |cx| {
        entries(&window, cx) == ["src", "src/window", "src/window/a.rs"]
    });
    cx.simulate_keystrokes(&crate::test_keys("down escape cmd-shift-p"));
    type_line("close all", &mut cx);
    assert_eq!(entries(&window, &mut cx), ["src"]);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-e"));
    assert_eq!(selected(&window, &mut cx).as_deref(), Some("src"));
}

#[gpui::test]
fn cmd_f_searches_the_text_preview_and_escape_closes_the_search_before_the_preview(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("files-search", &[("a.txt", "one\ntwo\none\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    assert!(!searching(&window, &mut cx));

    // Kit binds the key, so it isn't one of Ruta's commands that `test_keys` knows.
    cx.simulate_keystrokes(&label("cmd-f", "ctrl-f"));
    assert!(searching(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!searching(&window, &mut cx));
    assert!(preview(&window, &mut cx).is_some());

    // Kit's replace key opens the search without the replace field, because the preview is
    // read-only.
    cx.simulate_keystrokes(&label("cmd-shift-f", "ctrl-h"));
    assert_eq!(
        search(&window, &mut cx),
        Some(Search::Open { replacing: false })
    );
    cx.simulate_keystrokes(&crate::test_keys("escape escape"));
    assert_eq!(preview(&window, &mut cx), None);
}

#[gpui::test]
fn escape_in_the_text_closes_an_open_search_before_the_preview(cx: &mut TestAppContext) {
    let repo = testing::repo("files-search-text", &[("a.txt", "one\ntwo\none\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.simulate_keystrokes(&label("cmd-f", "ctrl-f"));
    window
        .update(&mut cx, |this, window, cx| {
            let text = this.preview().unwrap().read(cx).text_focus_handle(cx);
            text.unwrap().focus(window, cx);
        })
        .unwrap();

    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!searching(&window, &mut cx));
    assert!(preview(&window, &mut cx).is_some());
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert_eq!(preview(&window, &mut cx), None);
}

/// The search of the text preview, or `None` without a text preview.
pub(super) fn search(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<Search> {
    window
        .read_with(cx, |this, cx| {
            this.preview().and_then(|view| view.read(cx).search(cx))
        })
        .unwrap()
}

/// Whether the search of the text preview is open.
fn searching(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> bool {
    search(window, cx).is_some_and(|search| search != Search::Closed)
}

#[gpui::test]
fn show_in_file_manager_hands_over_the_previewed_file_and_then_the_selected_entry(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("files-handoff", &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt", "b.txt"], &mut cx);
    cx.dispatch_action(ShowInFileManager);
    cx.simulate_keystrokes(&crate::test_keys("escape down"));
    cx.dispatch_action(ShowInFileManager);

    let handoffs = cx.update(|_, cx| cx.default_global::<Handoffs>().0.clone());
    assert_eq!(
        handoffs,
        [
            (Handoff::ShowInFileManager, repo.join("a.txt")),
            (Handoff::ShowInFileManager, repo.join("b.txt"))
        ]
    );
}

#[gpui::test]
fn copy_path_puts_the_previewed_file_on_the_clipboard(cx: &mut TestAppContext) {
    let repo = testing::repo("files-copy", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-c"));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some(repo.join("a.txt").display().to_string()));
    // The read-only editor has the keyboard, and Esc still reaches the preview.
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert_eq!(preview(&window, &mut cx), None);
}

#[gpui::test]
fn open_in_editor_runs_the_editor_command_in_a_new_terminal(cx: &mut TestAppContext) {
    let repo = testing::repo("files-editor", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    let mut config = Config::defaults(Platform::current());
    config.editor = Some("sh -c 'basename \"$1\" > opened' editor".into());
    cx.update(|_, cx| settings::apply(Ok(config), cx));
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-o"));
    let terminals = window
        .read_with(&cx, |this, _| this.arrangement().grid().terminals().count())
        .unwrap();
    assert_eq!(terminals, 2);
    wait_for("the editor command runs", &mut cx, |_| {
        std::fs::read_to_string(repo.join("opened")).is_ok_and(|text| text == "a.txt\n")
    });
}

#[gpui::test]
fn open_in_editor_on_a_terminal_too_small_to_split_keeps_the_preview_and_its_keyboard(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("files-editor-refused", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    change_config("[grid]\ncolumns = 4\nrows = 2\n", &mut cx);
    open_text_preview(&window, &["a.txt"], &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-o"));
    assert_eq!(rects(&window, &mut cx).len(), 1);
    assert!(matches!(
        preview(&window, &mut cx),
        Some(Preview::Text { .. })
    ));
    assert!(preview_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn showing_git_ignored_files_from_the_palette_lists_them(cx: &mut TestAppContext) {
    let repo = testing::repo("files-ignored", &[(".gitignore", "*.log\n")]);
    write_bytes(&repo, "debug.log", b"");
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar hides the ignored file", &mut cx, |cx| {
        entries(&window, cx) == [".gitignore"]
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("ignored", &mut cx);
    wait_for("the sidebar shows the ignored file", &mut cx, |cx| {
        entries(&window, cx) == [".gitignore", "debug.log"]
    });
}

/// The screenshot window has the light theme. The sidebar is its left 260 pixels under the
/// toolbar, which is the top 40 pixels.
mod screenshots {
    use super::*;
    use crate::colors::Theme;

    const SIDEBAR: Range<f32> = 4.0..258.0;
    const GRID: Range<f32> = 266.0..714.0;
    const HEIGHT: Range<f32> = 44.0..354.0;

    /// A 16 by 16 PNG in magenta.
    const MAGENTA_PNG: [u8; 79] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 16, 0, 0, 0, 16, 8,
        2, 0, 0, 0, 144, 145, 104, 54, 0, 0, 0, 22, 73, 68, 65, 84, 120, 218, 99, 248, 207, 240,
        159, 36, 196, 48, 170, 97, 84, 195, 240, 213, 0, 0, 32, 211, 254, 16, 21, 69, 130, 143, 0,
        0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    fn has_changes(this: &RutaWindow, cx: &App) -> bool {
        this.sidebar(cx).changed_files() > 0
    }

    fn has_preview(this: &RutaWindow, cx: &App) -> bool {
        this.preview()
            .is_some_and(|view| view.read(cx).preview().is_some())
    }

    #[test]
    fn the_toolbar_has_only_the_two_labels_above_the_sidebar() {
        let repo = testing::repo("shot-heading", &[("a.txt", "a\n")]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar finds the root", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        let image = screenshot(&mut cx, window);
        dump(&image, "sidebar-heading");
        let theme = Theme::light();
        // "Files" and "Changes 0" end before x = 220 on macOS, where they start right of the
        // system's three buttons, and earlier on Linux. The folder starts right of the sidebar.
        let right_end = 225.0..255.0;
        let toolbar = 4.0..36.0;
        let not_background = |pixel| pixel != theme.window_background;
        assert!(!area_has(
            &image,
            right_end,
            toolbar.clone(),
            not_background
        ));
        // The current label has the text color.
        assert!(area_has(&image, 10.0..200.0, toolbar, is(theme.foreground)));
    }

    #[test]
    fn the_sidebar_shows_the_changes_and_the_selection() {
        let repo = testing::repo("shot-sidebar", &[("src/main.rs", "fn main() {}\n")]);
        write(&repo, "src/main.rs", "fn main() {\n    run();\n}\n");
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the change", &mut cx, window, has_changes);
        let theme = Theme::light();
        let before = screenshot(&mut cx, window);
        dump(&before, "sidebar");
        // The sidebar has no background of its own.
        assert!(!area_has(
            &before,
            SIDEBAR,
            HEIGHT,
            is(theme.terminal_background)
        ));
        // The file tree shows no line counts.
        assert!(!area_has(&before, SIDEBAR, HEIGHT, is(theme.ansi[2])));

        dispatch(&mut cx, window, ShowChangesList);
        let after = screenshot(&mut cx, window);
        dump(&after, "sidebar-changes");
        // With the keyboard in the sidebar, the selected entry has the background of the
        // focused terminal.
        assert!(area_has(
            &after,
            SIDEBAR,
            HEIGHT,
            is(theme.terminal_background)
        ));
        // The change is the entry under the "Unstaged" heading. Its background reaches its left
        // edge between its corners, so no line is drawn around it.
        assert!(area_is(
            &after,
            6.0..8.0,
            73.0..85.0,
            theme.terminal_background
        ));
        assert!(!area_has(&after, SIDEBAR, HEIGHT, is(theme.accent)));
        // "+2" in the changes list.
        assert!(area_has(&after, SIDEBAR, HEIGHT, is(theme.ansi[2])));
    }

    #[test]
    fn the_minimized_bar_is_in_the_toolbar_and_the_grid_reaches_the_bottom() {
        let repo = testing::repo("shot-sidebar-bar", &[("a.txt", "a\n")]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        let theme = Theme::light();
        let bottom = 340.0..352.0;
        let bar = 620.0..712.0;
        let toolbar = 4.0..36.0;
        let before = screenshot(&mut cx, window);
        // The last key of the "Commands" label has the text color too, so the test counts the
        // pixels of that color.
        let commands_label = count(&before, bar.clone(), toolbar.clone(), is(theme.foreground));

        dispatch(&mut cx, window, NewTerminal);
        dispatch(&mut cx, window, MinimizeTerminal);
        let after = screenshot(&mut cx, window);
        dump(&after, "sidebar-and-bar");
        // The entry's title is at the right end of the toolbar.
        assert!(count(&after, bar, toolbar, is(theme.foreground)) > commands_label);
        // The focused terminal still reaches the bottom of the window, and the sidebar under
        // it has no background.
        assert!(area_has(
            &after,
            GRID,
            bottom.clone(),
            is(theme.terminal_background)
        ));
        assert!(!area_has(
            &after,
            SIDEBAR,
            bottom,
            is(theme.terminal_background)
        ));
    }

    #[test]
    fn the_diff_of_a_change_shows_on_the_sheet() {
        let repo = testing::repo("shot-diff", &[("a.rs", "fn a() {}\n")]);
        write(&repo, "a.rs", "fn a() {}\nfn b() {}\n");
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the change", &mut cx, window, has_changes);
        let before = screenshot(&mut cx, window);
        dispatch(&mut cx, window, ShowChangesList);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the diff loads", &mut cx, window, has_preview);
        let after = screenshot(&mut cx, window);
        dump(&after, "sidebar-diff");
        // The light green background of the added line.
        let added_line = |pixel: Rgb| {
            let (r, g, b) = (i32::from(pixel.r), i32::from(pixel.g), i32::from(pixel.b));
            r > 200 && g > r + 10 && g > b + 5
        };
        // A band across the sheet, not a few stray pixels.
        let band = 300. * 15. * SCALE * SCALE;
        assert!(count(&before, GRID, HEIGHT, added_line) < band as usize);
        assert!(count(&after, GRID, HEIGHT, added_line) > band as usize);
    }

    #[test]
    fn no_line_is_drawn_in_the_preview_of_a_diff() {
        let repo = testing::repo("shot-diff-lines", &[("a.rs", "fn a() {}\n")]);
        write(&repo, "a.rs", "fn a() {}\nfn b() {}\n");
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the change", &mut cx, window, has_changes);
        dispatch(&mut cx, window, ShowChangesList);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the diff loads", &mut cx, window, has_preview);
        let image = screenshot(&mut cx, window);
        let background = Theme::light().terminal_background;
        // The sheet spans x = 288 to 689 and y = 68 to 329, and its row with the file's name
        // ends at y = 112. The strip along its left edge, between its corners, has only its
        // background, so no line runs around the sheet or under that row.
        assert!(area_is(&image, 288.0..295.0, 80.0..317.0, background));
        // The diff starts 12 pixels inside the sheet, and ends where the row of actions starts,
        // at y = 281. Under its two lines of code the background runs from the sheet's edge
        // into the diff, so GPUI Kit draws no line around the diff.
        assert!(area_is(&image, 288.0..305.0, 250.0..280.0, background));
    }

    #[test]
    fn no_line_is_drawn_in_the_preview_of_a_text_file() {
        let repo = testing::repo("shot-text-lines", &[("a.rs", "fn a() {}\n")]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, ShowFileTree);
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the file loads", &mut cx, window, has_preview);
        let image = screenshot(&mut cx, window);
        dump(&image, "sidebar-text");
        let background = Theme::light().terminal_background;
        // The editor starts 12 pixels inside the sheet, which starts at x = 288, and ends where
        // the row of actions starts, at y = 281. Under its one line of code the background
        // runs from the sheet's edge into the editor, so GPUI Kit draws no line around the
        // editor.
        assert!(area_is(&image, 288.0..305.0, 250.0..280.0, background));
    }

    #[test]
    fn an_image_file_is_shown_over_the_grid() {
        let repo = testing::repo("shot-image", &[]);
        testing::write_bytes(&repo, "dot.png", &MAGENTA_PNG);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the image", &mut cx, window, has_changes);
        dispatch(&mut cx, window, ShowChangesList);
        // The untracked image is the first change.
        dispatch(&mut cx, window, OpenEntry);
        wait_until("the image loads", &mut cx, window, has_preview);
        let magenta = Rgb {
            r: 255,
            g: 0,
            b: 255,
        };
        // The image decodes in the background.
        let mut image = screenshot(&mut cx, window);
        testing::wait_for("a magenta pixel over the grid", || {
            cx.run_until_parked();
            image = screenshot(&mut cx, window);
            area_has(&image, GRID, HEIGHT, is(magenta))
        });
        dump(&image, "sidebar-image");
        // The small image shows at its own size in the middle of the sheet, so it stays clear
        // of the sheet's left edge and of the bottom of the window.
        let left_edge = GRID.start..GRID.start + 34.;
        assert!(!area_has(&image, left_edge, HEIGHT, is(magenta)));
        assert!(!area_has(&image, GRID, 346.0..360.0, is(magenta)));
    }
}

/// The file selected in the file search, or `None` while it is closed or nothing matches.
fn search_selection(
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) -> Option<String> {
    window
        .read_with(cx, |this, cx| {
            let view = this.file_search()?;
            let selected = view.read(cx).search().selected()?;
            Some(selected.display().to_string())
        })
        .unwrap()
}

#[gpui::test]
fn cmd_p_finds_a_file_by_letters_of_its_path_with_the_sidebar_hidden(cx: &mut TestAppContext) {
    let repo = testing::repo(
        "files-search",
        &[
            ("src/grid/module.rs", "fn grid() {}\n"),
            ("src/grid.rs", ""),
        ],
    );
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar follows the repo", &mut cx, |cx| {
        root(&window, cx) == Some(repo.clone())
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-b cmd-p"));
    cx.simulate_input("grimod");
    wait_for("the search selects the file", &mut cx, |cx| {
        search_selection(&window, cx).as_deref() == Some("src/grid/module.rs")
    });
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for(
        "the preview shows the file",
        &mut cx,
        |cx| matches!(preview(&window, cx), Some(Preview::Text { text, .. }) if text == "fn grid() {}\n"),
    );
    assert!(
        window
            .read_with(&cx, |this, _| this.file_search().is_none())
            .unwrap()
    );
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert_eq!(preview(&window, &mut cx), None);
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn esc_closes_the_file_search_and_a_preview_from_it_with_the_sidebar_shown(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("files-search-escape", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar follows the repo", &mut cx, |cx| {
        root(&window, cx) == Some(repo.clone())
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the search finds the file", &mut cx, |cx| {
        search_selection(&window, cx).as_deref() == Some("a.txt")
    });
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(
        window
            .read_with(&cx, |this, _| this.file_search().is_none())
            .unwrap()
    );
    assert!(terminal_has_keyboard(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the search finds the file again", &mut cx, |cx| {
        search_selection(&window, cx).as_deref() == Some("a.txt")
    });
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the preview shows the file", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert_eq!(preview(&window, &mut cx), None);
    assert!(terminal_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn esc_closes_a_palette_over_the_preview_and_the_keyboard_returns_to_the_preview(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("files-palette-over-preview", &[("a.txt", "a\n")]);
    let (window, mut cx) = open(&repo, cx);
    wait_for("the sidebar follows the repo", &mut cx, |cx| {
        root(&window, cx) == Some(repo.clone())
    });
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    wait_for("the search finds the file", &mut cx, |cx| {
        search_selection(&window, cx).as_deref() == Some("a.txt")
    });
    cx.simulate_keystrokes(&crate::test_keys("enter"));
    wait_for("the preview shows the file", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    assert!(preview_has_keyboard(&window, &mut cx));
    cx.dispatch_action(CommandPalette);
    assert!(palette_is_open(&window, &mut cx));
    cx.simulate_keystrokes(&crate::test_keys("escape"));
    assert!(!palette_is_open(&window, &mut cx));
    assert!(preview(&window, &mut cx).is_some());
    assert!(preview_has_keyboard(&window, &mut cx));
}
