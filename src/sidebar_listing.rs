//! The sidebar's entries, kept current with the folder on disk, from `docs/design.md`, section
//! "Sidebar". This module is in the shell. It finds the repo or worktree root of the folder
//! that the window hands it, lists the changes and the file tree of the root off the main
//! thread, and lists again when files change. Outside a repo a change also finds the root
//! again, so a `git init` in the folder shows. It holds no view, so a test runs it on a folder
//! without a window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use gpui::{Context, EventEmitter, Task, prelude::*};

use crate::file_tree;
use crate::git;
use crate::sidebar::{Effect, Sidebar};
use crate::watch;

/// How long the listing waits after a file changes before it lists again, because a change
/// such as a checkout or a build writes many files.
const SETTLE: Duration = Duration::from_millis(150);

/// The changes and the tree of the root are listed again, so a preview of a change reads its
/// diff again (`docs/design.md`, Sidebar).
pub(crate) struct Listed;

/// The sidebar's entries, selection and state, with the listing and the file watcher behind
/// them.
pub(crate) struct SidebarListing {
    sidebar: Sidebar,
    /// The folder the sidebar follows, which may be below the root.
    folder: Option<PathBuf>,
    locating: Option<Task<()>>,
    /// Present while the changes and the tree are listed.
    listing: Option<Task<()>>,
    /// Whether something changed while a listing ran, so it must run again.
    relist_again: bool,
    watcher: Option<notify::RecommendedWatcher>,
    /// Present while the root is watched.
    watching: Option<Task<()>>,
}

impl EventEmitter<Listed> for SidebarListing {}

impl SidebarListing {
    /// A listing that follows no folder yet.
    pub(crate) fn new() -> SidebarListing {
        SidebarListing {
            sidebar: Sidebar::default(),
            folder: None,
            locating: None,
            listing: None,
            relist_again: false,
            watcher: None,
            watching: None,
        }
    }

    /// The entries, the selection and the state.
    pub(crate) fn sidebar(&self) -> &Sidebar {
        &self.sidebar
    }

    /// The folder the sidebar follows, which is the focused terminal's folder.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Moves the sidebar to `folder`, and to its repo or worktree root.
    pub(crate) fn follow(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if self.folder.as_ref() == Some(&folder) {
            return;
        }
        self.folder = Some(folder);
        self.locate(cx);
    }

