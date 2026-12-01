//! Reading the folders of the file tree from the file system and git. This module is in the
//! edge layer, and `file_tree::entries` builds the tree from what it reads.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use super::{Child, Entry, entries};
use crate::git::{self, Location};

/// The entries of the root and of each folder in `expanded`, as `file_tree::entries` orders
/// them. It reads the file system and runs git, so call it off the main thread.
pub(crate) fn list(
    location: &Location,
    expanded: &BTreeSet<PathBuf>,
    show_ignored: bool,
) -> Vec<Entry> {
    entries(expanded, show_ignored, |folder, folder_ignored| {
        read_folder(location, folder, folder_ignored)
    })
}

/// The children of `folder`, without the `.git` folder or file, with paths relative to the
/// root. Git is asked which of them it ignores, unless `folder` is outside a repo or ignored
/// itself.
fn read_folder(location: &Location, folder: &Path, folder_ignored: bool) -> Vec<Child> {
    // A folder that can't be read, such as one deleted since the last listing, shows as
    // empty until the watcher lists the tree again.
    let Ok(read) = std::fs::read_dir(location.root.join(folder)) else {
        return Vec::new();
    };
    let children: Vec<(PathBuf, bool)> = read
        .filter_map(Result::ok)
        .filter(|child| child.file_name() != ".git")
        .map(|child| {
            let is_folder = std::fs::metadata(child.path()).is_ok_and(|meta| meta.is_dir());
            (folder.join(child.file_name()), is_folder)
        })
        .collect();
    let ignored = match (&location.git_dir, folder_ignored) {
        (Some(_), false) => {
            let paths: Vec<PathBuf> = children.iter().map(|(path, _)| path.clone()).collect();
            git::ignored(&location.root, &paths)
        }
        _ => HashSet::new(),
    };
    children
        .into_iter()
        .map(|(path, is_folder)| Child {
            ignored: ignored.contains(&path),
            path,
            is_folder,
        })
        .collect()
}

#[cfg(test)]
mod tests;
