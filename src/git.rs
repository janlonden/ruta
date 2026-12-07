//! The questions that the sidebar asks of the `git` binary. This module is in the edge
//! layer: it runs git and reads files, and `git/parse.rs` in the core reads git's output.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use parse::{
    parse_branch, parse_grep_line, parse_location, parse_numstat, parse_status, path_arg,
    path_bytes, path_from,
};

use crate::search_in_files::Case;

mod parse;

#[cfg(test)]
pub(crate) use parse::SHORT_HASH;

pub(crate) use parse::{Area, Change, Location, RepoStatus, marks_binary};

/// Where the file tree of `folder` is rooted: the repo or worktree that holds it, or the
/// folder itself outside a repo.
pub(crate) fn locate(folder: &Path) -> Location {
    let outside = || Location {
        root: folder.to_path_buf(),
        git_dir: None,
    };
    // Inside `.git` itself, or outside a repo, git exits with an error.
    let Some(output) = run(
        folder,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
        ],
    ) else {
        return outside();
    };
    parse_location(&output).unwrap_or_else(outside)
}

/// The branch of `root`, and its staged, unstaged and untracked changes, in that order and
/// each sorted by path. Outside a repo, or when git fails, there is no branch and there are
/// no changes.
pub(crate) fn status(root: &Path) -> RepoStatus {
    let Some(status) = run(
        root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--find-renames",
        ],
    ) else {
        return RepoStatus::default();
    };
    let numstat = |cached: bool| {
        let mut args = vec!["diff", "--numstat", "-z", "--find-renames", "--no-ext-diff"];
        if cached {
            args.push("--cached");
        }
        run(root, &args).map_or_else(HashMap::new, |output| parse_numstat(&output))
    };
    let staged_lines = numstat(true);
    let unstaged_lines = numstat(false);
    let mut changes: Vec<Change> = parse_status(&status)
        .into_iter()
        .map(|change| Change {
            lines: match change.area {
                Area::Staged => staged_lines.get(&change.path).copied().flatten(),
                Area::Unstaged => unstaged_lines.get(&change.path).copied().flatten(),
                Area::Untracked => count_lines(&root.join(&change.path)),
            },
            ..change
        })
        .collect();
    changes.sort_by(|a, b| (a.area, &a.path).cmp(&(b.area, &b.path)));
    RepoStatus {
        branch: parse_branch(&status),
        changes,
    }
}

/// The lines of an untracked file, or `None` when `marks_binary` finds it binary. A last line
/// without a newline counts.
fn count_lines(path: &Path) -> Option<(u32, u32)> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buffer = vec![0; 64 * 1024];
    let (mut lines, mut read_total, mut last) = (0u32, 0usize, b'\n');
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        let chunk = &buffer[..read];
        if marks_binary(chunk, read_total) {
            return None;
        }
        read_total += read;
        // The bytecount crate is faster, but one count per chunk doesn't need a dependency.
        #[allow(clippy::naive_bytecount)]
        let newlines = chunk.iter().filter(|&&byte| byte == b'\n').count();
        lines += newlines as u32;
        last = chunk[read - 1];
    }
    if last != b'\n' {
        lines += 1;
    }
    Some((lines, 0))
}

