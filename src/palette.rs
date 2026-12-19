//! What the command palette lists in each scope, and what typing, the arrow keys and Tab do to
//! the list. This module is in the pure core.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::file_search::FileSearch;
use crate::list::{self, Fit, List, Query, Scroll, Selection};
use crate::position::Position;
use crate::search_in_files::SearchInFiles;
use crate::settings_scope::{self, SettingsScope};

mod entries;
mod files;
mod scope;
mod settings;

pub(crate) use entries::{Entry, Target, commands, terminals};
use files::{Files, Folder, Lines};
pub(crate) use scope::{Group, Scope};

/// The most matches of each group that the scope All shows for a query (`docs/design.md`,
/// Command palette).
const MATCHES_PER_GROUP: usize = 5;

/// One row of the command palette: a group's heading, an entry, a file that the file search
/// matched, or a row of the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Row<'a> {
    Heading(Group),
    Entry(&'a Entry),
    /// A file's path, relative to the root of the file tree.
    File(&'a Path),
    Setting(settings_scope::Row),
}

impl Row<'_> {
    /// Whether the row can be selected, which a heading can't.
    fn is_entry(self) -> bool {
        match self {
            Row::Entry(_) | Row::File(_) | Row::Setting(_) => true,
            Row::Heading(_) => false,
        }
    }
}

/// What a row of the command palette does when it is chosen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    Run(Target),
    /// Opens the file at this path, relative to the root of the file tree, in the Preview.
    File(PathBuf),
    /// Opens the file at this path, relative to the root, in the Preview at this place.
    Line(PathBuf, Position),
}

/// The palette's scope, its entries, its query and its selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Palette {
    scope: Scope,
    terminals: Vec<Entry>,
    commands: Vec<Entry>,
    files: Files,
    lines: Lines,
    /// Whether Files and In files have a folder to search.
    folder: Folder,
    /// The rows of the settings that match the query, an open field and the texts it refused.
    /// Its own selection follows the palette's while a row of the settings is selected.
    settings: SettingsScope,
    query: String,
    /// An index into `rows()`, which is always an entry's row while the rows have an entry,
    /// and the rows that show.
    selection: Selection,
    /// Whether an arrow key moved the selection since the query or the scope last changed.
    /// Until then the selection stays on the first entry, also when better files arrive.
    moved: bool,
}

impl Palette {
    /// A palette on `scope` with an empty query and the first entry selected.
    pub(crate) fn new(scope: Scope, terminals: Vec<Entry>, commands: Vec<Entry>) -> Palette {
        Palette {
            scope,
            terminals,
            commands,
            files: Files::default(),
            lines: Lines::default(),
            folder: Folder::Found,
            settings: SettingsScope::default(),
            query: String::new(),
            selection: Selection::default(),
            moved: false,
        }
        .at_first_entry()
    }

    /// The scope that shows.
    pub(crate) fn scope(&self) -> Scope {
        self.scope
    }

    /// The text of the query field.
    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The palette on `scope`, with the query it had and the first entry selected, also in
    /// Files and In files, which keep their own selection.
    #[must_use]
    pub(crate) fn with_scope(self, scope: Scope) -> Palette {
        Palette { scope, ..self }
            .with_file_search(FileSearch::at_best_match)
            .with_search_in_files(SearchInFiles::at_first_match)
            .at_first_entry()
    }

    /// The palette on the next scope, as Tab shows it.
    #[must_use]
    pub(crate) fn next_scope(self) -> Palette {
        let scope = self.scope.next();
        self.with_scope(scope)
    }

    /// The palette on the scope before, as Shift+Tab shows it.
    #[must_use]
    pub(crate) fn previous_scope(self) -> Palette {
        let scope = self.scope.previous();
        self.with_scope(scope)
    }

