//! Search in files over the window, in a scratch repo and in a folder outside a repo
//! (`docs/design.md`, Search in files).

use gpui::TestAppContext;

use super::at_a_line::marked_line;
use super::links::preview_path;
use super::sidebar::root;
use super::*;
use crate::search_in_files::Row;
use crate::testing::write;

/// The matches that show, as `path:line` sorted, or nothing while the box is closed.
fn found(window: &WindowHandle<RutaWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    window
        .read_with(cx, |this, cx| {
            let Some(search) = this.search_in_files(cx) else {
                return Vec::new();
            };
            let mut path = PathBuf::new();
            let mut found: Vec<String> = search
                .rows()
                .filter_map(|row| match row {
                    Row::Heading { path: heading, .. } => {
                        path = heading.to_path_buf();
                        None
                    }
                    Row::Hit { hit, .. } => Some(format!(
                        "{}:{}",
                        testing::slashed(&path),
                        hit.position().line
                    )),
                })
                .collect();
            found.sort();
            found
        })
        .unwrap()
}

/// Opens the search in files in the window's folder, once the sidebar has found its root, and
/// types `query`.
fn search_for(
    query: &str,
    folder: &Path,
    window: &WindowHandle<RutaWindow>,
    cx: &mut VisualTestContext,
) {
    wait_for("the sidebar follows the folder", cx, |cx| {
        root(window, cx).as_deref() == Some(folder)
    });
    press("cmd-shift-f", cx);
    cx.simulate_input(query);
}

