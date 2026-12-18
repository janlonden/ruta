//! Tests of the headings and entries that the sidebar shows.

use super::*;
use crate::git::{Area, Change};
use crate::sidebar::tests::{change, file, filled, folder, location, sidebar, status_with_changes};
use crate::sidebar::{SidebarState, View};

fn headings(lines: &[Line]) -> Vec<&'static str> {
    lines
        .iter()
        .filter_map(|line| match line {
            Line::Heading(heading) => Some(*heading),
            Line::Entry { .. } => None,
        })
        .collect()
}

/// The mark of an entry as one character: a change's status letter, an arrow for a folder and
/// a space for a file.
fn mark_text(mark: &EntryMark) -> &str {
    match mark {
        EntryMark::Status(status) => status,
        EntryMark::Folder { open: true } => "▾",
        EntryMark::Folder { open: false } => "▸",
        EntryMark::File => " ",
    }
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| match line {
            Line::Heading(heading) => format!("# {heading}"),
            Line::Entry { shown, .. } => format!("{} {}", mark_text(&shown.mark), shown.text),
        })
        .collect()
}

#[test]
fn the_changes_list_has_a_heading_above_each_area() {
    let sidebar = filled(
        vec![
            change(Area::Staged, "a.rs"),
            change(Area::Unstaged, "b.rs"),
            change(Area::Unstaged, "c.rs"),
            change(Area::Untracked, "d.rs"),
        ],
        vec![],
    )
    .switch_to(View::ChangesList);
    let lines = sidebar.lines();
    assert_eq!(headings(lines), ["Staged", "Unstaged", "Untracked"]);
    assert_eq!(
        texts(lines),
        [
            "# Staged",
            "M a.rs",
            "# Unstaged",
            "M b.rs",
            "M c.rs",
            "# Untracked",
            "M d.rs"
        ]
    );
}

#[test]
fn a_renamed_change_shows_both_paths_and_its_line_counts() {
    let renamed = Change {
        from: Some("old.rs".into()),
        status: 'R',
        ..change(Area::Staged, "new.rs")
    };
    let sidebar = filled(vec![renamed], vec![]).switch_to(View::ChangesList);
    let Line::Entry { shown, .. } = &sidebar.lines()[1] else {
        panic!("no entry under the heading");
    };
    assert_eq!(&*shown.text, "old.rs → new.rs");
    assert_eq!(&*shown.name, "new.rs");
    assert_eq!(shown.folder_and_old_path.as_deref(), Some("← old.rs"));
    assert_eq!(shown.mark, EntryMark::Status("R".into()));
    let counts = shown.lines.as_ref().expect("a change has line counts");
    assert_eq!((&*counts.added, &*counts.removed), ("+1", "−0"));
}

#[test]
fn a_change_shows_its_file_name_first_and_its_folder_after_it() {
    let deep = "a/very/deep/folder/file.txt";
    let renamed = Change {
        from: Some("old/name.txt".into()),
        status: 'R',
        ..change(Area::Unstaged, "src/new.txt")
    };
    let sidebar =
        filled(vec![change(Area::Unstaged, deep), renamed], vec![]).switch_to(View::ChangesList);
    let parts: Vec<(&str, Option<&str>)> = sidebar
        .lines()
        .iter()
        .filter_map(|line| match line {
            Line::Heading(_) => None,
            Line::Entry { shown, .. } => Some((&*shown.name, shown.folder_and_old_path.as_deref())),
        })
        .collect();
    assert_eq!(
        parts,
        [
            ("file.txt", Some("a/very/deep/folder")),
            ("new.txt", Some("src ← old/name.txt")),
        ]
    );
}

#[test]
fn a_change_at_the_root_and_a_file_of_the_tree_have_no_folder() {
    let sidebar = filled(
        vec![change(Area::Unstaged, "a.rs")],
        vec![folder("src", 0), file("b.rs", 0)],
    );
    let parts = |sidebar: &Sidebar| -> Vec<(String, Option<String>)> {
        sidebar
            .lines()
            .iter()
            .filter_map(|line| match line {
                Line::Heading(_) => None,
                Line::Entry { shown, .. } => Some((
                    shown.name.to_string(),
                    shown.folder_and_old_path.as_deref().map(str::to_owned),
                )),
            })
            .collect()
    };
    assert_eq!(
        parts(&sidebar),
        [("src".into(), None), ("b.rs".into(), None)]
    );
    let changes = sidebar.switch_to(View::ChangesList);
    assert_eq!(parts(&changes), [("a.rs".into(), None)]);
}