    /// Finds the repo or worktree root of the folder off the main thread, and moves the
    /// sidebar there when it differs from the root the sidebar shows.
    fn locate(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        self.locating = Some(cx.spawn(async move |this, cx| {
            let location = cx
                .background_spawn(async move { git::locate(&folder) })
                .await;
            // The update fails only once the window is closed, and then nothing shows the
            // sidebar.
            this.update(cx, |this, cx| {
                let (sidebar, moved) = std::mem::take(&mut this.sidebar).follow(location);
                this.sidebar = sidebar;
                if moved {
                    // A listing of the old root would be dropped anyway.
                    this.listing = None;
                    this.relist_again = false;
                    this.watch(cx);
                    this.relist(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Replaces the sidebar with what `change` makes of it.
    pub(crate) fn change(
        &mut self,
        change: impl FnOnce(Sidebar) -> Sidebar,
        cx: &mut Context<Self>,
    ) {
        self.replace(|sidebar| (change(sidebar), ()), cx);
    }

    /// Replaces the sidebar with what `change` makes of it, and lists again when the change
    /// asks for it. Returns the effect, whose other cases the view carries out.
    pub(crate) fn act(
        &mut self,
        change: impl FnOnce(Sidebar) -> (Sidebar, Effect),
        cx: &mut Context<Self>,
    ) -> Effect {
        let effect = self.replace(change, cx);
        if effect == Effect::Relist {
            self.relist(cx);
        }
        effect
    }

    /// Replaces the sidebar with what `change` makes of it, and saves the windows when a
    /// launch would restore the sidebar differently (`docs/design.md`, "Windows and
    /// quitting"). Returns what `change` returns beside the sidebar.
    fn replace<T>(
        &mut self,
        change: impl FnOnce(Sidebar) -> (Sidebar, T),
        cx: &mut Context<Self>,
    ) -> T {
        let before = self.sidebar.state();
        let (sidebar, result) = change(std::mem::take(&mut self.sidebar));
        self.sidebar = sidebar;
        if self.sidebar.state() != before {
            crate::windows::save_soon(cx);
        }
        cx.notify();
        result
    }

    /// Lists the changes and the tree of the root again, off the main thread.
    fn relist(&mut self, cx: &mut Context<Self>) {
        if self.listing.is_some() {
            self.relist_again = true;
            return;
        }
        let Some(location) = self.sidebar.location().cloned() else {
            return;
        };
        let expanded = self.sidebar.expanded().clone();
        let show_ignored = self.sidebar.show_ignored();
        self.listing = Some(cx.spawn(async move |this, cx| {
            let listed = location.clone();
            let (status, files) = cx
                .background_spawn(async move {
                    let status = match listed.git_dir {
                        Some(_) => git::status(&listed.root),
                        None => git::RepoStatus::default(),
                    };
                    (status, file_tree::list(&listed, &expanded, show_ignored))
                })
                .await;
            // The update fails only once the window is closed, and then nothing shows the
            // listing.
            this.update(cx, |this, cx| {
                this.listing = None;
                this.sidebar =
                    std::mem::take(&mut this.sidebar).set_contents(&location, status, files);
                this.watch_open_folders();
                cx.emit(Listed);
                cx.notify();
                if std::mem::take(&mut this.relist_again) {
                    this.relist(cx);
                }
            })
            .ok();
        }));
    }

    /// Watches the root for changes, as `watch::root` says. The watch is set up off the main
    /// thread, because on Linux a recursive watch adds a watch to every folder of the tree,
    /// `target` and `node_modules` too, before it returns.
    fn watch(&mut self, cx: &mut Context<Self>) {
        self.watcher = None;
        self.watching = None;
        let Some(location) = self.sidebar.location().cloned() else {
            return;
        };
        self.watching = Some(cx.spawn(async move |this, cx| {
            let (watcher, mut events) = cx
                .background_spawn({
                    let location = location.clone();
                    async move { watch::root(&location) }
                })
                .await;
            let watcher = match watcher {
                Ok(watcher) => watcher,
                Err(mut error) => {
                    // The sidebar still lists the root when it moves there and when it is
                    // asked to, so only changes on disk go unseen. The message says why, such
                    // as the inotify limit on Linux. It speaks of this folder, so the paths
                    // would only crowd the narrow sidebar.
                    error.paths.clear();
                    let reason = error.to_string();
                    // The update fails only once the window is closed, and then nothing shows
                    // the sidebar or its message.
                    this.update(cx, |this, cx| {
                        this.change(|sidebar| sidebar.not_watched(&reason), cx);
                    })
                    .ok();
                    return;
                }
            };
            // A listing may have finished before the watch was ready, so the open folders
            // are watched here too.
            let ready = this.update(cx, |this, _| {
                this.watcher = Some(watcher);
                this.watch_open_folders();
            });
            if ready.is_err() {
                return;
            }
            let git_dir = location.git_dir;
            // Outside a repo, a change may be a `git init` in the folder, so the folder is
            // located again too, and the sidebar moves to the new repo.
            let outside_repo = git_dir.is_none();
            let on_change = move |this: &mut SidebarListing, cx: &mut Context<SidebarListing>| {
                this.relist(cx);
                if outside_repo {
                    this.locate(cx);
                }
            };
            while let Some(event) = events.next().await {
                if !watch::matters(&event, git_dir.as_deref()) {
                    continue;
                }
                cx.background_executor().timer(SETTLE).await;
                while events.try_recv().is_ok() {}
                if this.update(cx, on_change).is_err() {
                    break;
                }
            }
        }));
    }

    /// Outside a repo, adds a watch on each open folder.
    fn watch_open_folders(&mut self) {
        if let (Some(watcher), Some(location)) = (&mut self.watcher, self.sidebar.location()) {
            watch::open_folders(watcher, location, self.sidebar.expanded());
        }
    }
}

#[cfg(test)]
mod tests;
