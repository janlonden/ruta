//! Tests of the file tree built from a fake reader.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

/// Each entry as its path, written with `/` on every platform, with `/` after a folder and
/// `!` before an ignored entry, indented by two spaces per level.
pub(crate) fn show(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| {
            format!(
                "{}{}{}{}",
                "  ".repeat(entry.depth),
                if entry.ignored { "!" } else { "" },
                crate::testing::slashed(&entry.path),
                if entry.is_folder { "/" } else { "" },
            )
        })
        .collect()
}

/// The set of open folders from their paths.
pub(crate) fn expanded(paths: &[&str]) -> BTreeSet<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

fn child(path: &str, is_folder: bool, ignored: bool) -> Child {
    Child {
        path: PathBuf::from(path),
        is_folder,
        ignored,
    }
}

#[test]
fn the_tree_reads_each_open_folder_and_tells_it_whether_the_folder_is_ignored() {
    let read = |folder: &Path, folder_ignored: bool| match folder.to_str() {
        Some("") => vec![
            child("b.txt", false, false),
            child("out", true, true),
            child("Docs", true, false),
            child("a.txt", false, false),
        ],
        Some("Docs") => {
            assert!(!folder_ignored);
            vec![child("Docs/z.md", false, false)]
        }
        Some("out") => {
            assert!(folder_ignored);
            vec![child("out/x", false, false)]
        }
        other => panic!("{other:?} is not open"),
    };
    let open = expanded(&["Docs", "out"]);
    assert_eq!(
        show(&entries(&open, true, read)),
        vec![
            "Docs/",
            "  Docs/z.md",
            "!out/",
            "  !out/x",
            "a.txt",
            "b.txt"
        ]
    );
    assert_eq!(
        show(&entries(&open, false, read)),
        vec!["Docs/", "  Docs/z.md", "a.txt", "b.txt"]
    );
}
