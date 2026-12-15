//! The sidebar as a list of entries with a keyboard selection, in one view at a time: the file
//! tree or the changes list. This module is in the pure core: each change takes the sidebar and
//! returns the new one. Listing reads the file system and runs git, so an `Effect::Relist` asks
//! the caller for it, and `set_contents` takes the result.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::command::Platform;
use crate::file_tree;
use crate::git::{Area, Change, Location, RepoStatus};
use crate::pointer::Position;

mod lines;

use lines::ChangesLabel;
pub(crate) use lines::{Line, OPEN_FOLDER_MARK, SHORTEST_CHANGES_LABEL, SelectedLine, ShownEntry};

/// The sidebar's entries, its views, its selection and the letters typed to jump to an entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sidebar {
    location: Option<Location>,
    /// The toolbar draws it on every frame, and the `Arc` lets it take the text without a
    /// copy.
    branch: Option<Arc<str>>,
    changes: Vec<Change>,
    files: Vec<file_tree::Entry>,
    /// The open folders, relative to the root.
    expanded: BTreeSet<PathBuf>,
    show_ignored: bool,
    state: SidebarState,
    /// The selected entry of each view, indexed by `View`, so each view keeps its own.
    selected: [Option<usize>; 2],
    /// The lines of each view, indexed by `View`. Every render of the sidebar reads them, so
    /// they are built again only when the entries or the open folders change
    /// (`docs/rust-standards.md`, "Ownership and speed").
    lines: [Rc<[Line]>; 2],
    /// Built again with `lines`.
    changes_label: ChangesLabel,
    /// The letters typed to jump to an entry, in lower case, and when the last one came.
    typed: String,
    typed_at: Option<Instant>,
    /// What the sidebar says about its root, such as that it can't watch it. A move to
    /// another root removes it.
    message: Option<Arc<str>>,
}

/// How long a pause in typing starts the typed text over.
const TYPING_PAUSE: Duration = Duration::from_secs(1);

/// The two views of the sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum View {
    #[default]
    FileTree = 0,
    ChangesList = 1,
}

const VIEWS: [View; 2] = [View::FileTree, View::ChangesList];

/// Whether the sidebar is shown and which view it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SidebarState {
    /// Whether the sidebar is shown.
    pub(crate) shown: bool,
    /// The view it shows, or showed before it was hidden.
    pub(crate) view: View,
}

impl Default for SidebarState {
    fn default() -> SidebarState {
        SidebarState {
            shown: true,
            view: View::FileTree,
        }
    }
}

/// One entry of the current view, borrowed from the sidebar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Entry<'a> {
    Change(&'a Change),
    File {
        file: &'a file_tree::Entry,
        expanded: bool,
    },
}

/// What Enter opens in the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// A file's preview, by its absolute path.
    File(PathBuf),
    /// A change's diff.
    Change(Change),
}

/// What a key or a press in the sidebar asks of the caller.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Effect {
    None,
    /// The open folders or the ignored setting changed, so the tree must be listed again.
    Relist,
    Open(Target),
    /// A click selected a file or a change, which replaces an open preview.
    Clicked(Target),
    /// A right-click selected an entry, and its context menu opens at this position.
    Menu(Position),
}

/// A press of a mouse button on an entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Left {
        /// Whether the press is on a folder's arrow.
        on_arrow: bool,
        clicks: usize,
    },
    Right {
        at: Position,
    },
}

/// What identifies an entry across listings.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Change(Area, PathBuf),
    File(PathBuf),
}

impl Sidebar {
    /// The root of the folder the sidebar follows, or `None` before the first folder is found.
    pub(crate) fn location(&self) -> Option<&Location> {
        self.location.as_ref()
    }

    /// The open folders, relative to the root.
    pub(crate) fn expanded(&self) -> &BTreeSet<PathBuf> {
        &self.expanded
    }

    /// Whether the file tree shows git-ignored files.
    pub(crate) fn show_ignored(&self) -> bool {
        self.show_ignored
    }

