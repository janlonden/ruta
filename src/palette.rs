//! What the command palette lists in each scope, and what typing, the arrow keys and Tab do to
//! the list. This module is in the pure core.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::claude_notifications::offer;
use crate::command::{Command, PathInView, Platform};
use crate::config::{Config, KeyLabel};
use crate::file_search::{self, FileSearch};
use crate::grid::{Rect, TerminalId};
use crate::list::{self, Key, List, Query, Scroll, Selection};
use crate::position::Position;
use crate::search_in_files::{self, SearchInFiles};
use crate::settings_scope::{self, Answer, Defaults, Drawn, Input, SettingsScope};
use crate::status::{Mark, TitledTerminal};
use crate::update::Offer;

mod files;

use files::{Files, Folder, Lines};

/// The most matches of each group that the scope All shows for a query (`docs/design.md`,
/// Command palette).
const MATCHES_PER_GROUP: usize = 5;

/// What the row of a terminal on the grid says after its title while it has the focus.
const HAS_THE_FOCUS: &str = "has the focus";
/// What the row of a minimized terminal says after its title.
const MINIMIZED: &str = "minimized";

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
    fn groups(self) -> &'static [Group] {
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
    fn shows_headings(self) -> bool {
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
    fn next(self) -> Scope {
        Scope::ALL[list::next(self.position(), Scope::ALL.len())]
    }

    /// The scope before this one in the row, which is the last before the first.
    #[must_use]
    fn previous(self) -> Scope {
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

/// What an entry does when it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Command(Command),
    /// Gives this terminal the keyboard: the focus on the grid, or a restore when it is
    /// minimized.
    Terminal(TerminalId),
    /// Installs the Update.
    InstallUpdate,
    /// Opens the Update's Release page in the browser.
    OpenReleaseNotes,
    /// Restarts Ruta with the program file that an install put in place.
    Restart,
    /// Asks whether to turn on Claude Code's notifications in Ruta.
    TurnOnClaudeNotifications,
}

/// One entry of the command palette.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    /// What the entry says, which the query matches: a command's label or a terminal's title.
    pub(crate) label: String,
    /// The key as the platform writes it, such as `⌘T`.
    pub(crate) key: Option<KeyLabel>,
    /// What the entry runs or restores.
    pub(crate) target: Target,
    /// A terminal's mark, which its row shows in place of an icon.
    pub(crate) mark: Option<Mark>,
    /// The dim words after the label, such as "has the focus".
    pub(crate) note: Option<&'static str>,
}

impl Entry {
    /// An entry with only a label, a key and a target, as a command has.
    fn plain(label: String, key: Option<KeyLabel>, target: Target) -> Entry {
        Entry {
            label,
            key,
            target,
            mark: None,
            note: None,
        }
    }

    /// Whether the label contains each of the lower case `words`.
    fn matches(&self, words: &[&str]) -> bool {
        let label = self.label.to_lowercase();
        words.iter().all(|word| label.contains(word))
    }
}

/// One entry per terminal of the window: those `on_grid` in reading order, by the row and then
/// the column where each starts, the one that is `focused` noted, then the `minimized` ones in
/// the Shelf's order with the restore key of their place.
pub(crate) fn terminals(
    config: &Config,
    platform: Platform,
    on_grid: &[(TitledTerminal, Rect)],
    focused: Option<TerminalId>,
    minimized: &[TitledTerminal],
) -> Vec<Entry> {
    let mut in_reading_order: Vec<&(TitledTerminal, Rect)> = on_grid.iter().collect();
    in_reading_order.sort_by_key(|(_, rect)| (rect.y, rect.x));
    let grid = in_reading_order.into_iter().map(|(terminal, _)| Entry {
        label: terminal.title.clone(),
        key: None,
        target: Target::Terminal(terminal.id),
        mark: Some(terminal.mark),
        note: (focused == Some(terminal.id)).then_some(HAS_THE_FOCUS),
    });
    let shelf = minimized
        .iter()
        .enumerate()
        .map(|(position, terminal)| Entry {
            label: terminal.title.clone(),
            key: config.key_label(Command::RestoreMinimized(position), platform),
            target: Target::Terminal(terminal.id),
            mark: Some(terminal.mark),
            note: Some(MINIMIZED),
        });
    grid.chain(shelf).collect()
}

