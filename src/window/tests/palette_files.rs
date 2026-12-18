//! The scopes Files and In files of the command palette, and the files that All shows, from
//! `docs/design.md`, sections "Command palette", "Find a file" and "Search in files".

use gpui::TestAppContext;

use super::links::preview_path;
use super::sidebar::root;
use super::*;
use crate::list::List;
use crate::palette::{Row, Scope};
use crate::testing::write;

/// The scope that the open palette shows.
fn scope(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Scope {
    window
        .read_with(cx, |this, cx| {
            this.palette().unwrap().read(cx).palette().scope()
        })
        .unwrap()
}

/// The rows of the open palette in All, Terminals or Commands: a heading as `# Heading`, an
/// entry as its label and a file as its path.
fn rows(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .rows()
                .into_iter()
                .map(|row| match row {
                    Row::Heading(group) => format!("# {}", group.heading()),
                    Row::Entry(entry) => entry.label.clone(),
                    Row::File(path) => testing::slashed(path),
                    Row::Setting(row) => format!("{row:?}"),
                })
                .collect()
        })
        .unwrap()
}

/// Opens `folder` and waits until the sidebar has found its root, which the searches read.
fn open_at_root(
    folder: &Path,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext) {
    let (window, mut cx) = open(folder, cx);
    wait_for("the sidebar follows the folder", &mut cx, |cx| {
        root(&window, cx).as_deref() == Some(folder)
    });
    (window, cx)
}

#[gpui::test]
fn cmd_p_opens_the_palette_on_files_and_shift_cmd_f_on_in_files(cx: &mut TestAppContext) {
    let repo = testing::repo("palette-files-keys", &[("a.txt", "a\n")]);
    let (window, mut cx) = open_at_root(&repo, cx);

    press("cmd-p", &mut cx);
    assert_eq!(scope(&window, &mut cx), Scope::Files);
    assert!(palette_has_keyboard(&window, &mut cx));
    press("escape", &mut cx);

    press("cmd-shift-f", &mut cx);
    assert_eq!(scope(&window, &mut cx), Scope::InFiles);
    assert!(palette_has_keyboard(&window, &mut cx));
}

#[gpui::test]
fn tab_from_files_reaches_in_files_with_the_query_kept(cx: &mut TestAppContext) {
    let repo = testing::repo("palette-files-tab", &[("a.txt", "one\nneedle\n")]);
    let (window, mut cx) = open_at_root(&repo, cx);

    press("cmd-p", &mut cx);
    cx.simulate_input("needle");
    press("tab", &mut cx);
    assert_eq!(scope(&window, &mut cx), Scope::InFiles);
    wait_for("the search in files finds the line", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.search_in_files(cx)
                    .is_some_and(|search| search.chosen().is_some())
            })
            .unwrap()
    });
    let query = window
        .read_with(&cx, |this, cx| {
            this.palette()
                .unwrap()
                .read(cx)
                .palette()
                .query()
                .to_string()
        })
        .unwrap();
    assert_eq!(query, "needle");
}

#[gpui::test]
fn a_query_in_all_shows_at_most_five_files_after_the_commands(cx: &mut TestAppContext) {
    let repo = testing::repo("palette-files-all", &[]);
    for number in 1..=7 {
        write(&repo, &format!("new{number}.txt"), "\n");
    }
    let (window, mut cx) = open_at_root(&repo, cx);

    press("cmd-shift-p", &mut cx);
    assert!(!rows(&window, &mut cx).contains(&"# Files".to_string()));
    cx.simulate_input("new");
    wait_for("All shows the files", &mut cx, |cx| {
        rows(&window, cx).contains(&"# Files".to_string())
    });
    let shown = rows(&window, &mut cx);
    let commands = shown.iter().position(|row| row == "# Commands").unwrap();
    let files = shown.iter().position(|row| row == "# Files").unwrap();
    assert!(commands < files, "{shown:?}");
    // The settings whose explanation holds the query may follow under their own heading.
    let after = &shown[files + 1..];
    let found = &after[..after
        .iter()
        .position(|row| row.starts_with("# "))
        .unwrap_or(after.len())];
    assert_eq!(found.len(), 5, "{shown:?}");
    assert!(
        found
            .iter()
            .all(|row| (1..=7).any(|number| *row == format!("new{number}.txt"))),
        "{shown:?}"
    );
}

#[gpui::test]
fn enter_on_a_file_in_all_opens_the_preview(cx: &mut TestAppContext) {
    let repo = testing::repo("palette-files-enter", &[("zqx.txt", "zqx\n")]);
    let (window, mut cx) = open_at_root(&repo, cx);

    press("cmd-shift-p", &mut cx);
    cx.simulate_input("zqx");
    wait_for("All shows the file", &mut cx, |cx| {
        rows(&window, cx) == ["# Files", "zqx.txt"]
    });
    press("enter", &mut cx);
    wait_for("the file loads", &mut cx, |cx| {
        preview(&window, cx).is_some()
    });
    assert_eq!(preview_path(&window, &mut cx), Some(repo.join("zqx.txt")));
    assert!(!palette_is_open(&window, &mut cx));
}

#[gpui::test]
fn a_palette_opened_before_the_folder_is_found_says_so_and_then_finds_the_files(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("palette-files-no-folder", &[("main.rs", "fn main() {}\n")]);
    let (window, mut cx) = open_unsettled(&repo, sh(), "", |this, _| this, cx);
    let notes = window
        .update(&mut cx, |this, window, cx| {
            assert!(
                this.sidebar(cx).location().is_none(),
                "the folder is found later"
            );
            this.open_palette(Scope::Files, window, cx);
            let palette = this.palette().unwrap().read(cx).palette();
            palette
                .notes()
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .unwrap();
    assert_eq!(notes, ["No folder to search"]);
    cx.simulate_input("main");
    wait_for("the palette finds the file", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.file_search(cx).unwrap().selected() == Some(Path::new("main.rs"))
            })
            .unwrap()
    });
}
