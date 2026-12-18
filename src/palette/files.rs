//! The scopes Files and In files of the command palette: the file search, whose matches All
//! shows too, and the search in files, each with how far its reading has come. This module is
//! in the pure core. The view reads the files and searches the lines off the main thread and
//! hands what it finds to the palette.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use super::{Palette, Row, Scope};
use crate::file_search::{FileSearch, Reading};
use crate::list::Fit;
use crate::search_in_files::{Hit, PlainQuery, SearchInFiles};
use crate::settings_scope;

/// The file search of Files and All, and how far the reading of its files has come.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Files {
    pub(super) search: FileSearch,
    /// `None` until the reading starts.
    reading: Option<Reading>,
}

/// The search in files of In files, and how far it has come.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lines {
    pub(super) search: SearchInFiles,
    reading: Reading,
}

impl Default for Lines {
    /// No search, as for an empty query.
    fn default() -> Lines {
        Lines {
            search: SearchInFiles::default(),
            reading: Reading::Done,
        }
    }
}

/// Whether Files and In files have a folder to search: the root of the file tree of the
/// focused terminal, which the sidebar can find after the palette opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Folder {
    #[default]
    Found,
    Missing,
}

/// What Files and In files say while they have no folder to search.
pub(crate) const NO_FOLDER: &str = "No folder to search";

impl Scope {
    /// Whether the scope shows the matches of the file search, so the files are read.
    fn shows_files(self) -> bool {
        match self {
            Scope::All | Scope::Files => true,
            Scope::Terminals | Scope::Commands | Scope::InFiles | Scope::Settings => false,
        }
    }
}

impl Palette {
    /// The file search of Files.
    pub(crate) fn file_search(&self) -> &FileSearch {
        &self.files.search
    }

    /// The search in files of In files.
    pub(crate) fn search_in_files(&self) -> &SearchInFiles {
        &self.lines.search
    }

    /// Whether the files have to be read: the scope shows them, there is a folder, and their
    /// reading hasn't started (`docs/design.md`, Find a file).
    pub(crate) fn wants_files(&self) -> bool {
        self.scope.shows_files() && self.folder == Folder::Found && self.files.reading.is_none()
    }

    /// The palette without a folder to search, so Files and In files say so.
    #[must_use]
    pub(crate) fn without_folder(self) -> Palette {
        Palette {
            folder: Folder::Missing,
            ..self
        }
    }

    /// The palette once the folder to search is found. In files searches again for its
    /// query, which found nothing without a folder.
    #[must_use]
    pub(crate) fn with_folder(self) -> Palette {
        let lines = Lines {
            search: SearchInFiles::default().fitting(self.room()),
            ..Lines::default()
        };
        Palette {
            folder: Folder::Found,
            lines,
            ..self
        }
    }

    /// The palette once the reading of the files has started.
    #[must_use]
    pub(crate) fn reading_files(self) -> Palette {
        Palette {
            files: Files {
                reading: Some(Reading::Running),
                ..self.files
            },
            ..self
        }
    }

    /// The palette with more files found. In All the selection stays on its row while that is
    /// still an entry, because the files come after the other groups. A file that an arrow key
    /// moved to stays selected while it shows, because the new files can rank above it. A file
    /// that the palette selected as the first entry gives way to the first entry again, which
    /// can be a better match (`docs/design.md`, Command palette).
    #[must_use]
    pub(crate) fn with_files(self, paths: Vec<PathBuf>) -> Palette {
        let selected_file = match self.rows().get(self.selection.index()) {
            Some(Row::File(path)) => Some(path.to_path_buf()),
            Some(Row::Heading(_) | Row::Entry(_) | Row::Setting(_)) | None => None,
        };
        let moved = self.moved;
        let palette = self.with_file_search(|search| search.with_files(paths));
        match selected_file {
            Some(path) if moved => palette.with_file_selected(&path),
            None if palette.selected_row_is_entry() => palette,
            Some(_) | None => palette.at_first_entry(),
        }
    }

    /// The palette with the row of the file at `path` selected. When that file no longer
    /// shows among the matches of All, the last file that shows is selected, so the selection
    /// stays in the group of files.
    fn with_file_selected(self, path: &Path) -> Palette {
        let rows = self.rows();
        let index = rows
            .iter()
            .position(|row| *row == Row::File(path))
            .or_else(|| rows.iter().rposition(|row| matches!(row, Row::File(_))));
        let Some(index) = index else {
            return self.at_first_entry();
        };
        let selection = super::selected_at(self.selection, index, &rows);
        Palette { selection, ..self }
    }