    /// The selected entry of the current view.
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected[self.state.view as usize]
    }

    /// The sidebar with `index` selected in the current view.
    fn with_selected(mut self, index: Option<usize>) -> Sidebar {
        self.selected[self.state.view as usize] = index;
        self
    }

    /// Whether the sidebar is shown and which view it has.
    pub(crate) fn state(&self) -> SidebarState {
        self.state
    }

    /// The sidebar shown or hidden with the view of `state`.
    #[must_use]
    pub(crate) fn set_state(self, state: SidebarState) -> Sidebar {
        Sidebar { state, ..self }
    }

    /// The sidebar shown or hidden with the view it has.
    #[must_use]
    pub(crate) fn set_shown(self, shown: bool) -> Sidebar {
        let state = SidebarState {
            shown,
            ..self.state
        };
        Sidebar { state, ..self }
    }

    /// The view the sidebar has.
    pub(crate) fn view(&self) -> View {
        self.state.view
    }

    /// Switches to another view. It does not show a hidden sidebar.
    #[must_use]
    pub(crate) fn switch_to(self, view: View) -> Sidebar {
        let state = SidebarState { view, ..self.state };
        Sidebar { state, ..self }
    }

    /// How many files the changes list has. A file with staged and unstaged changes is in
    /// the list twice and counts once.
    #[cfg(test)]
    pub(crate) fn changed_files(&self) -> usize {
        lines::changed_files(&self.changes)
    }

    /// The entries of the current view.
    pub(crate) fn entries(&self) -> Vec<Entry<'_>> {
        self.entries_of(self.state.view)
    }

    fn entries_of(&self, view: View) -> Vec<Entry<'_>> {
        match view {
            View::ChangesList => self.changes.iter().map(Entry::Change).collect(),
            View::FileTree => self
                .files
                .iter()
                .map(|file| Entry::File {
                    file,
                    expanded: file.is_folder && self.expanded.contains(&file.path),
                })
                .collect(),
        }
    }

    /// Moves the sidebar to the root of another folder. Returns whether the root changed, in
    /// which case the folders close, the entries go away and the caller lists the new root.
    #[must_use]
    pub(crate) fn follow(self, location: Location) -> (Sidebar, bool) {
        if self.location.as_ref() == Some(&location) {
            return (self, false);
        }
        let followed = Sidebar {
            location: Some(location),
            show_ignored: self.show_ignored,
            state: self.state,
            ..Sidebar::default()
        };
        (followed, true)
    }

    /// Says that the root can't be watched, for `reason`, so files that change on disk don't
    /// show until the sidebar lists the root again.
    #[must_use]
    pub(crate) fn not_watched(self, reason: &str) -> Sidebar {
        let message = format!(
            "Ruta can't watch this folder, so files that change on disk don't show by \
             themselves. {reason}"
        );
        Sidebar {
            message: Some(message.into()),
            ..self
        }
    }

    /// What the sidebar says about its root, which it shows in dim text under its entries.
    /// The sidebar draws it on every frame, and the `Arc` lets it take the text without a copy.
    pub(crate) fn message(&self) -> Option<&Arc<str>> {
        self.message.as_ref()
    }

    /// The branch of the root, or the short hash of a detached HEAD, which the toolbar shows
    /// after the folder. `None` outside a repo and before the first listing.
    pub(crate) fn branch(&self) -> Option<&Arc<str>> {
        self.branch.as_ref()
    }

    /// Takes the branch, the changes and the tree as listed for `location`. A listing for
    /// another root than the one followed now is dropped, and so are entries inside folders
    /// that closed while it ran. The selection of each view stays on the same entry when that
    /// entry is still there.
    #[must_use]
    pub(crate) fn set_contents(
        self,
        location: &Location,
        status: RepoStatus,
        files: Vec<file_tree::Entry>,
    ) -> Sidebar {
        if self.location.as_ref() != Some(location) {
            return self;
        }
        let kept = VIEWS.map(|view| (view, self.selected[view as usize], self.key_in(view)));
        let listed = Sidebar {
            branch: status.branch,
            changes: status.changes,
            files,
            ..self
        }
        .without_closed_entries()
        .relined();
        let selected = kept.map(|(view, index, key)| {
            key.and_then(|key| {
                listed
                    .index_in(view, &key)
                    .or_else(|| listed.clamped_in(view, index))
            })
        });
        Sidebar { selected, ..listed }
    }

    /// Selects the first entry when nothing is selected, for when the keyboard moves in.
    #[must_use]
    pub(crate) fn select_first_if_none(self) -> Sidebar {
        if self.selected().is_some() {
            return self;
        }
        let first = self.clamped(Some(0));
        self.with_selected(first)
    }

    /// Selects the entry at `index` of the current view, when there is one.
    #[must_use]
    fn select_at(self, index: usize) -> Sidebar {
        if index < self.entries().len() {
            self.with_selected(Some(index))
        } else {
            self
        }
    }

    /// Selects the entry at `index` of the current view for a press on it. A double click,
    /// or a click on a folder's arrow, then does what Enter does.
    #[must_use]
    pub(crate) fn press(self, index: usize, press: Press) -> (Sidebar, Effect) {
        let sidebar = self.select_at(index);
        match press {
            Press::Right { at } => (sidebar, Effect::Menu(at)),
            Press::Left { on_arrow, clicks }
                if (on_arrow && sidebar.selected_is_folder()) || clicks >= 2 =>
            {
                sidebar.confirm()
            }
            Press::Left { .. } => {
                let effect = sidebar
                    .selected_target()
                    .map_or(Effect::None, Effect::Clicked);
                (sidebar, effect)
            }
        }
    }

    /// What the selected entry opens, or `None` for a folder and for no selection.
    fn selected_target(&self) -> Option<Target> {
        match self.selected_entry()? {
            Entry::Change(change) => Some(Target::Change(change.clone())),
            Entry::File { file, .. } if file.is_folder => None,
            Entry::File { file, .. } => Some(Target::File(self.absolute(&file.path))),
        }
    }

    /// Whether the selected entry is a folder.
    fn selected_is_folder(&self) -> bool {
        self.selected_folder().is_some()
    }

    /// The sidebar with the entry below the selected one selected. It stops at the last entry.
    #[must_use]
    pub(crate) fn select_next(self) -> Sidebar {
        let next = self.clamped(Some(self.selected().map_or(0, |index| index + 1)));
        self.with_selected(next)
    }

    /// The sidebar with the entry above the selected one selected. It stops at the first entry.
    #[must_use]
    pub(crate) fn select_previous(self) -> Sidebar {
        let previous = self.clamped(Some(
            self.selected().map_or(0, |index| index.saturating_sub(1)),
        ));
        self.with_selected(previous)
    }

    /// Opens a closed folder, or moves into an open one.
    #[must_use]
    pub(crate) fn right(self) -> (Sidebar, Effect) {
        let Some((folder, expanded)) = self.selected_folder() else {
            return (self, Effect::None);
        };
        if !expanded {
            return (self.with_open_folder(folder.path), Effect::Relist);
        }
        let next = self.selected().map(|index| index + 1);
        let into_folder = next
            .and_then(|next| self.entries().get(next).copied())
            .is_some_and(|entry| {
                matches!(entry, Entry::File { file: child, .. }
                    if child.path.parent() == Some(&folder.path))
            });
        if into_folder {
            (self.with_selected(next), Effect::None)
        } else {
            (self, Effect::None)
        }
    }

    /// Closes an open folder, or moves to the folder that holds the selected entry.
    #[must_use]
    pub(crate) fn left(self) -> (Sidebar, Effect) {
        if let Some((folder, true)) = self.selected_folder() {
            return (self.collapse(&folder.path), Effect::None);
        }
        let parent = match self.selected_entry() {
            Some(Entry::File { file, .. }) => file
                .path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(Path::to_path_buf),
            Some(Entry::Change(_)) | None => None,
        };
        let Some(parent) = parent else {
            return (self, Effect::None);
        };
        let index = self.index_in(self.state.view, &Key::File(parent));
        (self.with_selected(index), Effect::None)
    }

    /// Opens the selected change or file, or opens or closes the selected folder.
    #[must_use]
    pub(crate) fn confirm(self) -> (Sidebar, Effect) {
        match self.selected_entry() {
            Some(Entry::Change(change)) => {
                let target = Target::Change(change.clone());
                (self, Effect::Open(target))
            }
            Some(Entry::File {
                file,
                expanded: false,
            }) if file.is_folder => {
                let path = file.path.clone();
                (self.with_open_folder(path), Effect::Relist)
            }
            Some(Entry::File {
                file,
                expanded: true,
            }) => {
                let path = file.path.clone();
                (self.collapse(&path), Effect::None)
            }
            Some(Entry::File { file, .. }) => {
                let target = Target::File(self.absolute(&file.path));
                (self, Effect::Open(target))
            }
            None => (self, Effect::None),
        }
    }

    /// Selects the next entry whose name starts with the text typed so far, ignoring case. A
    /// letter after a pause starts the text over and searches from the entry after the selected
    /// one. A letter that extends the text searches from the selected entry, so it stays
    /// selected while its name still matches.
    #[must_use]
    pub(crate) fn type_text(mut self, text: &str, now: Instant) -> Sidebar {
        let paused = self
            .typed_at
            .is_none_or(|typed_at| now.saturating_duration_since(typed_at) >= TYPING_PAUSE);
        let mut typed = if paused {
            String::new()
        } else {
            std::mem::take(&mut self.typed)
        };
        typed.push_str(&text.to_lowercase());
        let start = match self.selected() {
            Some(index) if paused => index + 1,
            Some(index) => index,
            None => 0,
        };
        let entries = self.entries();
        let found = (0..entries.len())
            .map(|offset| (start + offset) % entries.len())
            .find(|&index| name(&entries[index]).to_lowercase().starts_with(&typed));
        let typed = Sidebar {
            typed,
            typed_at: Some(now),
            ..self
        };
        match found {
            Some(_) => typed.with_selected(found),
            None => typed,
        }
    }

    /// Closes every folder of the file tree. The file tree's selection moves to the entry at
    /// the root that held it, so it stays visible. The changes list keeps its selection.
    #[must_use]
    pub(crate) fn close_all_folders(mut self) -> Sidebar {
        let top = self.key_in(View::FileTree).and_then(|key| match key {
            Key::File(path) => path
                .components()
                .next()
                .map(|first| Key::File(PathBuf::from(first.as_os_str()))),
            Key::Change(..) => None,
        });
        self.expanded.clear();
        let mut closed = self.without_closed_entries().relined();
        closed.selected[View::FileTree as usize] =
            top.and_then(|key| closed.index_in(View::FileTree, &key));
        closed
    }

    /// The sidebar with git-ignored files shown or hidden, and the listing it asks for.
    #[must_use]
    pub(crate) fn toggle_ignored(self) -> (Sidebar, Effect) {
        let show_ignored = !self.show_ignored;
        (
            Sidebar {
                show_ignored,
                ..self
            },
            Effect::Relist,
        )
    }

    /// The absolute path of the selected change or file.
    pub(crate) fn selected_path(&self) -> Option<PathBuf> {
        self.path_of(self.selected()?)
    }

    /// The folder that a new terminal at the selected entry starts in: the entry itself when it
    /// is a folder, and the folder of a file or a change (`docs/design.md`, Mouse).
    pub(crate) fn selected_folder_path(&self) -> Option<PathBuf> {
        let path = self.selected_path()?;
        if self.selected_is_folder() {
            Some(path)
        } else {
            path.parent().map(Path::to_path_buf)
        }
    }

    /// The absolute path of entry `index` of `lines`, the lines that a drag of the entry
    /// started from, or `None` when the sidebar shows other lines now. A listing that came in
    /// during the drag, or a switch of the view, may have put another entry at `index`, and a
    /// drop must not type a path the user didn't drag.
    pub(crate) fn dragged_path(&self, lines: &Rc<[Line]>, index: usize) -> Option<PathBuf> {
        Rc::ptr_eq(lines, self.lines())
            .then(|| self.path_of(index))
            .flatten()
    }

    /// The absolute path of the change or file at `index` of the current view.
    pub(crate) fn path_of(&self, index: usize) -> Option<PathBuf> {
        let path = match self.entries().get(index)? {
            Entry::Change(change) => &change.path,
            Entry::File { file, .. } => &file.path,
        };
        Some(self.absolute(path))
    }

    fn absolute(&self, path: &Path) -> PathBuf {
        match &self.location {
            Some(location) => location.root.join(path),
            None => path.to_path_buf(),
        }
    }

    fn selected_entry(&self) -> Option<Entry<'_>> {
        self.entries().get(self.selected()?).copied()
    }

    /// The selected folder and whether it is open.
    fn selected_folder(&self) -> Option<(file_tree::Entry, bool)> {
        match self.selected_entry()? {
            Entry::File { file, expanded } if file.is_folder => Some((file.clone(), expanded)),
            Entry::File { .. } | Entry::Change(_) => None,
        }
    }

    fn with_open_folder(mut self, folder: PathBuf) -> Sidebar {
        self.expanded.insert(folder);
        self.relined()
    }

    fn collapse(mut self, folder: &Path) -> Sidebar {
        self.expanded.retain(|path| !path.starts_with(folder));
        let view = self.state.view;
        let key = self.key_in(view);
        let collapsed = self.without_closed_entries().relined();
        let Some(key) = key else {
            return collapsed;
        };
        let index = collapsed.index_in(view, &key).or(collapsed.selected());
        collapsed.with_selected(index)
    }

    /// The sidebar without the entries whose folder, or a folder above it, is closed.
    fn without_closed_entries(mut self) -> Sidebar {
        let expanded = &self.expanded;
        self.files.retain(|entry| {
            entry
                .path
                .ancestors()
                .skip(1)
                .filter(|folder| !folder.as_os_str().is_empty())
                .all(|folder| expanded.contains(folder))
        });
        self
    }

    /// What identifies the selected entry of `view` across listings.
    fn key_in(&self, view: View) -> Option<Key> {
        let entries = self.entries_of(view);
        Some(match entries.get(self.selected[view as usize]?)? {
            Entry::Change(change) => Key::Change(change.area, change.path.clone()),
            Entry::File { file, .. } => Key::File(file.path.clone()),
        })
    }

    fn index_in(&self, view: View, key: &Key) -> Option<usize> {
        self.entries_of(view)
            .iter()
            .position(|entry| match (entry, key) {
                (Entry::Change(change), Key::Change(area, path)) => {
                    change.area == *area && change.path == *path
                }
                (Entry::File { file, .. }, Key::File(path)) => file.path == *path,
                (Entry::Change(_), Key::File(_)) | (Entry::File { .. }, Key::Change(..)) => false,
            })
    }

    /// `index` moved into the entries of the current view, or `None` when there are none.
    fn clamped(&self, index: Option<usize>) -> Option<usize> {
        self.clamped_in(self.state.view, index)
    }

    /// `index` moved into the entries of `view`, or `None` when there are none.
    fn clamped_in(&self, view: View, index: Option<usize>) -> Option<usize> {
        let last = self.entries_of(view).len().checked_sub(1)?;
        index.map(|index| index.min(last))
    }
}

/// The name that typing matches: the file or folder name, without the folders above it.
fn name<'a>(entry: &Entry<'a>) -> std::borrow::Cow<'a, str> {
    let path = match entry {
        Entry::Change(change) => &change.path,
        Entry::File { file, .. } => &file.path,
    };
    path.file_name().unwrap_or_default().to_string_lossy()
}

/// A folder as the toolbar shows it on `platform`, with `~` for the `home` folder.
pub(crate) fn folder_label(folder: &Path, home: &Path, platform: Platform) -> String {
    match folder.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~{}{}", platform.separator(), rest.display()),
        Err(_) => folder.display().to_string(),
    }
}

#[cfg(test)]
mod tests;