#[gpui::test]
fn a_query_finds_a_line_in_a_tracked_and_an_untracked_file_and_skips_an_ignored_one(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo(
        "search-in-files",
        &[
            (".gitignore", "*.log\n"),
            ("src/a.rs", "fn main() {}\nfn needle() {}\n"),
        ],
    );
    write(&repo, "notes.txt", "one\ntwo\nA Needle here\n");
    write(&repo, "debug.log", "needle\n");
    let (window, mut cx) = open(&repo, cx);

    search_for("needle", &repo, &window, &mut cx);
    wait_for("the search finds both lines", &mut cx, |cx| {
        found(&window, cx) == ["notes.txt:3", "src/a.rs:2"]
    });

    press("escape", &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-shift-p"));
    type_line("ignored", &mut cx);
    search_for("needle", &repo, &window, &mut cx);
    wait_for("the search finds the ignored file too", &mut cx, |cx| {
        found(&window, cx) == ["debug.log:1", "notes.txt:3", "src/a.rs:2"]
    });
}

#[gpui::test]
fn a_capital_letter_makes_the_search_match_case(cx: &mut TestAppContext) {
    let repo = testing::repo("search-in-files-case", &[("a.txt", "needle\nNeedle\n")]);
    let (window, mut cx) = open(&repo, cx);

    search_for("Needle", &repo, &window, &mut cx);
    wait_for("the search finds the line in that case", &mut cx, |cx| {
        found(&window, cx) == ["a.txt:2"]
    });
}

#[gpui::test]
fn enter_opens_the_preview_at_the_line_and_esc_gives_the_keyboard_to_the_terminal(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo("search-in-files-enter", &[("a.txt", "one\ntwo\nneedle\n")]);
    let (window, mut cx) = open(&repo, cx);
    let id = focused(&window, &mut cx);

    search_for("needle", &repo, &window, &mut cx);
    wait_for("the search finds the line", &mut cx, |cx| {
        found(&window, cx) == ["a.txt:3"]
    });
    press("enter", &mut cx);
    wait_for("the preview marks the line", &mut cx, |cx| {
        marked_line(&window, cx).is_some()
    });
    assert_eq!(preview_path(&window, &mut cx), Some(repo.join("a.txt")));
    assert_eq!(marked_line(&window, &mut cx).unwrap().line, 3);
    assert!(
        window
            .read_with(&cx, |this, cx| this.search_in_files(cx).is_none())
            .unwrap()
    );

    press("escape", &mut cx);
    assert_eq!(preview(&window, &mut cx), None);
    assert!(has_keyboard(&window, id, &mut cx));
}

#[gpui::test]
fn outside_a_repo_the_walk_of_the_folder_finds_the_line(cx: &mut TestAppContext) {
    let folder = testing::folder("search-in-files-outside");
    write(&folder, "sub/b.txt", "x\nneedle\n");
    let (window, mut cx) = open(&folder, cx);

    search_for("needle", &folder, &window, &mut cx);
    wait_for("the walk finds the line", &mut cx, |cx| {
        found(&window, cx) == ["sub/b.txt:2"]
    });
}

/// Screenshots of the search in files, in the window of 720 by 360 logical pixels with the
/// sidebar. The palette's box spans x = 264 to 712, and the text of a match's row starts at
/// x = 331.
mod screenshots {
    use super::*;
    use crate::actions::SearchInFiles;
    use crate::colors::Theme;

    #[test]
    fn the_match_has_the_text_color_and_the_rest_of_the_line_is_dim() {
        let line = format!("{} needle", "a".repeat(20));
        let repo = testing::repo("shot-search-in-files", &[("a.txt", &line)]);
        let (mut cx, window) = screenshot_window_with_sidebar(&repo);
        wait_until("the sidebar lists the file", &mut cx, window, |this, cx| {
            this.sidebar(cx).location().is_some()
        });
        dispatch(&mut cx, window, SearchInFiles);
        type_field(&mut cx, window, "needle");
        wait_until("the search finds the line", &mut cx, window, |this, cx| {
            this.search_in_files(cx)
                .is_some_and(|search| search.rows().count() == 2)
        });
        let image = screenshot(&mut cx, window);
        dump(&image, "search-in-files");
        let theme = Theme::light();
        // The row of the match, from 100 to 132 under the heading row of the file, in the
        // palette's box on the window's middle. The box starts at x = 70, or at 84, 8 right
        // of the macOS window buttons.
        let left = if cfg!(target_os = "macos") { 84. } else { 70. };
        let row = 108.0..124.0;
        let before_the_match = left + 69.0..left + 212.0;
        let the_match = left + 224.0..left + 264.0;
        assert!(area_has(
            &image,
            before_the_match.clone(),
            row.clone(),
            is(theme.dim)
        ));
        assert!(!area_has(
            &image,
            before_the_match,
            row.clone(),
            is(theme.foreground)
        ));
        assert!(area_has(&image, the_match, row, is(theme.foreground)));
    }
}

/// The space between the name and the folder whose debug selectors are `name` and `folder`.
fn name_to_folder(name: &'static str, folder: &'static str, cx: &mut VisualTestContext) -> Pixels {
    bounds(folder, cx).left() - bounds(name, cx).right()
}

#[gpui::test]
fn a_files_folder_is_as_far_from_its_name_in_the_file_search_as_in_a_heading(
    cx: &mut TestAppContext,
) {
    let repo = testing::repo(
        "search-in-files-name-folder",
        &[("src/main.rs", "fn main() {}\n")],
    );
    let (window, mut cx) = open(&repo, cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-p"));
    cx.simulate_input("main");
    wait_for("the file search finds the file", &mut cx, |cx| {
        window
            .read_with(cx, |this, cx| {
                this.file_search(cx)
                    .is_some_and(|search| search.matches().count() == 1)
            })
            .unwrap()
    });
    let in_file_search = name_to_folder("file-search-name-0", "file-search-folder-0", &mut cx);
    press("escape", &mut cx);

    search_for("main", &repo, &window, &mut cx);
    wait_for("the search finds the line", &mut cx, |cx| {
        found(&window, cx) == ["src/main.rs:1"]
    });
    let in_heading = name_to_folder(
        "search-in-files-name-0",
        "search-in-files-folder-0",
        &mut cx,
    );
    assert_eq!(in_file_search, in_heading);
}
