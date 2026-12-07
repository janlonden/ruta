//! Reading the output of the `git` binary into locations and changes. This module is in the
//! pure core, and `git.rs` in the edge runs git and hands over the output.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where the file tree of a folder is rooted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Location {
    /// The root of the repo or worktree, or the folder itself outside a repo.
    pub(crate) root: PathBuf,
    /// The repo's git dir. A linked worktree has its own, outside the worktree.
    pub(crate) git_dir: Option<PathBuf>,
}

/// Which list of the changes a change belongs to. A file with staged and unstaged changes is
/// in both lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Area {
    Staged,
    Unstaged,
    Untracked,
}

/// One changed file of the changes list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Change {
    /// Whether the change is staged, unstaged or untracked.
    pub(crate) area: Area,
    /// Relative to the root.
    pub(crate) path: PathBuf,
    /// The letter of `git status`: `M`, `A`, `D`, `R`, `C`, `T`, `U` for a conflict, or `?`
    /// for an untracked file.
    pub(crate) status: char,
    /// The old path of a rename or copy.
    pub(crate) from: Option<PathBuf>,
    /// The added and removed lines, or `None` for a binary file.
    pub(crate) lines: Option<(u32, u32)>,
}

/// What `git status` says about a repo or worktree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RepoStatus {
    /// The checked-out branch, or the short hash of a detached HEAD. `None` outside a repo.
    pub(crate) branch: Option<Arc<str>>,
    /// The staged, unstaged and untracked changes.
    pub(crate) changes: Vec<Change>,
}

/// How many characters of a commit hash the toolbar shows for a detached HEAD, as git's
/// `--short` does in a small repo.
pub(crate) const SHORT_HASH: usize = 7;

/// Reads the branch from the `# branch.oid` and `# branch.head` headers of
/// `git status --porcelain=v2 --branch -z`. A detached HEAD gives the short hash of its
/// commit. A branch without commits yet has its name.
pub(super) fn parse_branch(output: &[u8]) -> Option<Arc<str>> {
    let header = |name: &str| {
        output.split(|&byte| byte == 0).find_map(|record| {
            let value = record.strip_prefix(b"# ")?.strip_prefix(name.as_bytes())?;
            Some(String::from_utf8_lossy(value.strip_prefix(b" ")?).into_owned())
        })
    };
    match header("branch.head")?.as_str() {
        "(detached)" => {
            let oid = header("branch.oid")?;
            Some(oid.chars().take(SHORT_HASH).collect::<String>().into())
        }
        head => Some(head.into()),
    }
}

/// Reads the root and the git dir from `git rev-parse --show-toplevel --git-dir`, one per
/// line, or `None` when the output has fewer lines. The paths keep their bytes, because
/// `git -C` and the read of the tree need the exact folder.
pub(super) fn parse_location(output: &[u8]) -> Option<Location> {
    let mut lines = output.split(|&byte| byte == b'\n');
    let (root, git_dir) = (lines.next()?, lines.next()?);
    if git_dir.is_empty() {
        return None;
    }
    Some(Location {
        root: path_from(root),
        git_dir: Some(path_from(git_dir)),
    })
}

/// Reads `git status --porcelain=v2 -z`. The line counts are left empty.
pub(super) fn parse_status(output: &[u8]) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut fields = output.split(|&byte| byte == 0);
    let change = |area, path: &[u8], status: u8| Change {
        area,
        path: path_from(path),
        status: status as char,
        from: None,
        lines: None,
    };
    while let Some(record) = fields.next() {
        let parts: Vec<&[u8]> = match record.first() {
            Some(b'1') => record.splitn(9, |&byte| byte == b' ').collect(),
            Some(b'2') => record.splitn(10, |&byte| byte == b' ').collect(),
            Some(b'u') => record.splitn(11, |&byte| byte == b' ').collect(),
            Some(b'?') => {
                changes.push(change(Area::Untracked, &record[2..], b'?'));
                continue;
            }
            _ => continue,
        };
        let (Some(xy), Some(path)) = (parts.get(1), parts.last()) else {
            continue;
        };
        let from = (record[0] == b'2')
            .then(|| fields.next().map(path_from))
            .flatten();
        if record[0] == b'u' {
            changes.push(change(Area::Unstaged, path, b'U'));
            continue;
        }
        if xy[0] != b'.' {
            let mut staged = change(Area::Staged, path, xy[0]);
            staged.from = from;
            changes.push(staged);
        }
        if xy[1] != b'.' {
            changes.push(change(Area::Unstaged, path, xy[1]));
        }
    }
    changes
}

