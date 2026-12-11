//! Reading the files of the file search off the main thread: the file system and the `git`
//! binary. This module is in the edge layer, and `FileSearch` ranks what it hands over.

use std::fs::FileType;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::cancel::Token;
use crate::git::{self, Location};

/// A batch goes out when it has this many items, or when this much time has passed since the
/// last one, so the list updates often without redrawing for every item.
const BATCH_SIZE: usize = 2_000;
const BATCH_TIME: Duration = Duration::from_millis(100);

/// Which files of the file tree `find` hands over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Files {
    /// Every file that the file tree shows.
    Every,
    /// The files that `git grep --untracked` doesn't search: in a repo, those of a submodule
    /// or of a repo inside the repo, and outside a repo every file.
    BeyondGitGrep,
}

/// Finds `files` of the files that the file tree of `location` shows, and hands them to
/// `found` in batches, with paths relative to the root. Returns whether it stopped at `limit`.
/// It stops early when `found` returns false or `token` is cancelled. It reads the file system
/// and runs git, so call it off the main thread.
pub(crate) fn find(
    location: &Location,
    show_ignored: bool,
    files: Files,
    limit: usize,
    token: &Token,
    found: impl FnMut(Vec<PathBuf>) -> bool,
) -> bool {
    let mut batches = Batches::new(found, limit, token);
    let root = &location.root;
    let ended = match location.git_dir {
        Some(_) => git::list_files(root, show_ignored, token, |path| {
            let full = root.join(&path);
            // Git lists a tracked file that was deleted, which the file tree doesn't show, so
            // its type can't be read and it is skipped.
            match entry(
                full.symlink_metadata().ok().map(|meta| meta.file_type()),
                || full.is_dir(),
            ) {
                // Git lists a submodule or a repo inside the repo as one entry. The file tree
                // shows the files inside it, and git ignores none of them.
                Entry::Folder => walk(root, path, &mut batches),
                Entry::File if files == Files::Every => batches.push(path),
                Entry::File | Entry::Skipped => Ok(()),
            }
        }),
        None => walk(root, PathBuf::new(), &mut batches),
    };
    match ended {
        Err(Stop::Cancelled) => false,
        ended => {
            // The send fails only once the search is closed, and then no one reads the files.
            let _ = batches.send();
            ended == Err(Stop::Limit)
        }
    }
}

/// Every file below `folder`, a path relative to `root`, without following links to
/// folders inside it, which could loop.
fn walk<F: FnMut(Vec<PathBuf>) -> bool>(
    root: &Path,
    folder: PathBuf,
    batches: &mut Batches<'_, PathBuf, F>,
) -> Result<(), Stop> {
    let mut folders = vec![folder];
    while let Some(folder) = folders.pop() {
        let Ok(read) = std::fs::read_dir(root.join(&folder)) else {
            continue;
        };
        for child in read.filter_map(Result::ok) {
            if child.file_name() == ".git" {
                continue;
            }
            let path = folder.join(child.file_name());
            match entry(child.file_type().ok(), || child.path().is_dir()) {
                Entry::Folder => folders.push(path),
                Entry::File => batches.push(path)?,
                Entry::Skipped => {}
            }
        }
    }
    Ok(())
}

/// What the search does with an entry of the file system.
enum Entry {
    /// A folder, whose files the search lists.
    Folder,
    File,
    /// A link to a folder, or an entry whose type can't be read.
    Skipped,
}

/// What the search does with an entry whose type `kind` was read without following a link,
/// or is `None` when it can't be read. `links_to_folder` follows the entry, and is called only
/// for a link, so the walk builds no path for the other entries. A link to a folder is
/// skipped, because one to a parent folder would list the tree again or loop.
fn entry(kind: Option<FileType>, links_to_folder: impl FnOnce() -> bool) -> Entry {
    match kind {
        Some(kind) if kind.is_dir() => Entry::Folder,
        Some(kind) if kind.is_symlink() && links_to_folder() => Entry::Skipped,
        Some(_) => Entry::File,
        None => Entry::Skipped,
    }
}

/// Why `find` stopped before it had read every file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Limit,
    /// `found` returned false or the token was cancelled, because nothing reads the files any
    /// more.
    Cancelled,
}

/// The files that the file search found and hasn't handed over yet.
struct Batches<'a, T, F> {
    found: F,
    token: &'a Token,
    batch: Vec<T>,
    /// The items found so far.
    count: usize,
    limit: usize,
    /// When the last batch went out.
    sent: Instant,
}

impl<'a, T, F: FnMut(Vec<T>) -> bool> Batches<'a, T, F> {
    /// Batches that hand each batch to `found` and stop at `limit` items, or once `found`
    /// returns false or `token` is cancelled, because nothing reads them any more.
    fn new(found: F, limit: usize, token: &'a Token) -> Batches<'a, T, F> {
        Batches {
            found,
            token,
            batch: Vec::new(),
            count: 0,
            limit,
            sent: Instant::now(),
        }
    }

    /// Adds `item`, and hands over the batch when it is full or old enough.
    ///
    /// # Errors
    ///
    /// Returns `Stop::Limit` at the limit, and `Stop::Cancelled` once `found` returned false
    /// or the token was cancelled.
    fn push(&mut self, item: T) -> Result<(), Stop> {
        if self.token.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        if self.count == self.limit {
            return Err(Stop::Limit);
        }
        self.count += 1;
        self.batch.push(item);
        if self.batch.len() == BATCH_SIZE || self.sent.elapsed() >= BATCH_TIME {
            self.send()?;
        }
        Ok(())
    }

    /// Hands over the items that haven't gone out yet.
    ///
    /// # Errors
    ///
    /// Returns `Stop::Cancelled` when `found` returned false.
    fn send(&mut self) -> Result<(), Stop> {
        self.sent = Instant::now();
        if self.batch.is_empty() || (self.found)(std::mem::take(&mut self.batch)) {
            Ok(())
        } else {
            Err(Stop::Cancelled)
        }
    }
}

#[cfg(test)]
mod tests;
