//! Tests of the ranking and the state of the file search.

use super::*;
use crate::command::Platform;

fn search(paths: &[&str]) -> FileSearch {
    search_on(Platform::MacOs, paths)
}

fn search_on(platform: Platform, paths: &[&str]) -> FileSearch {
    FileSearch::new(platform).with_files(paths.iter().map(PathBuf::from).collect())
}

fn shown(search: &FileSearch) -> Vec<String> {
    search
        .matches()
        .map(|path| path.display().to_string())
        .collect()
}

#[test]
fn typed_letters_match_in_order_with_gaps_and_ignore_case() {
    let mut search = search(&[
        "README.md",
        "src/grid/module.rs",
        "src/Grid.rs",
        "docs/mod.md",
    ]);
    search = search.with_query("GriMod");
    assert_eq!(shown(&search), ["src/grid/module.rs"]);
}

#[test]
fn letters_outside_ascii_ignore_case_in_every_batch_of_files() {
    let mut search = search(&["Övrigt/Äpple.rs", "README.md"]);
    search = search.with_files(vec!["a/ÄPPLE.md".into(), "Src/Äpp.rs".into()]);
    search = search.with_query("äPP");
    assert_eq!(
        shown(&search),
        ["a/ÄPPLE.md", "Src/Äpp.rs", "Övrigt/Äpple.rs"]
    );
}

#[test]
fn matches_in_the_file_name_rank_above_matches_in_the_folders() {
    let mut search = search(&[
        "grid/module/tests.rs",
        "src/grid/module.rs",
        "src/grimod.rs",
        "grid/mod/x.rs",
    ]);
    search = search.with_query("grimod");
    assert_eq!(
        shown(&search),
        [
            "src/grimod.rs",
            "src/grid/module.rs",
            "grid/mod/x.rs",
            "grid/module/tests.rs"
        ]
    );
}

#[test]
fn on_windows_a_backslash_ends_the_folders_of_a_path() {
    let mut search = search_on(
        Platform::Windows,
        &[
            r"grid\module\tests.rs",
            r"src\grid\module.rs",
            r"src\grimod.rs",
            r"grid\mod\x.rs",
        ],
    );
    search = search.with_query("grimod");
    assert_eq!(
        shown(&search),
        [
            r"src\grimod.rs",
            r"src\grid\module.rs",
            r"grid\mod\x.rs",
            r"grid\module\tests.rs"
        ]
    );
}

#[test]
fn on_macos_and_linux_a_backslash_is_part_of_the_file_name() {
    for platform in [Platform::MacOs, Platform::Linux] {
        let mut search = search_on(
            platform,
            &[r"grid\mod.rs", r"src/grid\mod.rs", "grid/mod.rs"],
        );
        search = search.with_query("grimod");
        assert_eq!(
            shown(&search),
            [r"grid\mod.rs", r"src/grid\mod.rs", "grid/mod.rs"],
            "{platform:?}"
        );
    }
}

#[test]
fn among_equal_matches_the_shorter_path_comes_first() {
    let mut search = search(&["src/b/main.rs", "main.rs", "src/main.rs", "src/a/main.rs"]);
    search = search.with_query("main");
    assert_eq!(
        shown(&search),
        ["main.rs", "src/main.rs", "src/a/main.rs", "src/b/main.rs"]
    );
}

#[test]
fn files_found_after_typing_join_the_matches_in_rank_order() {
    let mut search = search(&["src/grid/module.rs"]);
    search = search.with_query("mod");
    search = search.with_files(vec![
        "mod.rs".into(),
        "README.md".into(),
        "src/model.rs".into(),
    ]);
    assert_eq!(
        shown(&search),
        ["mod.rs", "src/model.rs", "src/grid/module.rs"]
    );
}

#[test]
fn a_shorter_query_matches_the_files_again() {
    let mut search = search(&["a.rs", "ab.rs"]);
    search = search.with_query("ab");
    assert_eq!(shown(&search), ["ab.rs"]);
    search = search.with_query("a");
    assert_eq!(search.query(), "a");
    assert_eq!(shown(&search), ["a.rs", "ab.rs"]);
}

#[test]
fn a_query_changed_before_its_end_matches_the_files_again() {
    let mut search = search(&["ab.rs", "cb.rs", "c.rs"]);
    search = search.with_query("ab");
    assert_eq!(shown(&search), ["ab.rs"]);
    search = search.with_query("cb");
    assert_eq!(shown(&search), ["cb.rs"]);
    search = search.with_query("c");
    assert_eq!(shown(&search), ["c.rs", "cb.rs"]);
}

#[test]
fn the_selection_follows_the_best_match_until_an_arrow_moves_it() {
    let mut search = search(&["src/grid/module.rs"]);
    search = search.with_query("grimod");
    search = search.with_files(vec!["grimod.rs".into()]);
    assert_eq!(search.selected(), Some(Path::new("grimod.rs")));
}

#[test]
fn the_selection_stays_on_its_file_when_more_files_are_found() {
    let mut search = search(&["b.rs", "bb.rs", "bbb.rs"]);
    search = search.select_next();
    assert_eq!(search.selected(), Some(Path::new("bb.rs")));
    search = search.with_files(vec!["a.rs".into()]);
    assert_eq!(search.selected(), Some(Path::new("bb.rs")));
    assert_eq!(search.selected_index(), Some(2));
}

#[test]
fn typing_selects_the_best_match_and_the_arrows_wrap() {
    let mut search = search(&["a.rs", "ab.rs", "abc.rs"]);
    search = search.select_previous();
    assert_eq!(search.selected(), Some(Path::new("abc.rs")));
    search = search.select_next();
    assert_eq!(search.selected(), Some(Path::new("a.rs")));
    search = search.select_next();
    search = search.with_query("b");
    assert_eq!(search.selected(), Some(Path::new("ab.rs")));
    search = search.with_query("bx");
    assert_eq!(search.selected(), None);
}

#[test]
fn while_files_are_read_the_note_counts_them() {
    let note = search(&["a.rs", "b.rs"]).note(Reading::Running);
    assert_eq!(note.as_deref(), Some("Reading files: 2"));
}

#[test]
fn a_search_that_stopped_at_the_limit_says_so() {
    let note = search(&["a.rs"]).note(Reading::Limited);
    assert_eq!(
        note.as_deref(),
        Some("The search stopped at 100,000 files.")
    );
}

#[test]
fn a_finished_search_has_a_note_only_when_nothing_matches() {
    let search = search(&["a.rs"]);
    assert_eq!(search.note(Reading::Done), None);
    let search = search.with_query("x");
    assert_eq!(
        search.note(Reading::Done).as_deref(),
        Some("No file matches")
    );
}

#[test]
fn large_counts_have_a_comma_between_each_group_of_three_digits() {
    assert_eq!(with_separators(7), "7");
    assert_eq!(with_separators(1_000), "1,000");
    assert_eq!(with_separators(123_456_789), "123,456,789");
}

#[test]
fn a_finished_reading_says_whether_it_stopped_at_the_limit() {
    assert_eq!(Reading::ended(true), Reading::Limited);
    assert_eq!(Reading::ended(false), Reading::Done);
}
