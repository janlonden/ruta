//! Tests of the sidebar's views, selection, keys and typed letters. The builders here are
//! `pub(crate)` for the tests of `sidebar/lines.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::*;
use crate::command::Platform;
use crate::git::{Area, Change, Location, RepoStatus};

/// The location of a repo whose root is `root`.
pub(crate) fn location(root: &str) -> Location {
    Location {
        root: root.into(),
        git_dir: Some(PathBuf::from(root).join(".git")),
    }
}

/// A modified file at `path` in `area`.
pub(crate) fn change(area: Area, path: &str) -> Change {
    Change {
        area,
        path: path.into(),
        status: 'M',
        from: None,
        lines: Some((1, 0)),
    }
}

/// What git says about a repo with `changes` and no branch.
pub(crate) fn status_with_changes(changes: Vec<Change>) -> RepoStatus {
    RepoStatus {
        branch: None,
        changes,
    }
}

/// A folder of the file tree.
pub(crate) fn folder(path: &str, depth: usize) -> file_tree::Entry {
    file_tree::Entry {
        path: path.into(),
        depth,
        is_folder: true,
        ignored: false,
    }
}

/// A file of the file tree.
pub(crate) fn file(path: &str, depth: usize) -> file_tree::Entry {
    file_tree::Entry {
        path: path.into(),
        depth,
        is_folder: false,
        ignored: false,
    }
}

/// A sidebar on `/repo` with two changes and the root of a tree, followed and filled.
pub(crate) fn sidebar() -> Sidebar {
    filled(
        vec![change(Area::Staged, "a.rs"), change(Area::Unstaged, "b.rs")],
        vec![folder("src", 0), file("a.rs", 0), file("b.rs", 0)],
    )
}

fn describe(entry: &Entry) -> String {
    match entry {
        Entry::Change(change) => format!("change {:?} {}", change.area, change.path.display()),
        Entry::File { file, .. } => format!("file {}", file.path.display()),
    }
}

/// The entries of the current view, as `change <area> <path>` or `file <path>`.
fn entries(sidebar: &Sidebar) -> Vec<String> {
    sidebar.entries().iter().map(describe).collect()
}

/// The selected entry of the current view.
fn selected(sidebar: &Sidebar) -> Option<String> {
    sidebar.entries().get(sidebar.selected()?).map(describe)
}

#[test]
fn the_file_tree_is_shown_first_and_the_changes_list_is_the_other_view() {
    let mut sidebar = sidebar();
    assert_eq!(sidebar.view(), View::FileTree);
    assert_eq!(entries(&sidebar), ["file src", "file a.rs", "file b.rs"]);
    sidebar = sidebar.switch_to(View::ChangesList);
    assert_eq!(sidebar.view(), View::ChangesList);
    assert_eq!(
        entries(&sidebar),
        ["change Staged a.rs", "change Unstaged b.rs"]
    );
}

#[test]
fn the_keyboard_starts_on_the_first_entry_and_stops_at_the_ends() {
    let mut sidebar = sidebar();
    assert_eq!(sidebar.selected(), None);
    sidebar = sidebar.select_first_if_none();
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    sidebar = sidebar.select_previous();
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    for _ in 0..10 {
        sidebar = sidebar.select_next();
    }
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
}

#[test]
fn an_entry_of_the_current_view_has_its_path_under_the_root() {
    let sidebar = sidebar();
    assert_eq!(sidebar.path_of(0), Some(PathBuf::from("/repo/src")));
    assert_eq!(sidebar.path_of(2), Some(PathBuf::from("/repo/b.rs")));
    assert_eq!(sidebar.path_of(3), None);
    let changes = sidebar.switch_to(View::ChangesList);
    assert_eq!(changes.path_of(1), Some(PathBuf::from("/repo/b.rs")));
}

#[test]
fn a_dragged_entry_has_its_path_only_while_its_lines_are_the_ones_shown() {
    let sidebar = sidebar();
    let lines = Rc::clone(sidebar.lines());
    assert_eq!(
        sidebar.dragged_path(&lines, 2),
        Some(PathBuf::from("/repo/b.rs"))
    );
    let relisted = sidebar.clone().set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![file("a.rs", 0), file("b.rs", 0)],
    );
    assert_eq!(relisted.dragged_path(&lines, 2), None);
    let switched = sidebar.switch_to(View::ChangesList);
    assert_eq!(switched.dragged_path(&lines, 2), None);
}

