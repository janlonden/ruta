//! What the command palette lists, and what typing and the arrow keys do to the list. This
//! module is in the pure core.

use std::ops::Range;

use crate::claude_notifications::offer;
use crate::command::{Command, PathInView, Platform};
use crate::config::{Config, KeyLabel};
use crate::grid::TerminalId;
use crate::list::{List, Query, Scroll, Selection};
use crate::status::MinimizedTerminal;
use crate::update::Offer;

/// What an entry does when it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Command(Command),
    /// Restores this minimized terminal.
    Minimized(TerminalId),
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
    /// What the entry says, which the query matches.
    pub(crate) label: String,
    /// The key as the platform writes it, such as `⌘T`.
    pub(crate) key: Option<KeyLabel>,
    /// What the entry runs or restores.
    pub(crate) target: Target,
}

/// One entry per minimized terminal, in the order given, then the entries of `offer` when there is
/// one, then one per command that `Command::in_palette` allows with `path`, and last the entry
/// that turns on Claude Code's notifications when `offers_claude_notifications` holds. An
/// install offers "Install Ruta 0.4.0", a restart "Restart Ruta", and either one then the
/// Update's release notes.
pub(crate) fn entries(
    config: &Config,
    platform: Platform,
    minimized: &[MinimizedTerminal],
    offer: Option<Offer>,
    path: PathInView,
    offers_claude_notifications: bool,
) -> Vec<Entry> {
    let key = |command: Command| config.key_label(command, platform);
    let restore = minimized
        .iter()
        .enumerate()
        .map(|(position, terminal)| Entry {
            label: restore_label(&terminal.title),
            key: key(Command::RestoreMinimized(position)),
            target: Target::Minimized(terminal.id),
        });
    let offered = offer
        .into_iter()
        .flat_map(|offer| {
            let release_notes = offer
                .update()
                .map(|found| (found.release_notes_label(), Target::OpenReleaseNotes));
            std::iter::once((offer.entry_label(), offer.target())).chain(release_notes)
        })
        .map(|(label, target)| Entry {
            label,
            key: None,
            target,
        });
    let commands = Command::ALL
        .into_iter()
        .filter(|command| command.in_palette(path))
        .map(|command| Entry {
            label: command.label().to_string(),
            key: key(command),
            target: Target::Command(command),
        });
    let claude_notifications = offers_claude_notifications.then(|| Entry {
        label: offer::LABEL.to_string(),
        key: None,
        target: Target::TurnOnClaudeNotifications,
    });
    restore
        .chain(offered)
        .chain(commands)
        .chain(claude_notifications)
        .collect()
}

/// The name of restoring the minimized terminal with `title`, in the palette and in the
/// macOS window menu.
pub(crate) fn restore_label(title: &str) -> String {
    format!("Restore {title}")
}

/// The palette's entries, its query and its selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Palette {
    entries: Vec<Entry>,
    query: String,
    /// An index into `matches()`, and the rows that show.
    selection: Selection,
}

impl Palette {
    /// A palette of `entries` with an empty query and the first entry selected.
    pub(crate) fn new(entries: Vec<Entry>) -> Palette {
        Palette {
            entries,
            query: String::new(),
            selection: Selection::default(),
        }
    }

    /// The text of the query field.
    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The entries whose label contains every word of the query, ignoring case.
    pub(crate) fn matches(&self) -> Vec<&Entry> {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.entries
            .iter()
            .filter(|entry| {
                let label = entry.label.to_lowercase();
                words.iter().all(|word| label.contains(word))
            })
            .collect()
    }

    /// The selected match, or `None` when nothing matches.
    pub(crate) fn selected(&self) -> Option<&Entry> {
        self.matches().get(self.selection.index()).copied()
    }

    /// The position of the selected entry in `matches()`.
    pub(crate) fn selected_index(&self) -> usize {
        self.selection.index()
    }
}

impl List for Palette {
    type Choice = Target;

    fn select_next(self) -> Palette {
        let selection = self.selection.next(self.matches().len());
        Palette { selection, ..self }
    }

    fn select_previous(self) -> Palette {
        let selection = self.selection.previous(self.matches().len());
        Palette { selection, ..self }
    }

    fn chosen(&self) -> Option<Target> {
        self.selected().map(|entry| entry.target)
    }
}

impl Query for Palette {
    fn with_query(self, query: &str) -> Palette {
        let mut text = self.query;
        text.clear();
        text.push_str(query);
        Palette {
            query: text,
            selection: Selection::default(),
            ..self
        }
    }
}

impl Scroll for Palette {
    fn shown(&self) -> Range<usize> {
        self.selection.shown(self.matches().len())
    }

    fn scrolled(self, rows: f32) -> Palette {
        let selection = self.selection.scrolled(rows, self.matches().len());
        Palette { selection, ..self }
    }
}

#[cfg(test)]
mod tests;
