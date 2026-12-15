//! The lines that the sidebar shows: a heading above each area of the changes list, and what
//! each entry shows. This module is in the pure core.

use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use super::{Entry, Sidebar, VIEWS, View};
use crate::git::{Area, Change};

/// The mark before an open folder's name. Its width sets the file tree's indent, because a
/// folder's children start under the folder's name.
pub(crate) const OPEN_FOLDER_MARK: &str = "▾";

/// One line of the sidebar's list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Heading(&'static str),
    /// The entry at `index` of the current view.
    Entry {
        index: usize,
        shown: ShownEntry,
    },
}

/// Where the selected entry is drawn: its view, and its position among that view's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SelectedLine {
    pub(crate) view: View,
    pub(crate) line: usize,
}

impl SelectedLine {
    /// The line the list scrolls to when the selection went from `before` to `after`, or
    /// `None` when it stays where it was. A key, a click or a listing that moves the selected
    /// entry to another line scrolls the list. A listing that leaves it on its line keeps the
    /// scroll that the wheel set, so the list doesn't jump back while a build writes files
    /// (`docs/design.md`, Sidebar).
    #[must_use]
    pub(crate) fn scroll_target(
        before: Option<SelectedLine>,
        after: Option<SelectedLine>,
    ) -> Option<usize> {
        after
            .filter(|after| before != Some(*after))
            .map(|after| after.line)
    }
}

/// What an entry shows. The texts are shared, because the sidebar draws its rows on every
/// frame, a hot path, and a view takes them without a copy.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShownEntry {
    /// How deep a file lies in the tree. A change has depth 0.
    pub(crate) depth: usize,
    /// The status letter of a change, or the chevron of a folder.
    pub(crate) mark: Arc<str>,
    /// Whether the entry is a folder.
    pub(crate) is_folder: bool,
    /// The file's name in the file tree, or the change's path, as a drag shows it.
    pub(crate) text: Arc<str>,
    /// The file's name, which the row shows first.
    pub(crate) name: Arc<str>,
    /// What the row shows dim after a change's name: its folder, and the old path of a
    /// renamed change. `None` in the file tree and for a change at the root
    /// (`docs/design.md`, Sidebar).
    pub(crate) folder_and_old_path: Option<Arc<str>>,
    /// The added and removed lines of a change.
    pub(crate) lines: Option<LineCounts>,
    /// An ignored file is dim.
    pub(crate) dim: bool,
}

/// The added and removed lines of a change, as the changes list shows them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineCounts {
    /// The added lines after a plus sign, such as `+12`.
    pub(crate) added: Arc<str>,
    /// The removed lines after a minus sign, such as `−3`.
    pub(crate) removed: Arc<str>,
}

impl Sidebar {
    /// The lines of the current view, with a heading above the staged, the unstaged and the
    /// untracked changes. They stay the same when the selection moves.
    pub(crate) fn lines(&self) -> &Rc<[Line]> {
        &self.lines[self.state.view as usize]
    }

    /// The toolbar's label of the changes list.
    pub(crate) fn changes_label(&self) -> &Arc<str> {
        &self.changes_label.0
    }

    /// The view and the position among its `lines` of the selected entry, which the list
    /// scrolls to.
    pub(crate) fn selected_line(&self) -> Option<SelectedLine> {
        let selected = self.selected()?;
        let line = self
            .lines()
            .iter()
            .position(|line| matches!(line, Line::Entry { index, .. } if *index == selected))?;
        Some(SelectedLine {
            view: self.view(),
            line,
        })
    }

    /// The sidebar with the lines of both views and the label of the changes list built
    /// again from its entries and open folders.
    #[must_use]
    pub(super) fn relined(self) -> Sidebar {
        let lines = VIEWS.map(|view| self.lines_of(view));
        let changes_label = ChangesLabel::of(&self.changes);
        Sidebar {
            lines,
            changes_label,
            ..self
        }
    }

    fn lines_of(&self, view: View) -> Rc<[Line]> {
        self.entries_of(view)
            .iter()
            .enumerate()
            .scan(None, |last_heading, (index, entry)| {
                let heading = match entry {
                    Entry::Change(change) => Some(heading(change.area)),
                    Entry::File { .. } => None,
                };
                let new_heading = heading.filter(|heading| *last_heading != Some(*heading));
                *last_heading = heading.or(*last_heading);
                let line = Line::Entry {
                    index,
                    shown: shown_entry(entry),
                };
                Some(new_heading.map(Line::Heading).into_iter().chain([line]))
            })
            .flatten()
            .collect()
    }
}

fn shown_entry(entry: &Entry) -> ShownEntry {
    match entry {
        Entry::Change(change) => ShownEntry {
            depth: 0,
            mark: change.status.to_string().into(),
            is_folder: false,
            text: match &change.from {
                Some(from) => format!("{} → {}", from.display(), change.path.display()).into(),
                None => change.path.display().to_string().into(),
            },
            name: file_name(&change.path),
            folder_and_old_path: folder_and_old_path(change),
            lines: change.lines.map(|(added, removed)| LineCounts {
                added: format!("+{added}").into(),
                removed: format!("−{removed}").into(),
            }),
            dim: false,
        },
        Entry::File { file, expanded } => {
            let name = file_name(&file.path);
            ShownEntry {
                depth: file.depth,
                mark: match (file.is_folder, expanded) {
                    (true, true) => OPEN_FOLDER_MARK.into(),
                    (true, false) => "▸".into(),
                    (false, _) => " ".into(),
                },
                is_folder: file.is_folder,
                text: Arc::clone(&name),
                name,
                folder_and_old_path: None,
                lines: None,
                dim: file.ignored,
            }
        }
    }
}

fn file_name(path: &Path) -> Arc<str> {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}

/// The dim part of a change's row. The old path of a rename follows the folder, and the row
/// cuts the part at its start, as the file search cuts a folder.
fn folder_and_old_path(change: &Change) -> Option<Arc<str>> {
    let folder = change
        .path
        .parent()
        .map(|folder| folder.display().to_string())
        .filter(|folder| !folder.is_empty());
    match (folder, &change.from) {
        (None, None) => None,
        (Some(folder), None) => Some(folder.into()),
        (None, Some(from)) => Some(format!("← {}", from.display()).into()),
        (Some(folder), Some(from)) => Some(format!("{folder} ← {}", from.display()).into()),
    }
}

/// The toolbar's label of the changes list while the number of changed files has one digit.
pub(crate) const SHORTEST_CHANGES_LABEL: &str = "Changes 0";

/// The toolbar's label of the changes list: "Changes" and the number of changed files. The
/// toolbar draws it on every frame, so it is made once for each listing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChangesLabel(Arc<str>);

impl ChangesLabel {
    fn of(changes: &[Change]) -> ChangesLabel {
        ChangesLabel(format!("Changes {}", changed_files(changes)).into())
    }
}

impl Default for ChangesLabel {
    fn default() -> ChangesLabel {
        ChangesLabel::of(&[])
    }
}

/// How many files `changes` has. A file with staged and unstaged changes is in the list twice
/// and counts once.
pub(super) fn changed_files(changes: &[Change]) -> usize {
    let paths: BTreeSet<&Path> = changes.iter().map(|change| &*change.path).collect();
    paths.len()
}

fn heading(area: Area) -> &'static str {
    match area {
        Area::Staged => "Staged",
        Area::Unstaged => "Unstaged",
        Area::Untracked => "Untracked",
    }
}

#[cfg(test)]
mod tests;