    /// The palette once the reading of the files ended, at the limit or not.
    #[must_use]
    pub(crate) fn files_read(self, limited: bool) -> Palette {
        Palette {
            files: Files {
                reading: Some(Reading::ended(limited)),
                ..self.files
            },
            ..self
        }
    }

    /// Whether In files shows and its search was for another query than the field's, so it
    /// has to start over.
    pub(crate) fn searches_lines_again(&self) -> bool {
        let searched = self.lines.search.query().map_or("", PlainQuery::as_str);
        self.scope == Scope::InFiles && searched != self.query
    }

    /// The palette with the search in files started over for the field's query, and that
    /// query, or `None` for an empty one, which searches nothing.
    #[must_use]
    pub(crate) fn searching_lines(self) -> (Palette, Option<PlainQuery>) {
        let query = PlainQuery::new(&self.query);
        let reading = if query.is_some() {
            Reading::Running
        } else {
            Reading::Done
        };
        let lines = Lines {
            search: SearchInFiles::new(query.clone()).fitting(self.room()),
            reading,
        };
        (Palette { lines, ..self }, query)
    }

    /// The palette with more matching lines, each with its path relative to the root.
    #[must_use]
    pub(crate) fn with_hits(self, hits: Vec<(PathBuf, Hit)>) -> Palette {
        self.with_search_in_files(|search| search.with_hits(hits))
    }

    /// The palette once the search in files ended, at the limit or not.
    #[must_use]
    pub(crate) fn lines_found(self, limited: bool) -> Palette {
        Palette {
            lines: Lines {
                reading: Reading::ended(limited),
                ..self.lines
            },
            ..self
        }
    }

    /// The dim text at the right end of the field: the count of In files.
    pub(crate) fn count(&self) -> Option<String> {
        match self.scope {
            Scope::InFiles if self.folder == Folder::Missing => None,
            Scope::InFiles => self.lines.search.count(self.lines.reading),
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Files | Scope::Settings => {
                None
            }
        }
    }

    /// The dim lines under the rows: what the scope says when nothing matches, and in Files
    /// and In files what their searches say. Settings says it above "Open the config file",
    /// which stays.
    pub(crate) fn notes(&self) -> Vec<Cow<'static, str>> {
        match self.scope {
            Scope::All | Scope::Terminals | Scope::Commands | Scope::Settings => {
                let none = self
                    .rows()
                    .iter()
                    .all(|row| matches!(row, Row::Setting(settings_scope::Row::OpenConfig)));
                // All shows the files too, so nothing matches only once they are read.
                let reading =
                    self.scope.shows_files() && self.files.reading == Some(Reading::Running);
                match (none, reading) {
                    (false, _) => Vec::new(),
                    (true, true) => self
                        .files
                        .search
                        .note(Reading::Running)
                        .map(Cow::Owned)
                        .into_iter()
                        .collect(),
                    (true, false) => vec![Cow::Borrowed(self.scope.no_match())],
                }
            }
            Scope::Files | Scope::InFiles if self.folder == Folder::Missing => {
                vec![Cow::Borrowed(NO_FOLDER)]
            }
            Scope::Files => {
                let reading = self.files.reading.unwrap_or(Reading::Done);
                self.files
                    .search
                    .note(reading)
                    .map(Cow::Owned)
                    .into_iter()
                    .collect()
            }
            Scope::InFiles => self
                .lines
                .search
                .notes(self.lines.reading)
                .map(Cow::Borrowed)
                .collect(),
        }
    }

    /// The palette with its file search replaced by what `change` makes of it.
    pub(super) fn with_file_search(self, change: impl FnOnce(FileSearch) -> FileSearch) -> Palette {
        let search = change(self.files.search);
        Palette {
            files: Files {
                search,
                ..self.files
            },
            ..self
        }
    }

    /// The palette with its search in files replaced by what `change` makes of it.
    pub(super) fn with_search_in_files(
        self,
        change: impl FnOnce(SearchInFiles) -> SearchInFiles,
    ) -> Palette {
        let search = change(self.lines.search);
        Palette {
            lines: Lines {
                search,
                ..self.lines
            },
            ..self
        }
    }
}
