//! The macOS menu bar, from `docs/design.md`, section "Mouse". This module is in the shell.
//! Each item runs the action of a command and shows its key, the config file doesn't change
//! which items there are, and Linux and Windows have no menu bar.

use gpui::{App, Global, Menu, MenuItem};

use crate::actions::{MinimizeWindow, RestoreMinimized, ZoomWindow, action};
use crate::command::Command;
use crate::palette::restore_label;

/// The titles of the minimized terminals of the window that has the focus, in the order of
/// its minimized bar.
#[derive(Default)]
struct Minimized(Vec<String>);

impl Global for Minimized {}

/// The menus, with one item in the window menu per title in `minimized`.
fn menus(minimized: &[String]) -> Vec<Menu> {
    // Every other command, and each one that someone adds, has the palette's name in the menus.
    #[allow(clippy::wildcard_enum_match_arm)]
    let command = |command: Command| MenuItem::Action {
        // The design's names, which are shorter than the palette's for three commands. The app
        // menu of a macOS app names its settings "Settings…".
        name: match command {
            Command::ShowFileTree => "Show file tree",
            Command::ShowChangesList => "Show changes list",
            Command::Settings => "Settings…",
            Command::ZoomTerminal => "Zoom terminal",
            other => other.label(),
        }
        .into(),
        action: action(command),
        os_action: None,
        checked: false,
        disabled: false,
    };
    let window_items = [
        command(Command::MinimizeTerminal),
        command(Command::ZoomTerminal),
    ]
    .into_iter()
    .chain(minimized.iter().enumerate().map(|(position, title)| {
        MenuItem::action(restore_label(title), RestoreMinimized(position))
    }))
    .chain([
        MenuItem::separator(),
        MenuItem::action("Minimize", MinimizeWindow),
        MenuItem::action("Zoom", ZoomWindow),
    ]);
    vec![
        Menu::new(crate::APP_NAME).items([
            command(Command::About),
            MenuItem::separator(),
            command(Command::Settings),
            MenuItem::separator(),
            command(Command::Quit),
            command(Command::EndAllAndQuit),
        ]),
        Menu::new("File").items([
            command(Command::NewWindow),
            command(Command::NewTerminal),
            command(Command::SplitSideBySide),
            command(Command::SplitOneAboveTheOther),
            command(Command::CloseTerminal),
        ]),
        Menu::new("Edit").items([
            command(Command::Copy),
            command(Command::Paste),
            command(Command::SelectAll),
            command(Command::Find),
            command(Command::ClearScrollback),
        ]),
        Menu::new("View").items([
            command(Command::ToggleSidebar),
            command(Command::ShowFileTree),
            command(Command::ShowChangesList),
            command(Command::CommandPalette),
            command(Command::FindFile),
            command(Command::DistributeEvenly),
            command(Command::IncreaseFontSize),
            command(Command::DecreaseFontSize),
            command(Command::ResetFontSize),
            command(Command::ToggleFullScreen),
        ]),
        Menu::new("Window").items(window_items),
    ]
}

/// Sets the menu bar again, with the keys that the bindings have now. `bind_keys` calls it,
/// so a change of keys in the config file reaches the menu bar.
pub(crate) fn refresh(cx: &mut App) {
    if cfg!(target_os = "macos") {
        let titles = cx
            .try_global::<Minimized>()
            .map(|minimized| minimized.0.clone());
        cx.set_menus(menus(&titles.unwrap_or_default()));
    }
}

/// Lists the minimized terminals of the window that has the focus in the window menu.
pub(crate) fn set_minimized(titles: Vec<String>, cx: &mut App) {
    if cx
        .try_global::<Minimized>()
        .is_some_and(|minimized| minimized.0 == titles)
    {
        return;
    }
    cx.set_global(Minimized(titles));
    refresh(cx);
}

#[cfg(test)]
mod tests;
