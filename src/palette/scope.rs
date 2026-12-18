//! The scopes of the command palette and the groups of entries that they show. This module is
//! in the pure core.

use crate::list;
use crate::{file_search, search_in_files};

/// Which entries the command palette shows. Tab and Shift+Tab move along `Scope::ALL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Every group under its heading.
    #[default]
    All,
    Terminals,
    Commands,
    /// The file search.
    Files,
    /// The search in files.
    InFiles,
    Settings,
}

impl Scope {
    /// The scopes in the order of the row of scopes.
    pub(crate) const ALL: [Scope; 6] = [
        Scope::All,
        Scope::Terminals,
        Scope::Commands,
        Scope::Files,
        Scope::InFiles,
        Scope::Settings,
    ];

    /// The scope's name in the row of scopes.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Scope::All => "All",
            Scope::Terminals => "Terminals",
            Scope::Commands => "Commands",
            Scope::Files => "Files",
            Scope::InFiles => "In files",
            Scope::Settings => "Settings",
        }
    }

    /// What the empty query field says.
    pub(crate) fn placeholder(self) -> &'static str {
        match self {
            Scope::All => "Search terminals, commands, files and settings",
            Scope::Terminals => "Search terminals",
            Scope::Commands => "Run a command",
            Scope::Files => "Find a file",
            Scope::InFiles => "Search in files",
            Scope::Settings => "Search settings",
        }
    }

    /// What the box says in place of the rows when nothing matches the query.
    pub(crate) fn no_match(self) -> &'static str {
        match self {
            Scope::All => "Nothing matches",
            Scope::Terminals => "No terminal matches",
            Scope::Commands => "No command matches",
            Scope::Files => file_search::NO_MATCH,
            Scope::InFiles => search_in_files::NO_MATCH,
            Scope::Settings => "No setting matches",
        }
    }

    /// The groups whose entries the scope shows, in their order. Files and In files show the
    /// rows of their search instead, which keep their own selection.
    pub(super) fn groups(self) -> &'static [Group] {
        match self {
            Scope::All => &[
                Group::Terminals,
                Group::Commands,
                Group::Files,
                Group::Settings,
            ],
            Scope::Terminals => &[Group::Terminals],
            Scope::Commands => &[Group::Commands],
            Scope::Settings => &[Group::Settings],
            Scope::Files | Scope::InFiles => &[],
        }
    }

    /// Whether each group shows under its heading, and a query shows at most
    /// `MATCHES_PER_GROUP` of its matches.
    pub(super) fn shows_headings(self) -> bool {
        self == Scope::All
    }

    fn position(self) -> usize {
        Scope::ALL
            .iter()
            .position(|scope| *scope == self)
            .expect("Scope::ALL holds every scope")
    }

    /// The scope after this one in the row, which is the first after the last.
    #[must_use]
    pub(super) fn next(self) -> Scope {
        Scope::ALL[list::next(self.position(), Scope::ALL.len())]
    }

    /// The scope before this one in the row, which is the last before the first.
    #[must_use]
    pub(super) fn previous(self) -> Scope {
        Scope::ALL[list::previous(self.position(), Scope::ALL.len())]
    }
}

/// A kind of entry, which the scope All shows under a heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Terminals,
    Commands,
    /// The matches of the file search, which show only for a query.
    Files,
    Settings,
}

impl Group {
    /// The text of the group's heading.
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Group::Terminals => "Terminals",
            Group::Commands => "Commands",
            Group::Files => "Files",
            Group::Settings => "Settings",
        }
    }
}