#[test]
fn enter_on_a_change_opens_its_diff_and_on_a_file_its_preview() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    sidebar = sidebar.select_next();
    let effect;
    (sidebar, effect) = sidebar.confirm();
    assert_eq!(effect, Effect::Open(Target::File("/repo/a.rs".into())));
    assert_eq!(sidebar.selected_path(), Some(PathBuf::from("/repo/a.rs")));
    sidebar = sidebar.switch_to(View::ChangesList);
    sidebar = sidebar.select_first_if_none();
    sidebar = sidebar.select_next();
    let effect;
    (sidebar, effect) = sidebar.confirm();
    assert_eq!(
        effect,
        Effect::Open(Target::Change(change(Area::Unstaged, "b.rs")))
    );
    assert_eq!(sidebar.selected_path(), Some(PathBuf::from("/repo/b.rs")));
}

#[test]
fn right_opens_a_folder_and_then_moves_into_it() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    let effect;
    (sidebar, effect) = sidebar.right();
    assert_eq!(effect, Effect::Relist);
    assert!(sidebar.expanded().contains(&PathBuf::from("src")));
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![folder("src", 0), file("src/main.rs", 1), file("a.rs", 0)],
    );
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    let effect;
    (sidebar, effect) = sidebar.right();
    assert_eq!(effect, Effect::None);
    assert_eq!(selected(&sidebar).as_deref(), Some("file src/main.rs"));
}

#[test]
fn left_moves_to_the_parent_folder_and_then_closes_it() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    (sidebar, _) = sidebar.right();
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![folder("src", 0), file("src/main.rs", 1), file("a.rs", 0)],
    );
    sidebar = sidebar.select_next();
    assert_eq!(selected(&sidebar).as_deref(), Some("file src/main.rs"));
    let effect;
    (sidebar, effect) = sidebar.left();
    assert_eq!(effect, Effect::None);
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    let effect;
    (sidebar, effect) = sidebar.left();
    assert_eq!(effect, Effect::None);
    assert!(sidebar.expanded().is_empty());
    assert_eq!(entries(&sidebar), ["file src", "file a.rs"]);
}

#[test]
fn closing_all_folders_leaves_the_root_entries_and_selects_the_top_folder_that_held_the_selection()
{
    let files = vec![
        folder("src", 0),
        folder("src/window", 1),
        file("src/window/tests.rs", 2),
        file("a.rs", 0),
    ];
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    (sidebar, _) = sidebar.right();
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        files.clone(),
    );
    sidebar = sidebar.select_next();
    (sidebar, _) = sidebar.right();
    sidebar = sidebar.set_contents(&location("/repo"), status_with_changes(vec![]), files);
    sidebar = sidebar.select_next();
    assert_eq!(
        selected(&sidebar).as_deref(),
        Some("file src/window/tests.rs")
    );

    sidebar = sidebar.close_all_folders();
    assert!(sidebar.expanded().is_empty());
    assert_eq!(entries(&sidebar), ["file src", "file a.rs"]);
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
}

#[test]
fn enter_on_a_folder_opens_or_closes_it() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    let effect;
    (sidebar, effect) = sidebar.confirm();
    assert_eq!(effect, Effect::Relist);
    assert!(!sidebar.expanded().is_empty());
    let effect;
    (sidebar, effect) = sidebar.confirm();
    assert_eq!(effect, Effect::None);
    assert!(sidebar.expanded().is_empty());
}

#[test]
fn new_contents_keep_the_selected_entry_where_it_moved() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    sidebar = sidebar.select_next();
    sidebar = sidebar.select_next();
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![change(Area::Unstaged, "b.rs")]),
        vec![
            folder("src", 0),
            file("0.rs", 0),
            file("a.rs", 0),
            file("b.rs", 0),
        ],
    );
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
}

#[test]
fn a_selected_entry_that_went_away_leaves_the_selection_near_its_place() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    sidebar = sidebar.select_next();
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![folder("src", 0)],
    );
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    sidebar = sidebar.set_contents(&location("/repo"), status_with_changes(vec![]), vec![]);
    assert_eq!(sidebar.selected(), None);
}

#[test]
fn contents_listed_for_another_root_are_dropped() {
    let mut sidebar = sidebar();
    (sidebar, _) = sidebar.follow(location("/other"));
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![change(Area::Staged, "a.rs")]),
        vec![file("a.rs", 0)],
    );
    assert_eq!(entries(&sidebar), Vec::<String>::new());
}

#[test]
fn following_another_root_closes_the_folders_and_clears_the_selection() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    (sidebar, _) = sidebar.right();
    let mut moved;
    (sidebar, moved) = sidebar.follow(location("/repo"));
    assert!(!moved);
    (sidebar, moved) = sidebar.follow(location("/other"));
    assert!(moved);
    assert!(sidebar.expanded().is_empty());
    assert_eq!(sidebar.selected(), None);
}

#[test]
fn entries_inside_a_folder_closed_while_listing_are_left_out() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    (sidebar, _) = sidebar.right();
    (sidebar, _) = sidebar.left();
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![folder("src", 0), file("src/main.rs", 1), file("a.rs", 0)],
    );
    assert_eq!(entries(&sidebar), ["file src", "file a.rs"]);
}

