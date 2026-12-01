//! These tests read the file trees of scratch git repos.

use std::path::PathBuf;

use super::*;
use crate::file_tree::tests::{expanded, show};
use crate::git::locate;
use crate::testing::{self, write};

fn sample_repo(name: &str) -> PathBuf {
    let repo = testing::repo(
        name,
        &[
            (".gitignore", "target/\n*.log\n"),
            ("README.md", "# readme\n"),
            ("src/main.rs", "fn main() {}\n"),
            ("src/ui/view.rs", "\n"),
            ("Cargo.toml", "[package]\n"),
        ],
    );
    write(&repo, "target/debug/ruta", "");
    write(&repo, "debug.log", "");
    write(&repo, ".env", "A=1\n");
    repo
}

#[test]
fn the_root_lists_folders_first_with_dotfiles_and_without_ignored_entries() {
    let repo = sample_repo("tree-root");
    let entries = list(&locate(&repo), &expanded(&[]), false);
    assert_eq!(
        show(&entries),
        vec!["src/", ".env", ".gitignore", "Cargo.toml", "README.md"]
    );
}

#[test]
fn an_expanded_folder_lists_its_entries_below_it() {
    let repo = sample_repo("tree-expanded");
    let entries = list(&locate(&repo), &expanded(&["src", "src/ui"]), false);
    assert_eq!(
        show(&entries)[..4],
        ["src/", "  src/ui/", "    src/ui/view.rs", "  src/main.rs"]
    );
}

#[test]
fn shown_ignored_entries_are_marked_and_so_is_everything_inside_them() {
    let repo = sample_repo("tree-ignored");
    let entries = list(&locate(&repo), &expanded(&["target"]), true);
    assert_eq!(
        show(&entries),
        vec![
            "src/",
            "!target/",
            "  !target/debug/",
            ".env",
            ".gitignore",
            "Cargo.toml",
            "!debug.log",
            "README.md"
        ]
    );
}

#[test]
fn a_linked_worktree_hides_its_git_file_and_follows_the_ignore_rules() {
    let repo = sample_repo("tree-wt-main");
    let worktree = testing::worktree(&repo, "tree-wt-linked");
    write(&worktree, "build.log", "");
    let entries = list(&locate(&worktree), &expanded(&[]), false);
    assert_eq!(
        show(&entries),
        vec!["src/", ".gitignore", "Cargo.toml", "README.md"]
    );
}

#[test]
fn outside_a_repo_nothing_is_ignored() {
    let folder = testing::folder("tree-plain");
    write(&folder, ".gitignore", "*.log\n");
    write(&folder, "a.log", "");
    let entries = list(&locate(&folder), &expanded(&[]), false);
    assert_eq!(show(&entries), vec![".gitignore", "a.log"]);
}