/// The unified diff of one change, against the index for an unstaged change, against HEAD
/// for a staged one, and against nothing for an untracked file. Empty when git fails.
pub(crate) fn diff(root: &Path, change: &Change) -> String {
    let mut command = command(root);
    command.args(["diff", "--no-color", "--no-ext-diff", "--find-renames"]);
    match change.area {
        Area::Staged => command.arg("--cached"),
        Area::Unstaged => &mut command,
        Area::Untracked => command.args(["--no-index", "/dev/null"]),
    };
    command.arg("--").arg(path_arg(&change.path));
    if let Some(from) = &change.from {
        command.arg(path_arg(from));
    }
    // `--no-index` exits with 1 when the files differ, which is the answer here.
    match command.output() {
        Ok(output) if output.status.code().is_some_and(|code| code <= 1) => {
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
        _ => String::new(),
    }
}

/// Which of `paths`, relative to `root`, git ignores. Tracked files are never ignored.
///
/// # Panics
///
/// Never in practice. The child's stdin is piped on the lines above.
pub(crate) fn ignored(root: &Path, paths: &[PathBuf]) -> HashSet<PathBuf> {
    let input = paths.iter().fold(Vec::new(), |mut input, path| {
        input.extend_from_slice(&path_bytes(path));
        input.push(0);
        input
    });
    let child = command(root)
        .args(["check-ignore", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return HashSet::new();
    };
    // Writing from another thread keeps a full stdout pipe from blocking the write.
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output();
    // A failed write leaves git's answer short, and the output below is what there is.
    let _ = writer.join();
    // check-ignore exits with 1 when no path is ignored.
    match output {
        Ok(output) if output.status.code().is_some_and(|code| code <= 1) => output
            .stdout
            .split(|&byte| byte == 0)
            .filter(|path| !path.is_empty())
            .map(path_from)
            .collect(),
        _ => HashSet::new(),
    }
}

/// Hands each tracked and untracked file under `root` to `each`, relative to `root`, as git
/// reads them. Ignored files come too when `show_ignored` is set. Stops, and ends git, at the
/// first error from `each`, and returns it. When git fails, the files so far are all there is.
///
/// # Errors
///
/// Returns the first error from `each`. A failure of git itself is not an error.
///
/// # Panics
///
/// Never in practice. The child's stdout is piped on the lines above.
pub(crate) fn list_files<E>(
    root: &Path,
    show_ignored: bool,
    mut each: impl FnMut(PathBuf) -> Result<(), E>,
) -> Result<(), E> {
    let mut command = command(root);
    command.args(["ls-files", "-z", "--cached", "--others", "--deduplicate"]);
    if !show_ignored {
        command.arg("--exclude-standard");
    }
    let Ok(mut child) = command.stdout(Stdio::piped()).spawn() else {
        return Ok(());
    };
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut result = Ok(());
    for record in std::io::BufReader::new(stdout).split(0) {
        let Ok(record) = record else {
            break;
        };
        result = each(path_from(&record));
        if result.is_err() {
            // git may have ended already, and the wait below reaps it either way.
            let _ = child.kill();
            break;
        }
    }
    // The wait only reaps the child. Its exit status changes nothing, as the doc says.
    let _ = child.wait();
    result
}

/// Hands each line of the tracked and untracked files under `root` that has `query` to
/// `each`, with its path relative to `root`, its line number and its text, as `git grep`
/// finds them, one file after another. Ignored files are searched too when `show_ignored`
/// is set, and binary files never. Stops, and ends git, at the first error from `each`, and
/// returns it. When git fails, the lines so far are all there is.
///
/// # Errors
///
/// Returns the first error from `each`. A failure of git itself is not an error.
///
/// # Panics
///
/// Never in practice. The child's stdout is piped on the lines above.
pub(crate) fn grep<E>(
    root: &Path,
    query: &str,
    case: Case,
    show_ignored: bool,
    mut each: impl FnMut(PathBuf, u32, &str) -> Result<(), E>,
) -> Result<(), E> {
    let mut command = command(root);
    // `-z` ends the path and the line number with a NUL, and `-F` reads the query as plain
    // text, whatever `grep.patternType` the user's git config sets.
    command.args(["grep", "--untracked", "-I", "-n", "-z", "--no-color", "-F"]);
    if case == Case::Ignored {
        command.arg("-i");
    }
    if show_ignored {
        command.arg("--no-exclude-standard");
    }
    command.arg("-e").arg(query);
    let Ok(mut child) = command.stdout(Stdio::piped()).spawn() else {
        return Ok(());
    };
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut result = Ok(());
    for record in std::io::BufReader::new(stdout).split(b'\n') {
        let Ok(record) = record else {
            break;
        };
        let Some((path, line, text)) = parse_grep_line(&record) else {
            continue;
        };
        result = each(path, line, &text);
        if result.is_err() {
            // git may have ended already, and the wait below reaps it either way.
            let _ = child.kill();
            break;
        }
    }
    // The wait only reaps the child. Its exit status changes nothing, as the doc says: git
    // exits with 1 when no line matches.
    let _ = child.wait();
    result
}

/// A git command in `folder`. `GIT_OPTIONAL_LOCKS=0` keeps `git status` from writing the
/// index, which the watcher would report as a change.
fn command(folder: &Path) -> Command {
    let mut command = crate::process::background_command("git");
    command.arg("-C").arg(folder).env("GIT_OPTIONAL_LOCKS", "0");
    command
}

/// The output of a git command that succeeded.
fn run(folder: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = command(folder).args(args).output().ok()?;
    output.status.success().then_some(output.stdout)
}

#[cfg(test)]
mod tests;