#[test]
fn showing_ignored_files_lists_the_tree_again() {
    let mut sidebar = sidebar();
    assert!(!sidebar.show_ignored());
    let effect;
    (sidebar, effect) = sidebar.toggle_ignored();
    assert_eq!(effect, Effect::Relist);
    assert!(sidebar.show_ignored());
}

/// A sidebar on `/repo` with the given changes and tree.
pub(crate) fn filled(changes: Vec<Change>, files: Vec<file_tree::Entry>) -> Sidebar {
    let (sidebar, _) = Sidebar::default().follow(location("/repo"));
    sidebar.set_contents(&location("/repo"), status_with_changes(changes), files)
}

#[test]
fn typed_letters_select_the_next_entry_whose_name_starts_with_them() {
    let mut sidebar = filled(
        vec![],
        vec![
            folder("docs", 0),
            file("Rakefile", 0),
            file("README.md", 0),
            file("rebar.rs", 0),
        ],
    );
    let start = Instant::now();
    sidebar = sidebar.type_text("r", start);
    assert_eq!(selected(&sidebar).as_deref(), Some("file Rakefile"));
    sidebar = sidebar.type_text("e", start + Duration::from_millis(300));
    assert_eq!(selected(&sidebar).as_deref(), Some("file README.md"));
    sidebar = sidebar.type_text("a", start + Duration::from_millis(600));
    assert_eq!(selected(&sidebar).as_deref(), Some("file README.md"));
    // A pause starts the text over, and the search starts after the selected entry.
    sidebar = sidebar.type_text("r", start + Duration::from_millis(1600));
    assert_eq!(selected(&sidebar).as_deref(), Some("file rebar.rs"));
    sidebar = sidebar.type_text("r", start + Duration::from_millis(2600));
    assert_eq!(selected(&sidebar).as_deref(), Some("file Rakefile"));
    // Text that no name starts with keeps the selection.
    sidebar = sidebar.type_text("x", start + Duration::from_millis(3600));
    assert_eq!(selected(&sidebar).as_deref(), Some("file Rakefile"));
    assert_eq!(sidebar.entries().len(), 4);
}

#[test]
fn typed_letters_in_the_changes_list_match_the_file_name_without_its_folder() {
    let mut sidebar = filled(
        vec![
            change(Area::Staged, "main/a.rs"),
            change(Area::Unstaged, "src/main.rs"),
        ],
        vec![],
    );
    sidebar = sidebar.switch_to(View::ChangesList);
    sidebar = sidebar.type_text("m", Instant::now());
    assert_eq!(
        selected(&sidebar).as_deref(),
        Some("change Unstaged src/main.rs")
    );
}

#[test]
fn a_file_with_staged_and_unstaged_changes_counts_once() {
    let sidebar = filled(
        vec![
            change(Area::Staged, "a.rs"),
            change(Area::Unstaged, "a.rs"),
            change(Area::Untracked, "b.rs"),
        ],
        vec![],
    );
    assert_eq!(sidebar.changed_files(), 2);
}

#[test]
fn the_label_of_the_changes_list_counts_the_changed_files() {
    assert_eq!(
        &**Sidebar::default().changes_label(),
        SHORTEST_CHANGES_LABEL
    );
    let sidebar = filled(
        vec![
            change(Area::Staged, "a.rs"),
            change(Area::Unstaged, "a.rs"),
            change(Area::Untracked, "b.rs"),
        ],
        vec![],
    );
    assert_eq!(&**sidebar.changes_label(), "Changes 2");
}

#[test]
fn the_state_to_save_is_whether_the_sidebar_is_shown_and_its_view() {
    let mut sidebar = sidebar();
    assert_eq!(
        sidebar.state(),
        SidebarState {
            shown: true,
            view: View::FileTree
        }
    );
    sidebar = sidebar.set_shown(false);
    sidebar = sidebar.switch_to(View::ChangesList);
    let saved = sidebar.state();
    let restored = Sidebar::default().set_state(saved);
    assert_eq!(restored.state(), saved);
    assert!(!restored.state().shown);
    assert_eq!(restored.view(), View::ChangesList);
}

#[test]
fn each_view_keeps_its_own_selection() {
    let mut sidebar = sidebar();
    sidebar = sidebar.select_first_if_none();
    sidebar = sidebar.select_next();
    sidebar = sidebar.select_next();
    sidebar = sidebar.switch_to(View::ChangesList);
    assert_eq!(sidebar.selected(), None);
    sidebar = sidebar.select_first_if_none();
    assert_eq!(selected(&sidebar).as_deref(), Some("change Staged a.rs"));
    sidebar = sidebar.switch_to(View::FileTree);
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
    sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![
            change(Area::Unstaged, "0.rs"),
            change(Area::Staged, "a.rs"),
        ]),
        vec![file("a.rs", 0), file("b.rs", 0)],
    );
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
    sidebar = sidebar.switch_to(View::ChangesList);
    assert_eq!(selected(&sidebar).as_deref(), Some("change Staged a.rs"));
}

