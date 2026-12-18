//! What the welcome box shows, from `docs/design.md`, section "Welcome": the six things that
//! matter most, each with its keys from the config file, and the action rows that the arrow
//! keys and Enter move through. This module is in the pure core.

use crate::claude_notifications::offer;
use crate::command::{Command, Platform};
use crate::config::{Config, KeyLabel, key_label};
use crate::list::List;

/// The line at the top of the box.
pub(crate) const HEADING: &str = "Welcome to Ruta";

/// The dim line at the bottom of the box.
pub(crate) const NOTE: &str = "\"Show welcome\" in the palette shows this again.";

/// What a row shows before keys that are held down.
pub(crate) const HOLD: &str = "hold";

/// What the path row shows in place of a key after the modifier.
const CLICK: &str = "click";

/// One of the rows to read: what it does and the keys that do it. A click on it does nothing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyRow {
    pub(crate) label: &'static str,
    /// The keys as the config file binds them. None when it unbinds the command.
    pub(crate) keys: Vec<KeyLabel>,
    /// Whether the keys are held down and not pressed, which the row says with "hold" before
    /// them.
    pub(crate) held: bool,
}

/// The rows to read, with the keys that `config` binds on `platform`. The last says how to
/// show the keys: `⌘` held on macOS, and the key of "Show the keys" elsewhere, where the row
/// shows only while the config file binds one, because no key is held there (`docs/design.md`,
/// Keyboard).
pub(crate) fn key_rows(config: &Config, platform: Platform) -> Vec<KeyRow> {
    let command_row = |command: Command| KeyRow {
        label: command.label(),
        keys: config.key_label(command, platform).into_iter().collect(),
        held: false,
    };
    let show_keys = match platform {
        Platform::MacOs => Some(KeyRow {
            label: Command::ShowKeys.label(),
            keys: vec![key_label("cmd-a", platform).without_key()],
            held: true,
        }),
        Platform::Linux | Platform::Windows => {
            Some(command_row(Command::ShowKeys)).filter(|row| !row.keys.is_empty())
        }
    };
    let rows = vec![
        command_row(Command::CommandPalette),
        command_row(Command::NewTerminal),
        command_row(Command::SplitSideBySide),
        KeyRow {
            label: "Move the focus",
            keys: config.focus_key_labels(platform),
            held: false,
        },
        command_row(Command::FindFile),
        KeyRow {
            label: "Open a file path shown in a terminal",
            keys: vec![path_click(platform)],
            held: false,
        },
    ];
    rows.into_iter().chain(show_keys).collect()
}

/// The click that opens a path: with `⌘` on macOS and Ctrl elsewhere, the modifier of
/// `links::is_link_modifier`, which `secondary` names in a key. The config file doesn't change
/// it.
fn path_click(platform: Platform) -> KeyLabel {
    key_label("secondary-a", platform).with_key(CLICK)
}

/// A row under the rows to read, which Enter or a click runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionRow {
    /// Runs the palette's "Turn on Claude Code's notifications in Ruta".
    TurnOnClaudeNotifications,
    OpenSettings,
    Close,
}

impl ActionRow {
    pub(crate) fn label(self) -> &'static str {
        match self {
            ActionRow::TurnOnClaudeNotifications => offer::LABEL,
            ActionRow::OpenSettings => "Open settings",
            ActionRow::Close => "Close",
        }
    }

    /// The command whose key the row shows. The palette's entry for Claude Code's
    /// notifications has no key, so neither has its row.
    pub(crate) fn command(self) -> Option<Command> {
        match self {
            ActionRow::TurnOnClaudeNotifications => None,
            ActionRow::OpenSettings => Some(Command::Settings),
            ActionRow::Close => Some(Command::PaletteDismiss),
        }
    }
}

/// The welcome's action rows and the selected one. None starts selected, so an Enter meant for
/// a terminal does nothing here. The arrow keys stop at the first and the last row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Welcome {
    action_rows: Vec<ActionRow>,
    selected: Option<usize>,
}

impl Welcome {
    /// The action rows in the order they show, with none selected. The first offers to turn
    /// on Claude Code's notifications when `offers_claude_notifications`, as the palette does.
    pub(crate) fn new(offers_claude_notifications: bool) -> Welcome {
        let offer = offers_claude_notifications.then_some(ActionRow::TurnOnClaudeNotifications);
        Welcome {
            action_rows: offer
                .into_iter()
                .chain([ActionRow::OpenSettings, ActionRow::Close])
                .collect(),
            selected: None,
        }
    }

    /// The welcome after a read of Claude Code's settings file, which may end after the welcome
    /// opened, with the selection on the row it was on. A selected offer that goes away leaves
    /// none selected.
    #[must_use]
    pub(crate) fn offering(self, offers_claude_notifications: bool) -> Welcome {
        let chosen = self.chosen();
        let action_rows = Welcome::new(offers_claude_notifications).action_rows;
        let selected = chosen.and_then(|row| action_rows.iter().position(|&each| each == row));
        Welcome {
            action_rows,
            selected,
        }
    }

    pub(crate) fn action_rows(&self) -> &[ActionRow] {
        &self.action_rows
    }

    /// The index of the selected action row, or `None` before an arrow key selects one.
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    fn last(&self) -> usize {
        self.action_rows.len().saturating_sub(1)
    }
}

impl List for Welcome {
    type Choice = ActionRow;

    fn select_next(self) -> Welcome {
        let selected = Some(
            self.selected
                .map_or(0, |index| (index + 1).min(self.last())),
        );
        Welcome { selected, ..self }
    }

    fn select_previous(self) -> Welcome {
        let selected = Some(
            self.selected
                .map_or_else(|| self.last(), |index| index.saturating_sub(1)),
        );
        Welcome { selected, ..self }
    }

    fn chosen(&self) -> Option<ActionRow> {
        self.action_rows.get(self.selected?).copied()
    }
}

#[cfg(test)]
mod tests;
