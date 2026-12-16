//! Watching the file system: the folder of the config file, the folder of the file in the
//! preview, and the root of the sidebar's folder. This module is in the edge layer. Each
//! watch starts a `notify` watcher and returns it with the receiver of its events, and the
//! tests of an event say which events the caller acts on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Context as _;
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::config::THEMES_FOLDER;
use crate::git::Location;

/// The events of a watcher, as `notify` sends them.
type Events = UnboundedReceiver<notify::Result<notify::Event>>;

/// The watcher of the folder of a file, or why it didn't start, with the receiver of its events.
pub(crate) type FileWatch = (notify::Result<RecommendedWatcher>, Events);

/// The watch of the folder of the config file, with the folder of the theme files in it, and of
/// the folders of its links. It watches the folder rather than the file, because many editors
/// save by writing a new file and renaming it over the old one, and a watch on the old file
/// would stop there. The watch takes in the folders inside, so a folder of theme files that is
/// made later is watched too.
pub(crate) struct ConfigWatch {
    /// The path of the config file.
    path: PathBuf,
    /// The watcher, or `None` when it didn't start, and then no event comes.
    watcher: Option<RecommendedWatcher>,
    /// The links of the config file and of the theme files, as the last follow found them.
    links: Links,
    /// The folders of `links` that are watched.
    folders: Vec<PathBuf>,
}

impl ConfigWatch {
    /// Watches the folder of the config file at `path`, which it makes when it is missing, and
    /// the folders of its links. Returns the watch with the receiver of its events and why a
    /// folder isn't watched.
    pub(crate) fn start(path: &Path) -> (ConfigWatch, Events, Vec<anyhow::Error>) {
        let (sender, events) = unbounded();
        let watcher = crate::config::make_folder(path).and_then(|folder| {
            let mut watcher = notify::recommended_watcher(sender)?;
            watcher
                .watch(folder, RecursiveMode::Recursive)
                .with_context(|| format!("{} can't be watched", folder.display()))?;
            Ok(watcher)
        });
        let (watcher, problem) = match watcher {
            Ok(watcher) => (Some(watcher), None),
            Err(error) => (None, Some(error)),
        };
        let mut watch = ConfigWatch {
            path: path.to_path_buf(),
            watcher,
            links: Links::default(),
            folders: Vec::new(),
        };
        let problems = problem.into_iter().chain(watch.follow_links()).collect();
        (watch, events, problems)
    }

    /// Finds the links again, because the user may point a link elsewhere at any time, and
    /// moves the watches of their folders. Returns why a folder isn't watched. A folder that
    /// can't be watched doesn't stop the watch of the others, and the next follow tries it
    /// again.
    pub(crate) fn follow_links(&mut self) -> Vec<anyhow::Error> {
        let links = Links::find(&self.path);
        self.follow(links)
    }

    /// Moves the watches of the folders of the links to the folders of `links`. The watches
    /// are non-recursive, because a link names one file or the one folder of the theme files.
    fn follow(&mut self, links: Links) -> Vec<anyhow::Error> {
        let Some(watcher) = &mut self.watcher else {
            return Vec::new();
        };
        let config_folder = self
            .path
            .parent()
            .and_then(|folder| std::fs::canonicalize(folder).ok());
        let wanted = links.folders(config_folder.as_deref());
        for folder in self
            .folders
            .iter()
            .filter(|folder| !wanted.contains(&folder.as_path()))
        {
            // A folder that is gone has no watch left to remove, and a watch that stays only
            // reloads the settings once more.
            let _ = watcher.unwatch(folder);
        }
        let followed: Vec<(&Path, anyhow::Result<()>)> = wanted
            .into_iter()
            .map(|folder| {
                let result = if self.folders.iter().any(|old| old == folder) {
                    Ok(())
                } else {
                    watcher
                        .watch(folder, RecursiveMode::NonRecursive)
                        .with_context(|| format!("{} can't be watched", folder.display()))
                };
                (folder, result)
            })
            .collect();
        let folders = followed
            .iter()
            .filter(|(_, result)| result.is_ok())
            .map(|(folder, _)| folder.to_path_buf())
            .collect();
        let problems = followed
            .into_iter()
            .filter_map(|(_, result)| result.err())
            .collect();
        self.folders = folders;
        self.links = links;
        problems
    }

    /// Whether a watcher event may have changed the config file, a theme file, or a file that
    /// one of them links to. An error may hide a change, and reading the files again changes
    /// nothing when they are the same, so the settings read them again.
    pub(crate) fn may_change(&self, event: &notify::Result<notify::Event>) -> bool {
        may_change_config(event, &self.path, &self.links)
    }
}

/// The files and the folder outside the config folder that the config file and the theme files
/// link to, as in a folder of dotfiles. `FSEvents` and inotify report a change of a link's
/// target at the target's path, so the watch of the config folder takes in their folders too.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Links {
    /// The targets of the config file and of the theme files that are links.
    files: Vec<PathBuf>,
    /// The target of the folder of the theme files, when it is a link.
    themes_folder: Option<PathBuf>,
}

