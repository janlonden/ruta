//! The entries of the command palette: the window's terminals, the commands and the offers
//! of an Update and of Claude Code's notifications, and what each runs. This module is in the
//! pure core.

use crate::claude_notifications::offer;
use crate::command::{Command, PathInView, Platform};
use crate::config::{Config, KeyLabel};
use crate::grid::{Rect, TerminalId};
use crate::status::{Mark, TitledTerminal};
use crate::update::Offer;

/// What the row of a terminal on the grid says after its title while it has the focus.
const HAS_THE_FOCUS: &str = "has the focus";
/// What the row of a minimized terminal says after its title.
const MINIMIZED: &str = "minimized";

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
    pub(super) fn plain(label: String, key: Option<KeyLabel>, target: Target) -> Entry {
        Entry {
            label,
            key,
            target,
            mark: None,
            note: None,
        }
    }

    /// Whether the label contains each of the lower case `words`.
    pub(super) fn matches(&self, words: &[&str]) -> bool {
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