#[cfg(windows)]
#[test]
fn on_windows_the_toolbar_writes_the_home_folder_as_a_tilde_with_a_backslash() {
    let home = Path::new(r"C:\Users\jan");
    let label = |folder| folder_label(Path::new(folder), home, Platform::Windows);
    assert_eq!(label(r"C:\Users\jan"), "~");
    assert_eq!(label(r"C:\Users\jan\code\ruta"), r"~\code\ruta");
    assert_eq!(label(r"D:\work"), r"D:\work");
}

#[test]
fn on_windows_a_backslash_follows_the_tilde_of_the_home_folder() {
    let home = Path::new("/Users/jan");
    assert_eq!(
        folder_label(Path::new("/Users/jan/code"), home, Platform::Windows),
        r"~\code"
    );
}

#[test]
fn the_toolbar_writes_the_home_folder_as_a_tilde() {
    let home = Path::new("/Users/jan");
    for platform in [Platform::MacOs, Platform::Linux] {
        let label = |folder| folder_label(Path::new(folder), home, platform);
        assert_eq!(label("/Users/jan"), "~");
        assert_eq!(label("/Users/jan/code/ruta"), "~/code/ruta");
        assert_eq!(label("/tmp"), "/tmp");
    }
}

#[test]
fn a_right_press_selects_the_entry_and_asks_for_its_menu() {
    let at = Position { x: 20., y: 70. };
    let (sidebar, effect) = sidebar().press(2, Press::Right { at });
    assert_eq!(selected(&sidebar).as_deref(), Some("file b.rs"));
    assert_eq!(effect, Effect::Menu(at));
}

#[test]
fn a_click_on_a_file_selects_it_and_names_it_for_an_open_preview() {
    let press = Press::Left {
        on_arrow: false,
        clicks: 1,
    };
    let (sidebar, effect) = sidebar().press(1, press);
    assert_eq!(selected(&sidebar).as_deref(), Some("file a.rs"));
    assert_eq!(effect, Effect::Clicked(Target::File("/repo/a.rs".into())));
}

#[test]
fn a_click_on_a_folder_name_only_selects_it() {
    let press = Press::Left {
        on_arrow: false,
        clicks: 1,
    };
    let (sidebar, effect) = sidebar().select_at(2).press(0, press);
    assert_eq!(selected(&sidebar).as_deref(), Some("file src"));
    assert_eq!(effect, Effect::None);
}

#[test]
fn a_click_on_a_folder_arrow_or_a_double_click_does_what_enter_does() {
    let arrow = Press::Left {
        on_arrow: true,
        clicks: 1,
    };
    let (_, effect) = sidebar().press(0, arrow);
    assert_eq!(effect, Effect::Relist);
    let double = Press::Left {
        on_arrow: false,
        clicks: 2,
    };
    let (_, effect) = sidebar().press(1, double);
    assert_eq!(effect, Effect::Open(Target::File("/repo/a.rs".into())));
}

#[test]
fn the_branch_comes_with_the_listing_of_the_root_and_goes_when_the_root_changes() {
    let (sidebar, _) = Sidebar::default().follow(location("/repo"));
    assert_eq!(sidebar.branch(), None);
    let on_main = RepoStatus {
        branch: Some("main".into()),
        changes: vec![],
    };
    let sidebar = sidebar.set_contents(&location("/other"), on_main.clone(), vec![]);
    assert_eq!(sidebar.branch(), None);
    let sidebar = sidebar.set_contents(&location("/repo"), on_main, vec![]);
    assert_eq!(sidebar.branch().map(AsRef::as_ref), Some("main"));
    let (sidebar, _) = sidebar.follow(location("/other"));
    assert_eq!(sidebar.branch(), None);
}

#[test]
fn a_root_that_cant_be_watched_keeps_its_entries_and_says_why() {
    let sidebar = sidebar().not_watched("The inotify limit is reached.");
    assert_eq!(
        sidebar.message().map(AsRef::as_ref),
        Some(
            "Ruta can't watch this folder, so files that change on disk don't show by \
             themselves. The inotify limit is reached."
        )
    );
    assert_eq!(entries(&sidebar).len(), 3);
}

#[test]
fn following_another_root_clears_the_message_that_the_old_root_cant_be_watched() {
    let sidebar = sidebar().not_watched("No watch.");
    let (sidebar, _) = sidebar.follow(location("/repo"));
    assert!(sidebar.message().is_some());
    let (sidebar, _) = sidebar.follow(location("/other"));
    assert_eq!(sidebar.message(), None);
}
