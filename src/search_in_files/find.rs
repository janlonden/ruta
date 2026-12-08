//! Finding the lines of the search in files off the main thread: `git grep` in a repo, and a
//! walk of the folder outside one. This module is in the edge layer, and `SearchInFiles` groups
//! what it hands over.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use super::{Hit, PlainQuery};
use crate::cancel::Token;
use crate::file_search::{self, Batches, LIMIT, Stop};
use crate::git::{self, Location, marks_binary};

/// Finds the lines that have `query` in the files that the file tree of `location` shows, and
/// hands them to `found` in batches, each with its path relative to the root. Returns whether
/// the walk of a folder outside a repo stopped at the file search's limit of files. It stops
/// early when `found` returns false or `token` is cancelled. It reads the file system and runs
/// git, so call it off the main thread.
pub(crate) fn find(
    location: &Location,
    show_ignored: bool,
    query: &PlainQuery,
    token: &Token,
    found: impl FnMut(Vec<(PathBuf, Hit)>) -> bool,
) -> bool {
    let mut batches = Batches::new(found, usize::MAX, token);
    let root = &location.root;
    let limited = match location.git_dir {
        Some(_) => {
            // The lines are handed on until nothing reads them, and then git ends.
            let _ = git::grep(
                root,
                query.as_str(),
                query.case(),
                show_ignored,
                token,
                |path, line, text| batches.push((path, Hit::new(line, text, query))),
            );
            false
        }
        None => file_search::find(location, false, LIMIT, token, |paths| {
            paths
                .into_iter()
                .try_for_each(|path| {
                    // A file without a match hands nothing to `batches`, so the walk looks at
                    // the token before it reads each file.
                    if token.is_cancelled() {
                        return Err(Stop::Cancelled);
                    }
                    search_file(&root.join(&path), query, |line, text| {
                        batches.push((path.clone(), Hit::new(line, text, query)))
                    })
                })
                .is_ok()
        }),
    };
    // The send fails only once the search is closed, and then no one reads the lines.
    let _ = batches.send();
    limited
}

/// Hands each line of the file at `path` that has `query` to `each`, with its line number. A
/// file that can't be read, or that `marks_binary` finds binary, has no lines.
fn search_file(
    path: &Path,
    query: &PlainQuery,
    mut each: impl FnMut(u32, &str) -> Result<(), Stop>,
) -> Result<(), Stop> {
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(());
    };
    let mut reader = std::io::BufReader::new(file);
    match reader.fill_buf() {
        Ok(head) if !marks_binary(head, 0) => {}
        _ => return Ok(()),
    }
    // The walk reads every line of up to `LIMIT` files, so one buffer holds each line in turn.
    let mut buffer = Vec::new();
    let mut line = 0;
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => return Ok(()),
            Ok(_) => line += 1,
        }
        let text = String::from_utf8_lossy(&buffer);
        if query.find_in(&text, 0).is_some() {
            each(line, &text)?;
        }
    }
}