/// The entries of `offer` when there is one, then one per command that `Command::in_palette`
/// allows with `path`, and last the entry that turns on Claude Code's notifications when
/// `offers_claude_notifications` holds. An install offers "Install Ruta 0.4.0", a restart
/// "Restart Ruta", and either one then the Update's release notes.
pub(crate) fn commands(
    config: &Config,
    platform: Platform,
    offer: Option<Offer>,
    path: PathInView,
    offers_claude_notifications: bool,
) -> Vec<Entry> {
    let offered = offer
        .into_iter()
        .flat_map(|offer| {
            let release_notes = offer
                .update()
                .map(|found| (found.release_notes_label(), Target::OpenReleaseNotes));
            std::iter::once((offer.entry_label(), offer.target())).chain(release_notes)
        })
        .map(|(label, target)| Entry::plain(label, None, target));
    let commands = Command::ALL
        .into_iter()
        .filter(|command| command.in_palette(path))
        .map(|command| {
            Entry::plain(
                command.label().to_string(),
                config.key_label(command, platform),
                Target::Command(command),
            )
        });
    let claude_notifications = offers_claude_notifications.then(|| {
        Entry::plain(
            offer::LABEL.to_string(),
            None,
            Target::TurnOnClaudeNotifications,
        )
    });
    offered
        .chain(commands)
        .chain(claude_notifications)
        .collect()
}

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
        }
        .at_first_entry()
    }

    /// The palette with `settings` as the rows of the settings, filtered by its query, and the
    /// first entry selected.
    #[must_use]
    pub(crate) fn with_settings(self, settings: SettingsScope) -> Palette {
        let settings = settings.with_query(&self.query);
        Palette { settings, ..self }.at_first_entry()
    }

    /// The rows of the settings, an open field and the texts it refused.
    pub(crate) fn settings(&self) -> &SettingsScope {
        &self.settings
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

    /// The palette in a box with room for `rows` rows, in every scope. A selected row that
    /// showed stays in view.
    #[must_use]
    pub(crate) fn fitting(self, rows: usize) -> Palette {
        let selection = self.selection.fitting(rows, self.rows().len());
        Palette { selection, ..self }
            .with_file_search(|search| search.fitting(rows))
            .with_search_in_files(|search| search.fitting(rows))
    }

    /// The most rows that show in the box.
    pub(crate) fn room(&self) -> usize {
        self.selection.room()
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

    /// The selected row of the settings, or `None` when another row is selected.
    pub(crate) fn selected_setting(&self) -> Option<settings_scope::Row> {
        match self.rows().get(self.selection.index()) {
            Some(Row::Setting(row)) => Some(*row),
            Some(Row::Heading(_) | Row::Entry(_) | Row::File(_)) | None => None,
        }
    }

    /// The palette after `input` on its settings, with `typed` the text of the open field, and
    /// what the view carries out. The settings act on the palette's selected row, and an arrow
    /// key or a click moves the palette's selection, as the settings' own list would.
    #[must_use]
    pub(crate) fn answer(
        self,
        input: Input,
        typed: &str,
        config: &Config,
        defaults: &Defaults,
    ) -> (Palette, Answer) {
        let settings = match self.selected_setting() {
            Some(row) => self.settings.select(row),
            None => self.settings,
        };
        let (settings, answer) = settings.answer(input, typed, config, defaults);
        let palette = Palette { settings, ..self };
        let palette = match input {
            Input::Key(Key::Next) => palette.select_next(),
            Input::Key(Key::Previous) => palette.select_previous(),
            Input::Click(row) | Input::ClickAgain(row) => palette.with_setting_selected(row),
            Input::Part(setting, _) | Input::PartAgain(setting, _) => {
                palette.with_setting_selected(settings_scope::Row::Setting(setting))
            }
            Input::Key(Key::Confirm | Key::Dismiss) | Input::Blur => palette,
        };
        (palette, answer)
    }

    /// The palette after a press of the left button inside the open field of a row of the
    /// settings, and whether the field takes the press. `again` says that it is the second or a
    /// later press of a double or triple click.
    #[must_use]
    pub(crate) fn press_in_field(self, again: bool) -> (Palette, bool) {
        let (settings, takes) = self.settings.press_in_field(again);
        (Palette { settings, ..self }, takes)
    }

    /// The palette after the settings' values changed from `before` to `after`.
    #[must_use]
    pub(crate) fn reloaded(self, before: &[Drawn], after: &[Drawn]) -> Palette {
        let settings = self.settings.reloaded(before, after);
        Palette { settings, ..self }
    }

    /// The palette with the row of the settings `row` selected, when it shows.
    fn with_setting_selected(self, row: settings_scope::Row) -> Palette {
        let rows = self.rows();
        let Some(index) = rows.iter().position(|shown| *shown == Row::Setting(row)) else {
            return self;
        };
        let selection = selected_at(self.selection, index, &rows);
        Palette { selection, ..self }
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
        let selection = selected_at(self.selection.cleared(), first, &rows);
        Palette { selection, ..self }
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
        Palette { selection, ..self }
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

/// `selection` on the row at `index` of `rows`, with the heading right above it in view too.
fn selected_at(selection: Selection, index: usize, rows: &[Row]) -> Selection {
    let under_heading = index
        .checked_sub(1)
        .and_then(|above| rows.get(above))
        .is_some_and(|row| !row.is_entry());
    selection.showing_below(index, rows.len(), usize::from(under_heading))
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
