//! Watching the file system: the folder of the config file, the folder of the file in the
//! preview, and the root of the sidebar's folder. This module is in the edge layer. Each
//! function starts a `notify` watcher and returns it with the receiver of its events, and the
//! tests of an event say which events the caller acts on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::config::THEMES_FOLDER;
use crate::git::Location;

/// The events of a watcher, as `notify` sends them.
type Events = UnboundedReceiver<notify::Result<notify::Event>>;

/// Watches the folder of the config file at `path`, which it creates when it is missing, with
/// the folder of the theme files in it. It watches the folder rather than the file, because
/// many editors save by writing a new file and renaming it over the old one, and a watch on
/// the old file would stop there. The watch takes in the folders inside, so a folder of theme
/// files that is made later is watched too. When the config file is a link to `target`, as
/// `link_target` finds it, it watches the target's folder too, because `FSEvents` and inotify
/// report a change of the target at the target's path.
///
/// # Errors
///
/// Fails when a folder can't be created or watched.
pub(crate) fn config_folder(
    path: &Path,
    target: Option<&Path>,
) -> (anyhow::Result<RecommendedWatcher>, Events) {
    let (sender, events) = unbounded();
    let start = || -> anyhow::Result<RecommendedWatcher> {
        let folder = crate::config::make_folder(path)?;
        let mut watcher = notify::recommended_watcher(sender)?;
        watcher.watch(folder, RecursiveMode::Recursive)?;
        let outside = target.and_then(Path::parent).filter(|target_folder| {
            std::fs::canonicalize(folder).is_ok_and(|folder| !target_folder.starts_with(folder))
        });
        if let Some(target_folder) = outside {
            watcher
                .watch(target_folder, RecursiveMode::NonRecursive)
                .with_context(|| format!("{} can't be watched", target_folder.display()))?;
        }
        Ok(watcher)
    };
    (start(), events)
}

/// The file that the config file at `path` links to, when it is a link, as in a folder of
/// dotfiles. A link that the user points elsewhere later keeps the target of the launch.
pub(crate) fn link_target(path: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(path).ok()?;
    let own = std::fs::canonicalize(path.parent()?)
        .ok()?
        .join(path.file_name()?);
    (target != own).then_some(target)
}

/// Watches the folder of the file at `path`, which the preview shows. It watches the folder
/// rather than the file for the reason that `config_folder` gives, and so a file that is
/// deleted and written again shows again.
///
/// # Errors
///
/// Fails when the folder can't be watched, such as when it doesn't exist.
pub(crate) fn file_folder(path: &Path) -> (notify::Result<RecommendedWatcher>, Events) {
    let (sender, events) = unbounded();
    let watcher = notify::recommended_watcher(sender).and_then(|mut watcher| {
        watcher.watch(path.parent().unwrap_or(path), RecursiveMode::NonRecursive)?;
        Ok(watcher)
    });
    (watcher, events)
}

/// Waits for the next of `events` that `wanted` accepts, then for the timer that `settle`
/// starts, and drops the events that came in the meantime, because an editor, an agent or a
/// build writes a change in several steps. Returns `false` once the watcher is gone.
pub(crate) async fn next_change<F: Future<Output = ()>>(
    events: &mut Events,
    wanted: impl Fn(&notify::Result<notify::Event>) -> bool,
    settle: impl FnOnce() -> F,
) -> bool {
    loop {
        match events.next().await {
            Some(event) if wanted(&event) => break,
            Some(_) => {}
            None => return false,
        }
    }
    settle().await;
    while events.try_recv().is_ok() {}
    true
}

/// Whether a watcher event may have changed the file at `path`, which the preview shows. An
/// error says nothing about the file, and the preview keeps what it shows then
/// (`docs/design.md`, Sidebar).
pub(crate) fn is_about(event: &notify::Result<notify::Event>, path: &Path) -> bool {
    event.as_ref().is_ok_and(|event| names(event, path))
}

