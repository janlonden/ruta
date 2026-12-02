//! These tests run `git` in scratch repos.

use std::path::{Path, PathBuf};

use super::*;
use crate::testing::{self, git, write};

#[test]
fn a_folder_outside_a_repo_is_its_own_root() {
    let folder = testing::folder("git-plain");
    let location = locate(&folder);
    assert_eq!(location.root, folder);
    assert_eq!(location.git_dir, None);
}

#[test]
fn a_subfolder_of_a_repo_has_the_repo_as_its_root() {
    let repo = testing::repo("git-sub", &[("src/main.rs", "fn main() {}\n")]);
    let location = locate(&repo.join("src"));
    assert_eq!(location.root, repo);
    assert_eq!(location.git_dir, Some(repo.join(".git")));
}

/// A path compares equal on Windows whether `/` or `\` is between its folders, so these
/// compare the text, which the sidebar shows and a copied path holds.
#[test]
fn a_root_and_a_change_from_git_are_written_as_the_system_writes_paths() {
    let repo = testing::repo("git-written", &[("src/main.rs", "fn main() {}\n")]);
    write(&repo, "src/main.rs", "fn main() {}\n\n");
    let location = locate(&repo.join("src"));
    assert_eq!(location.root.as_os_str(), repo.as_os_str());
    assert_eq!(
        location.git_dir.unwrap().as_os_str(),
        repo.join(".git").as_os_str()
    );
    let changes = status(&repo).changes;
    assert_eq!(
        changes[0].path.as_os_str(),
        Path::new("src").join("main.rs").as_os_str()
    );
}

#[test]
fn a_linked_worktree_is_its_own_root_with_its_own_git_dir() {
    let repo = testing::repo("git-main", &[("a.txt", "a\n")]);
    let worktree = testing::worktree(&repo, "git-linked");
    let location = locate(&worktree);
    assert_eq!(location.root, worktree);
    let git_dir = location.git_dir.unwrap();
    assert!(
        git_dir.starts_with(repo.join(".git/worktrees")),
        "{git_dir:?}"
    );
}

#[test]
fn a_root_in_utf8_keeps_its_characters() {
    let location = parse_location("/tmp/café\n/tmp/café/.git\n".as_bytes()).unwrap();
    assert_eq!(location.root, PathBuf::from("/tmp/café"));
    assert_eq!(location.git_dir, Some(PathBuf::from("/tmp/café/.git")));
}

#[cfg(unix)]
#[test]
fn a_root_that_is_not_utf8_keeps_its_exact_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let location = parse_location(b"/tmp/caf\xe9\n/tmp/caf\xe9/.git\n").unwrap();
    assert_eq!(location.root.as_os_str().as_bytes(), b"/tmp/caf\xe9");
    assert_eq!(
        location.git_dir.unwrap().as_os_str().as_bytes(),
        b"/tmp/caf\xe9/.git"
    );
}

fn change(area: Area, path: &str, status: char, lines: Option<(u32, u32)>) -> Change {
    Change {
        area,
        path: path.into(),
        status,
        from: None,
        lines,
    }
}

#[test]
fn changes_are_staged_unstaged_and_untracked_with_their_line_counts() {
    let repo = testing::repo(
        "git-changes",
        &[
            ("both.txt", "1\n2\n"),
            ("gone.txt", "x\ny\n"),
            ("mod.txt", "a\nb\nc\n"),
            ("staged.txt", "s\n"),
        ],
    );
    write(&repo, "staged.txt", "s\nt\n");
    git(&repo, &["add", "staged.txt"]);
    write(&repo, "both.txt", "1\n2\n3\n");
    git(&repo, &["add", "both.txt"]);
    write(&repo, "both.txt", "1\n2\n3\n4\n5\n");
    write(&repo, "mod.txt", "a\nB\nc\n");
    std::fs::remove_file(repo.join("gone.txt")).unwrap();
    write(&repo, "new dir/new é.txt", "one\ntwo\nthree");

    assert_eq!(
        status(&repo).changes,
        vec![
            change(Area::Staged, "both.txt", 'M', Some((1, 0))),
            change(Area::Staged, "staged.txt", 'M', Some((1, 0))),
            change(Area::Unstaged, "both.txt", 'M', Some((2, 0))),
            change(Area::Unstaged, "gone.txt", 'D', Some((0, 2))),
            change(Area::Unstaged, "mod.txt", 'M', Some((1, 1))),
            change(Area::Untracked, "new dir/new é.txt", '?', Some((3, 0))),
        ]
    );
}

#[test]
fn a_staged_rename_names_both_paths_and_a_binary_file_has_no_line_counts() {
    let repo = testing::repo("git-rename", &[("old.txt", "keep\n"), ("bin.dat", "a")]);
    git(&repo, &["mv", "old.txt", "new.txt"]);
    testing::write_bytes(&repo, "bin.dat", b"\0\x01\x02");
    testing::write_bytes(&repo, "new.bin", b"\0\0\0");

    let mut renamed = change(Area::Staged, "new.txt", 'R', Some((0, 0)));
    renamed.from = Some("old.txt".into());
    assert_eq!(
        status(&repo).changes,
        vec![
            renamed,
            change(Area::Unstaged, "bin.dat", 'M', None),
            change(Area::Untracked, "new.bin", '?', None),
        ]
    );
}