    /// At most `most` rows of `group`: its entries whose label holds each of `words`, for files
    /// the matches of the file search, which an empty query leaves out, and for the settings
    /// the rows whose label, key or explanation holds them (`docs/design.md`, Settings). In All
    /// the settings show only for a query and without the row of the config file, which
    /// Commands lists.
    fn group_rows(&self, group: Group, words: &[&str], most: usize) -> Vec<Row<'_>> {
        match group {
            Group::Terminals => matching(&self.terminals, words, most),
            Group::Commands => matching(&self.commands, words, most),
            Group::Files if words.is_empty() => Vec::new(),
            Group::Files => self
                .files
                .search
                .matches()
                .take(most)
                .map(Row::File)
                .collect(),
            Group::Settings => {
                let headings = self.scope.shows_headings();
                if headings && words.is_empty() {
                    return Vec::new();
                }
                self.settings
                    .rows()
                    .iter()
                    .filter(|row| !headings || **row != settings_scope::Row::OpenConfig)
                    .take(most)
                    .map(|row| Row::Setting(*row))
                    .collect()
            }
        }
    }

    /// The rows of the scope: the entries of each of its groups whose label contains every
    /// word of the query, ignoring case. In All each group that has a match shows under its
    /// heading, with at most `MATCHES_PER_GROUP` matches for a query.
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let headings = self.scope.shows_headings();
        let most = if headings && !words.is_empty() {
            MATCHES_PER_GROUP
        } else {
            usize::MAX
        };
        self.scope
            .groups()
            .iter()
            .flat_map(|&group| {
                let found = self.group_rows(group, &words, most);
                let heading = (headings && !found.is_empty()).then_some(Row::Heading(group));
                heading.into_iter().chain(found)
            })
            .collect()
    }

    /// The entries in the rows, without the headings.
    #[cfg(test)]
    pub(crate) fn matches(&self) -> Vec<&Entry> {
        self.rows()
            .into_iter()
            .filter_map(|row| match row {
                Row::Entry(entry) => Some(entry),
                Row::Heading(_) | Row::File(_) | Row::Setting(_) => None,
            })
            .collect()
    }

    /// The selected entry, or `None` when nothing matches.
    #[cfg(test)]
    pub(crate) fn selected(&self) -> Option<&Entry> {
        match self.rows().get(self.selection.index()) {
            Some(Row::Entry(entry)) => Some(entry),
            Some(Row::Heading(_) | Row::File(_) | Row::Setting(_)) | None => None,
        }
    }

    /// The position of the selected entry in `rows()`.
    pub(crate) fn selected_index(&self) -> usize {
        self.selection.index()
    }

    /// Whether the selected row is an entry or a file, and not a heading or past the rows.
    fn selected_row_is_entry(&self) -> bool {
        self.rows()
            .get(self.selection.index())
            .is_some_and(|row| row.is_entry())
    }

    /// The palette with the first entry of the rows selected and shown from the top.
    fn at_first_entry(self) -> Palette {
        let rows = self.rows();
        let first = rows.iter().position(|row| row.is_entry()).unwrap_or(0);
        let cleared = self
            .selection
            .cleared()
            .with_headings(self.scope.shows_headings());
        let selection = selected_at(cleared, first, &rows);
        Palette {
            selection,
            moved: false,
            ..self
        }
    }

    /// The palette with the selection moved by `step` until it lands on an entry.
    fn stepped(self, step: fn(usize, usize) -> usize) -> Palette {
        let rows = self.rows();
        let count = rows.len();
        let start = self.selection.index();
        let found =
            std::iter::successors(Some(step(start, count)), |&index| Some(step(index, count)))
                .take(count)
                .find(|&index| rows.get(index).is_some_and(|row| row.is_entry()));
        let Some(index) = found else {
            return self;
        };
        let selection = selected_at(self.selection, index, &rows);
        Palette {
            selection,
            moved: true,
            ..self
        }
    }
}

/// The rows of at most `most` of `entries` whose label holds each of `words`.
fn matching<'a>(entries: &'a [Entry], words: &[&str], most: usize) -> Vec<Row<'a>> {
    entries
        .iter()
        .filter(|entry| entry.matches(words))
        .take(most)
        .map(Row::Entry)
        .collect()
}

/// `selection` on the row at `index` of `rows`, with the heading right above it in view too,
/// except where only one row shows, which is then the entry.
fn selected_at(selection: Selection, index: usize, rows: &[Row]) -> Selection {
    let under_heading = index
        .checked_sub(1)
        .and_then(|above| rows.get(above))
        .is_some_and(|row| !row.is_entry());
    let covered = usize::from(under_heading && selection.rows() > 1);
    selection.showing_below(index, rows.len(), covered)
}

impl List for Palette {
    type Choice = Choice;

    fn select_next(self) -> Palette {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                self.stepped(list::next)
            }
            Scope::Files => self.with_file_search(FileSearch::select_next),
            Scope::InFiles => self.with_search_in_files(SearchInFiles::select_next),
        }
    }

    fn select_previous(self) -> Palette {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                self.stepped(list::previous)
            }
            Scope::Files => self.with_file_search(FileSearch::select_previous),
            Scope::InFiles => self.with_search_in_files(SearchInFiles::select_previous),
        }
    }

    fn chosen(&self) -> Option<Choice> {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                // A row of the settings answers Enter itself (`PaletteView::carried_out`).
                match self.rows().get(self.selection.index())? {
                    Row::Entry(entry) => Some(Choice::Run(entry.target)),
                    Row::File(path) => Some(Choice::File(path.to_path_buf())),
                    Row::Heading(_) | Row::Setting(_) => None,
                }
            }
            Scope::Files => self.files.search.chosen().map(Choice::File),
            Scope::InFiles => self
                .lines
                .search
                .chosen()
                .map(|(path, at)| Choice::Line(path, at)),
        }
    }
}

/// The palette fits in every scope at once, so a change of the scope keeps the room.
impl Fit for Palette {
    fn room(&self) -> usize {
        self.selection.room()
    }

    fn fitting(self, rows: usize) -> Palette {
        let selection = self.selection.fitting(rows, self.rows().len());
        Palette { selection, ..self }
            .with_file_search(|search| search.fitting(rows))
            .with_search_in_files(|search| search.fitting(rows))
    }
}

impl Query for Palette {
    fn with_query(self, query: &str) -> Palette {
        let mut text = self.query;
        text.clear();
        text.push_str(query);
        let settings = self.settings.with_query(query);
        Palette {
            query: text,
            settings,
            ..self
        }
        .with_file_search(|search| search.with_query(query))
        .at_first_entry()
    }
}

impl Scroll for Palette {
    fn shown(&self) -> Range<usize> {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                self.selection.shown(self.rows().len())
            }
            Scope::Files => self.files.search.shown(),
            Scope::InFiles => self.lines.search.shown(),
        }
    }

    fn scrolled(self, rows: f32) -> Palette {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                let selection = self.selection.scrolled(rows, self.rows().len());
                Palette { selection, ..self }
            }
            Scope::Files => self.with_file_search(|search| search.scrolled(rows)),
            Scope::InFiles => self.with_search_in_files(|search| search.scrolled(rows)),
        }
    }
}

#[cfg(test)]
mod tests;
