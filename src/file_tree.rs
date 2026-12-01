//! The file tree of the sidebar, built from the children of each open folder. This module is
//! in the pure core, and `file_tree/read.rs` in the edge reads the folders.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

mod read;

pub(crate) use read::list;

/// One entry of the file tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Relative to the root.
    pub(crate) path: PathBuf,
    /// 0 for an entry in the root.
    pub(crate) depth: usize,
    /// Whether the entry is a folder.
    pub(crate) is_folder: bool,
    /// Whether git ignores it. Ignored entries are listed only when they are shown.
    pub(crate) ignored: bool,
}

/// A file or folder in a folder, as the edge reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Child {
    /// Relative to the root.
    pub(crate) path: PathBuf,
    /// Whether the child is a folder.
    pub(crate) is_folder: bool,
    /// Whether git ignores it.
    pub(crate) ignored: bool,
}

/// The entries of the root and of each folder in `expanded`, in the order the tree shows
/// them. Folders come first, then files, each sorted by name.
///
/// `read` gives the children of a folder, and is told whether that folder is ignored.
/// Everything inside an ignored folder is ignored, so `read` need not ask git about it.
pub(crate) fn entries(
    expanded: &BTreeSet<PathBuf>,
    show_ignored: bool,
    read: impl Fn(&Path, bool) -> Vec<Child>,
) -> Vec<Entry> {
    let walk = Walk {
        expanded,
        show_ignored,
        read,
    };
    walk.folder_entries(Path::new(""), 0, false)
}

/// What stays the same from folder to folder of one walk of the tree.
struct Walk<'a, Read> {
    expanded: &'a BTreeSet<PathBuf>,
    show_ignored: bool,
    read: Read,
}

impl<Read: Fn(&Path, bool) -> Vec<Child>> Walk<'_, Read> {
    /// The entries of `folder` at `depth` and of its open folders below it. `folder_ignored`
    /// says whether git ignores `folder`, and so everything in it.
    fn folder_entries(&self, folder: &Path, depth: usize, folder_ignored: bool) -> Vec<Entry> {
        let mut children = (self.read)(folder, folder_ignored);
        children.sort_by_cached_key(|child| {
            let name = child.path.file_name().unwrap_or_default().to_string_lossy();
            (!child.is_folder, name.to_lowercase(), name.into_owned())
        });
        children
            .into_iter()
            .map(|child| Child {
                ignored: folder_ignored || child.ignored,
                ..child
            })
            .filter(|child| self.show_ignored || !child.ignored)
            .flat_map(|child| {
                let inside = if child.is_folder && self.expanded.contains(&child.path) {
                    self.folder_entries(&child.path, depth + 1, child.ignored)
                } else {
                    Vec::new()
                };
                let entry = Entry {
                    path: child.path,
                    depth,
                    is_folder: child.is_folder,
                    ignored: child.ignored,
                };
                std::iter::once(entry).chain(inside)
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests;