#[test]
fn a_linked_worktree_has_its_own_changes() {
    let repo = testing::repo("git-wt-changes", &[("a.txt", "a\n")]);
    let worktree = testing::worktree(&repo, "git-wt-linked");
    write(&worktree, "a.txt", "a\nb\n");
    write(&repo, "main-only.txt", "m\n");
    assert_eq!(
        status(&worktree).changes,
        vec![change(Area::Unstaged, "a.txt", 'M', Some((1, 0)))]
    );
}

#[test]
fn each_change_has_a_unified_diff_of_its_own_list() {
    let repo = testing::repo("git-diff", &[("a.txt", "one\n")]);
    write(&repo, "a.txt", "one\ntwo\n");
    git(&repo, &["add", "a.txt"]);
    write(&repo, "a.txt", "one\ntwo\nthree\n");
    write(&repo, "sub/new.txt", "fresh\n");
    let changes = status(&repo).changes;
    let diffs: Vec<String> = changes.iter().map(|change| diff(&repo, change)).collect();

    assert!(
        diffs[0].contains("+two\n") && !diffs[0].contains("+three"),
        "{}",
        diffs[0]
    );
    assert!(
        diffs[1].contains("+three\n") && !diffs[1].contains("+two"),
        "{}",
        diffs[1]
    );
    assert!(diffs[2].contains("+++ b/sub/new.txt\n"), "{}", diffs[2]);
    assert!(diffs[2].contains("+fresh\n"), "{}", diffs[2]);
}

#[test]
fn ignored_names_the_paths_that_git_ignores() {
    let repo = testing::repo(
        "git-ignored",
        &[
            (".gitignore", "target/\n*.log\n"),
            ("kept.log", "tracked\n"),
        ],
    );
    git(&repo, &["add", "-f", "kept.log"]);
    write(&repo, "target/debug/x", "");
    write(&repo, "debug.log", "");
    write(&repo, "src/main.rs", "");
    let paths: Vec<PathBuf> = ["target", "debug.log", "kept.log", "src", ".gitignore"]
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let mut found: Vec<PathBuf> = ignored(&repo, &paths).into_iter().collect();
    found.sort();
    assert_eq!(
        found,
        vec![PathBuf::from("debug.log"), PathBuf::from("target")]
    );
}

#[test]
fn a_git_ignored_file_with_a_name_outside_ascii_is_found_ignored() {
    let repo = testing::repo("git-ignored-utf8", &[(".gitignore", "*.log\n")]);
    write(&repo, "café.log", "");
    write(&repo, "café.rs", "");
    let paths = [PathBuf::from("café.log"), PathBuf::from("café.rs")];
    let found: Vec<PathBuf> = ignored(&repo, &paths).into_iter().collect();
    assert_eq!(found, vec![PathBuf::from("café.log")]);
}

#[test]
fn a_folder_outside_a_repo_has_no_branch_and_no_changes() {
    let folder = testing::folder("git-no-changes");
    write(&folder, "a.txt", "a\n");
    assert_eq!(status(&folder), RepoStatus::default());
}

#[test]
fn the_branch_is_the_checked_out_branch_or_the_short_hash_of_a_detached_head() {
    let repo = testing::repo("git-branch", &[("a.txt", "a\n")]);
    assert_eq!(status(&repo).branch.as_deref(), Some("main"));
    git(&repo, &["switch", "-q", "-c", "feature"]);
    assert_eq!(status(&repo).branch.as_deref(), Some("feature"));
    git(&repo, &["switch", "-q", "--detach"]);
    let short = testing::short_head(&repo);
    assert_eq!(status(&repo).branch.as_deref(), Some(short.as_str()));
}

#[test]
fn the_branch_header_gives_the_branch_or_the_short_hash_of_a_detached_head() {
    let named = b"# branch.oid 1234567890abcdef\0# branch.head main\0";
    assert_eq!(parse_branch(named).as_deref(), Some("main"));
    let detached = b"# branch.oid 1234567890abcdef\0# branch.head (detached)\0";
    assert_eq!(parse_branch(detached).as_deref(), Some("1234567"));
    let unborn = b"# branch.oid (initial)\0# branch.head trunk\0";
    assert_eq!(parse_branch(unborn).as_deref(), Some("trunk"));
    assert_eq!(parse_branch(b"1 .M N... a.txt\0"), None);
}

#[test]
fn a_repo_without_commits_has_the_branch_it_will_commit_to() {
    let folder = testing::folder("git-unborn");
    git(&folder, &["init", "-q", "-b", "trunk"]);
    assert_eq!(status(&folder).branch.as_deref(), Some("trunk"));
}

#[test]
fn a_nul_byte_in_the_first_8000_bytes_of_a_file_makes_it_binary() {
    assert!(marks_binary(b"a\0b", 0));
    assert!(!marks_binary(b"abc", 0));
    let late = [b"x".repeat(8000), vec![0]].concat();
    assert!(!marks_binary(&late, 0));
    assert!(marks_binary(&[0], 7999));
    assert!(!marks_binary(&[0], 8000));
}
