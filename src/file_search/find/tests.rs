//! These tests read the files of scratch git repos and folders.

use super::*;
use crate::testing;

/// Every file that `find` reports, sorted, and whether it stopped at the limit.
fn find_all(folder: &Path, show_ignored: bool, limit: usize) -> (Vec<String>, bool) {
    let mut paths = Vec::new();
    let (_cancel, token) = crate::cancel::new();
    let limited = find(
        &git::locate(folder),
        show_ignored,
        Files::Every,
        limit,
        &token,
        |batch| {
            paths.extend(batch.iter().map(|path| testing::slashed(path)));
            true
        },
    );
    paths.sort();
    (paths, limited)
}

const REPO_FILES: [(&str, &str); 4] = [
    (".gitignore", "target/\n*.log\n"),
    ("src/grid/module.rs", ""),
    ("README.md", ""),
    (".config/settings.toml", ""),
];

fn repo_with_ignored_and_untracked(name: &str) -> PathBuf {
    let root = testing::repo(name, &REPO_FILES);
    testing::write(&root, "untracked.rs", "");
    testing::write(&root, "run.log", "");
    testing::write(&root, "target/debug/ruta", "");
    root
}

#[test]
fn in_a_repo_it_finds_the_files_of_the_root_that_git_does_not_ignore() {
    let root = repo_with_ignored_and_untracked("search-repo");
    std::fs::remove_file(root.join("README.md")).unwrap();
    let (paths, limited) = find_all(&root.join("src/grid"), false, 100);
    assert_eq!(
        paths,
        [
            ".config/settings.toml",
            ".gitignore",
            "src/grid/module.rs",
            "untracked.rs"
        ]
    );
    assert!(!limited);
}

#[test]
fn it_finds_ignored_files_when_the_file_tree_shows_them() {
    let root = repo_with_ignored_and_untracked("search-ignored");
    let (paths, _) = find_all(&root, true, 100);
    assert_eq!(
        paths,
        [
            ".config/settings.toml",
            ".gitignore",
            "README.md",
            "run.log",
            "src/grid/module.rs",
            "target/debug/ruta",
            "untracked.rs"
        ]
    );
}

#[test]
fn outside_a_repo_it_finds_every_file_under_the_folder() {
    let folder = testing::folder("search-outside");
    for path in ["a.txt", ".hidden/b.txt", "deep/er/c.txt"] {
        testing::write(&folder, path, "");
    }
    std::fs::create_dir(folder.join("empty")).unwrap();
    let (paths, limited) = find_all(&folder, false, 100);
    assert_eq!(paths, [".hidden/b.txt", "a.txt", "deep/er/c.txt"]);
    assert!(!limited);
}

#[test]
fn it_stops_at_the_limit_and_says_so() {
    let folder = testing::folder("search-limit");
    for n in 0..10 {
        testing::write(&folder, &format!("folder/{n}.txt"), "");
    }
    let root = repo_with_ignored_and_untracked("search-limit-repo");
    assert_eq!(
        find_all(&folder, false, 10),
        (find_all(&folder, false, 100).0, false)
    );
    let (paths, limited) = find_all(&folder, false, 7);
    assert_eq!((paths.len(), limited), (7, true));
    let (paths, limited) = find_all(&root, true, 3);
    assert_eq!((paths.len(), limited), (3, true));
}

/// A repo in the folder `nested` of `root`, with the file `inner/b.rs`, and the folder.
fn nested_repo(root: &Path) -> PathBuf {
    let nested = root.join("nested");
    std::fs::create_dir(&nested).unwrap();
    testing::git(&nested, &["init", "-q"]);
    testing::write(&nested, "inner/b.rs", "");
    nested
}

#[test]
fn in_a_repo_it_finds_the_files_of_a_repo_inside_it() {
    let root = testing::repo("search-nested", &[("a.rs", "")]);
    nested_repo(&root);
    let (paths, _) = find_all(&root, false, 100);
    assert_eq!(paths, ["a.rs", "nested/inner/b.rs"]);
}

#[cfg(unix)]
#[test]
fn in_a_repo_it_finds_a_broken_link() {
    let root = testing::repo("search-broken-link", &[("a.rs", "")]);
    std::os::unix::fs::symlink("missing", root.join("broken")).unwrap();
    let (paths, _) = find_all(&root, false, 100);
    assert_eq!(paths, ["a.rs", "broken"]);
}

#[cfg(unix)]
#[test]
fn in_a_repo_a_tracked_link_to_a_folder_is_not_walked_so_every_file_is_listed_once() {
    let root = testing::repo("search-link-up", &[("a.rs", "")]);
    std::fs::create_dir(root.join("src")).unwrap();
    std::os::unix::fs::symlink("..", root.join("src/up")).unwrap();
    testing::git(&root, &["add", "src/up"]);
    let nested = nested_repo(&root);
    std::os::unix::fs::symlink("..", nested.join("up")).unwrap();
    let (paths, _) = find_all(&root, false, 100);
    assert_eq!(paths, ["a.rs", "nested/inner/b.rs"]);
}