impl Links {
    /// The links of the config file at `path` and of the theme files next to it, as they are
    /// now. The user may point a link elsewhere at any time, so the watch finds them again
    /// after each change.
    pub(crate) fn find(path: &Path) -> Links {
        let themes = path.with_file_name(THEMES_FOLDER);
        // A themes folder that can't be read has no theme files for the settings either, and
        // its next change finds the links again.
        let theme_files = std::fs::read_dir(&themes).into_iter().flatten().flatten();
        let files = std::iter::once(path.to_path_buf())
            .chain(
                theme_files
                    .map(|entry| entry.path())
                    .filter(|file| file.extension() == Some(OsStr::new("toml"))),
            )
            .filter_map(|file| link_target(&file))
            .collect();
        Links {
            files,
            themes_folder: link_target(&themes),
        }
    }

    /// The folders that a watch of the config folder at `config_folder` doesn't take in.
    fn folders(&self, config_folder: Option<&Path>) -> Vec<&Path> {
        let mut folders: Vec<&Path> = self
            .files
            .iter()
            .filter_map(|file| file.parent())
            .chain(self.themes_folder.as_deref())
            .filter(|folder| config_folder.is_none_or(|config| !folder.starts_with(config)))
            .collect();
        folders.sort_unstable();
        folders.dedup();
        folders
    }
}

/// The file or folder that `path` links to, when it is a link.
fn link_target(path: &Path) -> Option<PathBuf> {
    let target = std::fs::canonicalize(path).ok()?;
    let own = std::fs::canonicalize(path.parent()?)
        .ok()?
        .join(path.file_name()?);
    (target != own).then_some(target)
}

/// Watches the folder of the file at `path`, which the preview shows. It watches the folder
/// rather than the file for the reason that `ConfigWatch` gives, and so a file that is
/// deleted and written again shows again.
///
/// # Errors
///
/// Fails when the folder can't be watched, such as when it doesn't exist.
pub(crate) fn file_folder(path: &Path) -> FileWatch {
    let (sender, events) = unbounded();
    let watcher = notify::recommended_watcher(sender).and_then(|mut watcher| {
        watcher.watch(path.parent().unwrap_or(path), RecursiveMode::NonRecursive)?;
        Ok(watcher)
    });
    (watcher, events)
}

/// The modification time and size of a file, which tell whether it changed while no watch was
/// ready. They miss a write that keeps the size and falls in the same step of the file system's
/// clock as the write before it, and a write after which a program sets the old time again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    /// `None` when the system has no modification time for the file.
    modified: Option<SystemTime>,
    size: u64,
}

impl FileStamp {
    /// The stamp of the file at `path`, or of the target of a link there. It is `None` when the
    /// file is missing or its folder can't be read.
    pub(crate) fn read(path: &Path) -> Option<FileStamp> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(FileStamp {
            modified: metadata.modified().ok(),
            size: metadata.len(),
        })
    }
}

/// Waits for the next of `events` that `wanted` accepts, and then until the change settles on
/// the timer that `timer` starts. Returns `false` once the watcher is gone.
pub(crate) async fn next_change<F: Future<Output = ()>>(
    events: &mut Events,
    wanted: impl Fn(&notify::Result<notify::Event>) -> bool,
    timer: impl FnOnce() -> F,
) -> bool {
    loop {
        match events.next().await {
            Some(event) if wanted(&event) => break,
            Some(_) => {}
            None => return false,
        }
    }
    settle(events, timer).await;
    true
}

/// Waits for the timer that `timer` starts after a change, and drops the events that came in the
/// meantime, because an editor, an agent or a build writes a change in several steps.
pub(crate) async fn settle<F: Future<Output = ()>>(events: &mut Events, timer: impl FnOnce() -> F) {
    timer().await;
    while events.try_recv().is_ok() {}
}

/// Whether a watcher event may have changed the file at `path`, which the preview shows. An
/// error says nothing about the file, and the preview keeps what it shows then
/// (`docs/design.md`, Sidebar).
pub(crate) fn is_about(event: &notify::Result<notify::Event>, path: &Path) -> bool {
    event.as_ref().is_ok_and(|event| names(event, path))
}

/// Whether a watcher event may have changed the config file at `path`, a theme file, or a file
/// of `links`.
fn may_change_config(event: &notify::Result<notify::Event>, path: &Path, links: &Links) -> bool {
    event.as_ref().map_or(true, |event| {
        names(event, path)
            || links.files.iter().any(|target| names(event, target))
            || names_theme_file(event, links.themes_folder.as_deref())
    })
}

/// Whether `event` is about the folder of the theme files or a `.toml` file in it, where that
/// folder may be the target of the link `themes_folder`. It compares folder names for the
/// reason that `names` gives.
fn names_theme_file(event: &notify::Event, themes_folder: Option<&Path>) -> bool {
    let is_themes_folder = |path: &Path| {
        path.file_name() == Some(OsStr::new(THEMES_FOLDER))
            || themes_folder.is_some_and(|target| path.file_name() == target.file_name())
    };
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
