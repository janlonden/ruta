//! What the context menu lists, and what the arrow keys do to the list, from `docs/design.md`,
//! section "Mouse". This module is in the pure core.

use std::path::PathBuf;

use crate::command::{Command, Platform};
use crate::config::{Config, KeyLabel};
use crate::grid::TerminalId;
use crate::links::Target;
use crate::list::{self, List};
use crate::pointer::{Area, Position};

/// What an item does when it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    /// A command, which runs from where the keyboard returns, as its key would there. In the
    /// menu of a title row it acts on the focused terminal, which the right-click has focused.
    Command(Command),
    /// Restores this minimized terminal.
    Restore(TerminalId),
    /// Closes this minimized terminal.
    CloseMinimized(TerminalId),
    /// Copies this path, which may differ from the sidebar's selection while a preview is open.
    CopyPath(PathBuf),
    OpenInEditor(PathBuf),
    /// Opens a terminal in this folder, as "New terminal" opens one in the focused terminal's.
    NewTerminalIn(PathBuf),
    /// Hands this path to the system.
    Handoff(Handoff, PathBuf),
    /// Opens a link in the focused terminal's text, as a click with the link modifier does.
    OpenLink(Target),
    /// Copies a link: its URL, or a path as the terminal's text shows it.
    CopyLink(String),
}

/// The link under the pointer of a right-click in a terminal's text: a URL, or a path that
/// the check of the file system has found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextMenuLink {
    /// What the link opens.
    pub(crate) target: Target,
    /// The link's characters as the terminal's text shows them.
    pub(crate) text: String,
}

/// What the window hands a path to the system for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handoff {
    /// Selects the file in Finder, or in the file manager over the desktop portal on Linux.
    ShowInFileManager,
    /// Opens the file with the system's default app for it.
    OpenWithDefaultApp,
}

/// One entry of the context menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    /// What the entry says.
    pub(crate) label: &'static str,
    /// The key as the platform writes it, such as `⌘T`.
    pub(crate) key: Option<KeyLabel>,
    /// What the entry runs.
    pub(crate) choice: Choice,
}

/// The default is a menu with no items. No open menu has it: `list_view::take_key` leaves it
/// in the view only while the menu's own value takes a key.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Menu {
    items: Vec<Item>,
    selected: usize,
}

impl Menu {
    fn new(items: Vec<Item>) -> Menu {
        Menu { items, selected: 0 }
    }

    /// The menu of a terminal's title row.
    pub(crate) fn for_terminal(config: &Config, platform: Platform) -> Menu {
        let named =
            |label, command| item(config, platform, label, command, Choice::Command(command));
        let command = |command: Command| named(command.label(), command);
        // The menu belongs to one terminal, so the design shortens the names of four commands.
        Menu::new(vec![
            command(Command::NewTerminal),
            command(Command::SplitSideBySide),
            command(Command::SplitOneAboveTheOther),
            named("Minimize", Command::MinimizeTerminal),
            named("Zoom", Command::ZoomTerminal),
            named("Close", Command::CloseTerminal),
            named("Rename", Command::RenameTerminal),
            command(Command::DistributeEvenly),
        ])
    }

    /// The menu of a right-click in a terminal's text. Copy shows only while the terminal has
    /// a `selection`, and a `link` under the pointer adds Open link and Copy link first.
    pub(crate) fn for_text(
        selection: bool,
        link: Option<TextMenuLink>,
        config: &Config,
        platform: Platform,
    ) -> Menu {
        let command = |command: Command| {
            item(
                config,
                platform,
                command.label(),
                command,
                Choice::Command(command),
            )
        };
        let link_items = link.into_iter().flat_map(|TextMenuLink { target, text }| {
            // An OSC 8 hyperlink shows other text than its URL, and a path shows the text that
            // resolved to it (`docs/design.md`, Mouse).
            let copied = match &target {
                Target::Url(url) => url.clone(),
                Target::File { .. } => text,
            };
            [
                Item {
                    label: "Open link",
                    key: None,
                    choice: Choice::OpenLink(target),
                },
                Item {
                    label: "Copy link",
                    key: None,
                    choice: Choice::CopyLink(copied),
                },
            ]
        });
        let copy = selection.then(|| command(Command::Copy));
        let rest = [
            Command::Paste,
            Command::SelectAll,
            Command::Find,
            Command::ClearScrollback,
        ]
        .map(command);
        Menu::new(link_items.chain(copy).chain(rest).collect())
    }

    /// The menu of a minimized terminal, which sits at `position` in the minimized bar.
    pub(crate) fn for_minimized(
        id: TerminalId,
        position: usize,
        config: &Config,
        platform: Platform,
    ) -> Menu {
        Menu::new(vec![
            Item {
                label: "Restore",
                key: config.key_label(Command::RestoreMinimized(position), platform),
                choice: Choice::Restore(id),
            },
            Item {
                label: "Close",
                key: None,
                choice: Choice::CloseMinimized(id),
            },
        ])
    }

    /// The menu of a sidebar entry at `path`, whose new terminal starts in `folder`: the
    /// entry itself for a folder, and the folder of a file.
    pub(crate) fn for_sidebar_entry(
        path: PathBuf,
        folder: PathBuf,
        config: &Config,
        platform: Platform,
    ) -> Menu {
        let item =
            |command: Command, choice| item(config, platform, command.label(), command, choice);
        Menu::new(vec![
            item(Command::CopyPath, Choice::CopyPath(path.clone())),
            item(Command::OpenInEditor, Choice::OpenInEditor(path.clone())),
            item(Command::NewTerminalHere, Choice::NewTerminalIn(folder)),
            item(
                Command::ShowInFileManager,
                Choice::Handoff(Handoff::ShowInFileManager, path.clone()),
            ),
            item(
                Command::OpenWithDefaultApp,
                Choice::Handoff(Handoff::OpenWithDefaultApp, path),
            ),
            item(
                Command::CloseAllFolders,
                Choice::Command(Command::CloseAllFolders),
            ),
        ])
    }

    /// The entries, top to bottom.
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }

    /// The index of the selected entry.
    pub(crate) fn selected_index(&self) -> usize {
        self.selected
    }

    /// The selected item, or `None` in a menu with no items.
    pub(crate) fn selected(&self) -> Option<&Item> {
        self.items.get(self.selected)
    }
}

impl List for Menu {
    type Choice = Choice;

    fn select_next(self) -> Menu {
        let selected = list::next(self.selected, self.items.len());
        Menu { selected, ..self }
    }

    fn select_previous(self) -> Menu {
        let selected = list::previous(self.selected, self.items.len());
        Menu { selected, ..self }
    }

    fn chosen(&self) -> Option<Choice> {
        self.selected().map(|item| item.choice.clone())
    }
}

/// Where the top left corner of a menu of `size` goes for a right-click `at` a position in a
/// window of `window`: at the pointer, moved in so the menu stays `margin` inside the window.
pub(crate) fn placed(at: Position, size: Area, window: Area, margin: f32) -> Position {
    Position {
        x: at.x.min(window.width - size.width - margin).max(margin),
        y: at.y.min(window.height - size.height - margin).max(margin),
    }
}

fn item(
    config: &Config,
    platform: Platform,
    label: &'static str,
    command: Command,
    choice: Choice,
) -> Item {
    Item {
        label,
        key: config.key_label(command, platform),
        choice,
    }
}

#[cfg(test)]
mod tests;
