//! The keys bar, from `docs/design.md`, section "Keyboard": when it shows, and the keys of the
//! commands that matter most, each from the config file. This module is in the pure core.

use std::time::Duration;

use crate::command::{Command, Platform};
use crate::config::{Config, KeyLabel};
use crate::keys::Modifiers;

/// How long `⌘` is held alone before the bar shows.
pub(crate) const HOLD: Duration = Duration::from_millis(400);

/// The commands of the bar in the order it shows them, each with its word in the bar. `None`
/// stands for the four focus keys, which show as one label while they share their modifiers.
const SHOWN: [(Option<Command>, &str); 8] = [
    (Some(Command::CommandPalette), "Palette"),
    (Some(Command::FindFile), "Files"),
    (Some(Command::SearchInFiles), "Search"),
    (Some(Command::NewTerminal), "New"),
    (Some(Command::SplitSideBySide), "Split"),
    (Some(Command::MinimizeTerminal), "Minimize"),
    (None, "Focus"),
    (Some(Command::Settings), "Settings"),
];

/// One key of the bar: a short word for what it does and its key caps.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BarKey {
    /// The word after the keys, such as "Palette".
    pub(crate) label: &'static str,
    /// One label, or one per focus key while they don't share their modifiers.
    pub(crate) keys: Vec<KeyLabel>,
}

/// The keys of the bar as `config` binds them on `platform`. A command without a key is left
/// out.
pub(crate) fn bar_keys(config: &Config, platform: Platform) -> Vec<BarKey> {
    SHOWN
        .iter()
        .map(|&(command, label)| BarKey {
            label,
            keys: match command {
                Some(command) => config.key_label(command, platform).into_iter().collect(),
                None => config.focus_key_labels(platform),
            },
        })
        .filter(|key| !key.keys.is_empty())
        .collect()
}

/// A key or a press of a mouse button, which hides the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    /// A modifier pressed and released with no other key, which GPUI sends as a key too.
    LoneModifier,
    /// Any other key, or a press of a mouse button, with the modifiers `held` down.
    KeyOrPress(Modifiers),
}

/// Whether the keys bar shows, and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeysBar {
    #[default]
    Hidden,
    /// `⌘` is down alone, and the bar shows once it has been held for `HOLD`.
    Waiting,
    /// `⌘` has been held alone for `HOLD`, and the bar shows until it is released.
    Held,
    /// "Show the keys" showed the bar, which shows until the next key or click. The modifiers
    /// don't hide it.
    Shown,
    /// A key or a press came while `⌘` was down, and the bar stays hidden until `⌘` is
    /// released.
    Spent,
}

impl KeysBar {
    /// The bar after the modifiers held down changed to `held` on `platform`. Only macOS waits
    /// for a hold, because a terminal takes Ctrl and Alt held down on Linux and Windows. Any
    /// other modifiers end the wait and hide the bar that the hold showed.
    #[must_use]
    pub(crate) fn after_modifiers(self, held: Modifiers, platform: Platform) -> KeysBar {
        let cmd_alone = platform == Platform::MacOs
            && held
                == Modifiers {
                    platform: true,
                    ..Modifiers::default()
                };
        match self {
            KeysBar::Hidden if cmd_alone => KeysBar::Waiting,
            KeysBar::Waiting | KeysBar::Held if !cmd_alone => KeysBar::Hidden,
            KeysBar::Spent if !held.platform => KeysBar::Hidden,
            KeysBar::Hidden
            | KeysBar::Waiting
            | KeysBar::Held
            | KeysBar::Shown
            | KeysBar::Spent => self,
        }
    }

    /// The bar once `⌘` has been held for `HOLD` since `after_modifiers` gave `Waiting`.
    #[must_use]
    pub(crate) fn after_hold(self) -> KeysBar {
        match self {
            KeysBar::Waiting => KeysBar::Held,
            KeysBar::Hidden | KeysBar::Held | KeysBar::Shown | KeysBar::Spent => self,
        }
    }

    /// The bar after `input`. A lone modifier changes nothing, because the modifiers alone
    /// decide while `⌘` is held, and they don't hide the bar that "Show the keys" showed. Any
    /// other key or press hides the bar, and keeps it hidden while `⌘` stays down.
    #[must_use]
    pub(crate) fn after_input(self, input: Input) -> KeysBar {
        match input {
            Input::LoneModifier => self,
            Input::KeyOrPress(held) if held.platform => KeysBar::Spent,
            Input::KeyOrPress(_) => KeysBar::Hidden,
        }
    }

    /// Whether the window draws the bar.
    pub(crate) fn is_shown(self) -> bool {
        match self {
            KeysBar::Held | KeysBar::Shown => true,
            KeysBar::Hidden | KeysBar::Waiting | KeysBar::Spent => false,
        }
    }
}

#[cfg(test)]
mod tests;