/// Whether a watcher event may have changed the config file at `path`, the file it links to at
/// `target`, or a theme file. An error may hide a change, and reading the files again changes
/// nothing when they are the same, so the settings read them again.
pub(crate) fn may_change_config(
    event: &notify::Result<notify::Event>,
    path: &Path,
    target: Option<&Path>,
) -> bool {
    event.as_ref().map_or(true, |event| {
        names(event, path)
            || target.is_some_and(|target| names(event, target))
            || names_theme_file(event)
    })
}

/// Whether `event` is about the folder of the theme files or a `.toml` file in it. It compares
/// folder names for the reason that `names` gives.
fn names_theme_file(event: &notify::Event) -> bool {
    let is_themes_folder = |path: &Path| path.file_name() == Some(OsStr::new(THEMES_FOLDER));
    event.paths.iter().any(|changed| {
        let is_theme_file = changed.extension() == Some(OsStr::new("toml"))
            && changed.parent().is_some_and(is_themes_folder);
        is_theme_file || is_themes_folder(changed)
    })
}

/// Whether `event` may be about the file at `path`. A rename carries both paths, and
/// `FSEvents` reports resolved paths, so this compares file names.
fn names(event: &notify::Event, path: &Path) -> bool {
    event.need_rescan()
        || event
            .paths
            .iter()
            .any(|changed| changed.file_name() == path.file_name())
}

/// Watches the root of `location`. In a repo the watch covers the whole tree and the git dir,
/// which a linked worktree keeps outside the tree, so `git add` and `git commit` show too.
/// Outside a repo, such as in the home folder, only the root is watched, and
/// `open_folders` adds the open folders.
///
/// # Errors
///
/// Fails when a folder can't be watched.
pub(crate) fn root(location: &Location) -> (notify::Result<RecommendedWatcher>, Events) {
    let (sender, events) = unbounded();
    let watcher = notify::recommended_watcher(sender).and_then(|mut watcher| {
        match &location.git_dir {
            Some(git_dir) => {
                watcher.watch(&location.root, RecursiveMode::Recursive)?;
                if !git_dir.starts_with(&location.root) {
                    watcher.watch(git_dir, RecursiveMode::NonRecursive)?;
                }
            }
            None => watcher.watch(&location.root, RecursiveMode::NonRecursive)?,
        }
        Ok(watcher)
    });
    (watcher, events)
}

/// Outside a repo, adds a watch on each open folder, given relative to the root.
pub(crate) fn open_folders<'a>(
    watcher: &mut RecommendedWatcher,
    location: &Location,
    folders: impl IntoIterator<Item = &'a PathBuf>,
) {
    if location.git_dir.is_some() {
        return;
    }
    for folder in folders {
        // A folder that can't be watched still shows, and only its changes go unseen until
        // the next listing.
        let _ = watcher.watch(&location.root.join(folder), RecursiveMode::NonRecursive);
    }
}

/// Whether a watcher event may change what the sidebar shows. Git writes lock files and
/// objects in its git dir all the time, and neither changes the status on its own. A lock
/// file in the work tree, such as `Cargo.lock`, is a file like any other.
pub(crate) fn matters(event: &notify::Result<notify::Event>, git_dir: Option<&Path>) -> bool {
    // An error, such as a folder in the tree that inotify can't watch, may hide a change, so
    // the sidebar lists again. The error itself changes nothing the sidebar could show.
    let Ok(event) = event else {
        return true;
    };
    if event.need_rescan() || event.paths.is_empty() {
        return true;
    }
    event.paths.iter().any(|path| {
        let Some(git_dir) = git_dir.filter(|git_dir| path.starts_with(git_dir)) else {
            return true;
        };
        let is_lock = path
            .extension()
            .is_some_and(|extension| extension == "lock");
        let in_store =
            path.starts_with(git_dir.join("objects")) || path.starts_with(git_dir.join("logs"));
        !is_lock && !in_store
    })
}

#[cfg(test)]
mod tests;
