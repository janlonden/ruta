//! Finding the lines of the search in files off the main thread: `git grep` in a repo with a
//! walk of each submodule and repo inside it, and a walk of the folder outside a repo. This
//! module is in the edge layer, and `SearchInFiles` groups what it hands over.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use super::{Hit, PlainQuery};
use crate::cancel::Token;
use crate::file_search::{self, Files, LIMIT, Stop};
use crate::git::{self, Location, marks_binary};

/// Finds the lines that have `query` in the files that the file tree of `location` shows, and
/// hands each to `found` as soon as it is found, with its path relative to the root
/// (`docs/design.md`, Search in files: "Results appear as they are found"). Returns whether
/// the walk stopped at the file search's limit of files. It stops
/// early when `found` returns false or `token` is cancelled. It reads the file system and runs
/// git, so call it off the main thread.
pub(crate) fn find(
    location: &Location,
    show_ignored: bool,
    query: &PlainQuery,
    token: &Token,
    mut found: impl FnMut((PathBuf, Hit)) -> bool,
) -> bool {
    let mut hand_over = |path: PathBuf, line: u32, text: &str| {
        if token.is_cancelled() || !found((path, Hit::new(line, text, query))) {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    };
    let root = &location.root;
    // The lines are handed on until nothing reads them, and then git ends.
    if location.git_dir.is_some()
        && git::grep(
            root,
            query.as_str(),
            query.case(),
            show_ignored,
            token,
            &mut hand_over,
        )
        .is_err()
    {
        return false;
    }
    // The file tree shows the files of a submodule or a repo inside the repo, which git
    // doesn't search (`docs/design.md`, Search in files).
    file_search::find(
        location,
        show_ignored,
        Files::BeyondGitGrep,
        LIMIT,
        token,
        |paths| {
            paths
                .into_iter()
                .try_for_each(|path| {
                    // A file without a match hands nothing over, so the walk looks at the
                    // token before it reads each file.
                    if token.is_cancelled() {
                        return Err(Stop::Cancelled);
                    }
                    search_file(&root.join(&path), query, |line, text| {
                        hand_over(path.clone(), line, text)
                    })
                })
                .is_ok()
        },
    )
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