/// Reads `git diff --numstat -z` into the added and removed lines of each path, `None` for a
/// binary file. A conflicted path appears more than once, and its last record counts.
pub(super) fn parse_numstat(output: &[u8]) -> HashMap<PathBuf, Option<(u32, u32)>> {
    let mut lines = HashMap::new();
    let mut fields = output.split(|&byte| byte == 0);
    while let Some(record) = fields.next() {
        let mut parts = record.splitn(3, |&byte| byte == b'\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // A rename has an empty path, followed by the old and the new path.
        let path = if path.is_empty() {
            let _from = fields.next();
            match fields.next() {
                Some(to) => to,
                None => continue,
            }
        } else {
            path
        };
        let number = |field: &[u8]| std::str::from_utf8(field).ok()?.parse().ok();
        lines.insert(path_from(path), number(added).zip(number(removed)));
    }
    lines
}

/// The path, the line number and the text of a line of `git grep -n -z`, which ends the path
/// and the number with a NUL. A line that isn't UTF-8 has its other bytes replaced.
pub(super) fn parse_grep_line(record: &[u8]) -> Option<(PathBuf, u32, Cow<'_, str>)> {
    let mut parts = record.splitn(3, |&byte| byte == 0);
    let path = parts.next()?;
    let line = std::str::from_utf8(parts.next()?).ok()?.parse().ok()?;
    let text = String::from_utf8_lossy(parts.next()?);
    Some((path_from(path), line, text))
}

/// A path from the bytes that git writes. On Unix they need not be UTF-8. Git for Windows
/// writes UTF-8 with `/` between folders, which becomes `\`, as Windows writes a path.
pub(super) fn path_from(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(bytes).into()
    }
    // A root from git is then the same text as the folder from Windows, and a path is
    // written one way in the sidebar, the file search and a copied path
    // (`docs/design.md`, Platforms and distribution).
    #[cfg(windows)]
    {
        String::from_utf8_lossy(bytes).replace('/', "\\").into()
    }
}

/// The bytes that git reads as `path`: its exact bytes on Unix, and UTF-8 with `/` between
/// folders on Windows, as git writes a path.
pub(super) fn path_bytes(path: &Path) -> Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(path.as_os_str().as_bytes())
    }
    #[cfg(windows)]
    {
        Cow::Owned(to_git_path(path).into_bytes())
    }
}

/// `path` as an argument to git. On Windows its folders are joined with `/` again, because
/// `git diff --no-index` writes a path as it was given, so `sub\new.txt` would show in the
/// diff's header with a `\` that git itself never writes.
pub(super) fn path_arg(path: &Path) -> std::ffi::OsString {
    #[cfg(unix)]
    {
        path.as_os_str().to_owned()
    }
    #[cfg(windows)]
    {
        to_git_path(path).into()
    }
}

/// `path` in UTF-8 with `/` between folders, as git on Windows writes a path.
#[cfg(windows)]
fn to_git_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// How many bytes at the start of a file git reads to tell whether the file is binary.
const BINARY_CHECK_BYTES: usize = 8000;

/// Whether `bytes`, which begin `start` bytes into a file, make the file binary. A NUL byte
/// in the first 8000 bytes does, as in git.
pub(crate) fn marks_binary(bytes: &[u8], start: usize) -> bool {
    let checked = BINARY_CHECK_BYTES.saturating_sub(start).min(bytes.len());
    bytes[..checked].contains(&0)
}