#[test]
fn the_file_tree_shows_names_with_a_chevron_on_folders_and_no_headings() {
    let files = vec![folder("src", 0), file("src/main.rs", 1), file("a.rs", 0)];
    let (sidebar, _) = filled(vec![], files.clone()).select_at(0).right();
    let sidebar = sidebar.set_contents(&location("/repo"), status_with_changes(vec![]), files);
    let lines = sidebar.lines();
    assert_eq!(headings(lines), Vec::<&str>::new());
    assert_eq!(texts(lines), ["▾ src", "  main.rs", "  a.rs"]);
    let Line::Entry { shown, .. } = &lines[1] else {
        panic!("not an entry");
    };
    assert_eq!(shown.depth, 1);
    assert_eq!(shown.mark, EntryMark::File);
}

#[test]
fn an_open_folder_points_down_and_an_ignored_file_is_dim() {
    let ignored = crate::file_tree::Entry {
        ignored: true,
        ..file("target", 0)
    };
    let (sidebar, _) = filled(vec![], vec![folder("src", 0), ignored])
        .select_at(0)
        .right();
    let lines = sidebar.lines();
    let Line::Entry { shown: src, .. } = &lines[0] else {
        panic!("not an entry");
    };
    assert_eq!(src.mark, EntryMark::Folder { open: true });
    let Line::Entry { shown: target, .. } = &lines[1] else {
        panic!("not an entry");
    };
    assert!(target.dim);
}

#[test]
fn the_line_of_the_selected_entry_counts_the_headings_above_it() {
    let sidebar = sidebar()
        .switch_to(View::ChangesList)
        .select_next()
        .select_next();
    assert_eq!(sidebar.selected(), Some(1));
    assert_eq!(
        sidebar.selected_line().map(|selected| selected.line),
        Some(3)
    );
    assert!(matches!(sidebar.lines()[3], Line::Entry { index: 1, .. }));
}

#[test]
fn the_lines_follow_a_listing_an_opened_or_closed_folder_the_view_and_a_new_root() {
    let sidebar = filled(vec![], vec![folder("src", 0), file("a.rs", 0)]);
    assert_eq!(texts(sidebar.lines()), ["▸ src", "  a.rs"]);
    let (sidebar, _) = sidebar.select_at(0).right();
    assert_eq!(texts(sidebar.lines()), ["▾ src", "  a.rs"]);
    let sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![change(Area::Staged, "a.rs")]),
        vec![folder("src", 0), file("src/main.rs", 1), file("a.rs", 0)],
    );
    assert_eq!(texts(sidebar.lines()), ["▾ src", "  main.rs", "  a.rs"]);
    let (sidebar, _) = sidebar.left();
    assert_eq!(texts(sidebar.lines()), ["▸ src", "  a.rs"]);
    let sidebar = sidebar.switch_to(View::ChangesList);
    assert_eq!(texts(sidebar.lines()), ["# Staged", "M a.rs"]);
    let sidebar = sidebar.set_state(SidebarState {
        shown: false,
        view: View::FileTree,
    });
    assert_eq!(texts(sidebar.lines()), ["▸ src", "  a.rs"]);
    let (sidebar, _) = sidebar.follow(location("/other"));
    assert!(sidebar.lines().is_empty());
}

#[test]
fn nothing_selected_has_no_line() {
    assert_eq!(sidebar().selected_line(), None);
}

#[test]
fn the_list_scrolls_only_when_the_selection_moves_to_another_line_or_view() {
    let at = |view, line| Some(SelectedLine { view, line });
    let scroll = SelectedLine::scroll_target;
    assert_eq!(scroll(None, at(View::FileTree, 4)), Some(4));
    assert_eq!(
        scroll(at(View::FileTree, 4), at(View::FileTree, 5)),
        Some(5)
    );
    assert_eq!(
        scroll(at(View::FileTree, 4), at(View::ChangesList, 4)),
        Some(4)
    );
    // A relist that leaves the selected entry on its line keeps the scroll of the wheel.
    assert_eq!(scroll(at(View::FileTree, 4), at(View::FileTree, 4)), None);
    assert_eq!(scroll(at(View::FileTree, 4), None), None);
    assert_eq!(scroll(None, None), None);
}

#[test]
fn a_new_file_above_the_selected_entry_moves_its_line() {
    let sidebar = filled(vec![], vec![file("b.rs", 0), file("c.rs", 0)]).select_at(1);
    let before = sidebar.selected_line();
    let sidebar = sidebar.set_contents(
        &location("/repo"),
        status_with_changes(vec![]),
        vec![file("a.rs", 0), file("b.rs", 0), file("c.rs", 0)],
    );
    assert_eq!(
        SelectedLine::scroll_target(before, sidebar.selected_line()),
        Some(2)
    );
}
