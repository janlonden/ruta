//! The commands that a window runs, from `docs/design.md`, section "Keyboard". This module is
//! in the shell. A key, the palette, the context menu and the menu bar dispatch a command's
//! action, and `run_command` turns it into the window's change.

use gpui::{Action, Context, Div, Window, prelude::*};

use super::RutaWindow;
use crate::actions::{Focus, Resize, RestoreMinimized, Swap, action};
use crate::command::Command;
use crate::config::THEME_MODE;
use crate::grid::Split;
use crate::keyboard::Keyboard;
use crate::menu::Handoff;
use crate::over_grid::Transition;
use crate::palette::Scope;
use crate::preview::Place;
use crate::sidebar::{Sidebar, View};
use crate::themes::ThemeMode;
use crate::{look, settings};

/// The commands that the window runs and whose action carries no value, each with its
/// action. The window makes them once, because its root element listens for them on every
/// render.
pub(super) fn plain_window_commands() -> Vec<(Command, Box<dyn Action>)> {
    Command::ALL
        .into_iter()
        .filter(|command| command.runs_in_window() && !carries_value(*command))
        .map(|command| (command, action(command)))
        .collect()
}

/// Whether the command's action carries a value, such as a direction. `on_boxed_action` hands
/// its listener the action it was registered with and not the one dispatched, so these
/// commands get a listener of their action's type.
fn carries_value(command: Command) -> bool {
    matches!(
        command,
        Command::Focus(_) | Command::Swap(_) | Command::Resize(_) | Command::RestoreMinimized(_)
    )
}

impl RutaWindow {
    /// Adds a listener to the window's root element for each command that
    /// `Command::runs_in_window` gives the window.
    pub(super) fn on_commands(&self, root: Div, cx: &Context<Self>) -> Div {
        self.plain_commands
            .iter()
            .fold(root, |root, (command, registered)| {
                let command = *command;
                root.on_boxed_action(
                    registered.as_ref(),
                    cx.listener(move |this, _: &dyn Action, window, cx| {
                        this.run_command(command, window, cx);
                    }),
                )
            })
            .on_action(cx.listener(|this, &Focus(direction): &Focus, window, cx| {
                this.run_command(Command::Focus(direction), window, cx);
            }))
            .on_action(cx.listener(|this, &Swap(direction): &Swap, window, cx| {
                this.run_command(Command::Swap(direction), window, cx);
            }))
            .on_action(
                cx.listener(|this, &Resize(direction): &Resize, window, cx| {
                    this.run_command(Command::Resize(direction), window, cx);
                }),
            )
            .on_action(cx.listener(
                |this, &RestoreMinimized(position): &RestoreMinimized, window, cx| {
                    this.run_command(Command::RestoreMinimized(position), window, cx);
                },
            ))
    }

    /// Runs a command that `Command::runs_in_window` gives the window.
    fn run_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.run_command_from(command, None, window, cx);
    }

    /// Runs a command of a button in the preview, which acts on the preview's file wherever
    /// the keyboard is. The button keeps the keyboard where it is.
    pub(super) fn run_from_preview(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_command_from(command, Some(Keyboard::Preview), window, cx);
    }

    /// Runs `command` as if the keyboard were in `from`, or from where it is when `from` is
    /// `None`. A box over the window and the preview close first when `Transition::Command`
    /// says so.
    fn run_command_from(
        &mut self,
        command: Command,
        from: Option<Keyboard>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_over_grid(Transition::Command(command), window, cx);
        let from = from.unwrap_or_else(|| self.keyboard(window, cx));
        match command {
            Command::CommandPalette => self.open_palette(Scope::All, window, cx),
            Command::NewTerminal => self.split_focused(self.longer_side(window, cx), window, cx),
            Command::NewTerminalInFolder => Self::new_terminal_in_chosen_folder(window, cx),
            Command::SplitSideBySide => self.split_focused(Split::SideBySide, window, cx),
            Command::SplitOneAboveTheOther => {
                self.split_focused(Split::OneAboveTheOther, window, cx);
            }
            Command::CloseTerminal => self.close_focused(window, cx),
            Command::ReopenClosedTerminal => self.reopen_closed_terminal(window, cx),
            Command::Focus(direction) => self.focus_towards(direction, window, cx),
            Command::Swap(direction) => {
                self.change_arrangement(
                    |arrangement| arrangement.swap_towards(direction).ok(),
                    window,
                    cx,
                );
            }
            Command::Resize(direction) => {
                self.change_arrangement(
                    |arrangement| arrangement.resize(direction).ok(),
                    window,
                    cx,
                );
            }
            Command::DistributeEvenly => {
                self.change_arrangement(
                    |arrangement| Some(arrangement.distribute_evenly()),
                    window,
                    cx,
                );
            }
            // The font size commands change every window, so they don't touch this one.
            Command::IncreaseFontSize => settings::increase_font_size(cx),
            Command::DecreaseFontSize => settings::decrease_font_size(cx),
            Command::ResetFontSize => settings::reset_font_size(cx),
            // The reload of the config file applies the appearance to every window.
            Command::SwitchLightAndDark => {
                let mode = ThemeMode::opposite_of(look::appearance(cx));
                settings::write(THEME_MODE, mode.name(), cx);
            }
            Command::FollowSystemAppearance => {
                settings::write(THEME_MODE, ThemeMode::System.name(), cx);
            }
            Command::ToggleFullScreen => window.toggle_fullscreen(),
            Command::Settings => self.open_palette(Scope::Settings, window, cx),
            Command::ChooseTheme => {
                self.open_theme_picker(look::appearance(cx), window, cx);
            }
            Command::OpenConfig => Self::open_config(window, cx),
            Command::MinimizeTerminal => self.minimize_focused(window, cx),
            Command::ZoomTerminal => self.toggle_zoom(window, cx),
            Command::RestoreMinimized(position) => self.restore_at(position, window, cx),
            Command::RenameTerminal => self.rename_focused(window, cx),
            Command::ToggleSidebar => self.toggle_sidebar(window, cx),
            Command::ShowFileTree => self.show_view(View::FileTree, window, cx),
            Command::ShowChangesList => self.show_view(View::ChangesList, window, cx),
            Command::ShowIgnoredFiles => {
                self.sidebar_listing().update(cx, |listing, cx| {
                    listing.act(Sidebar::toggle_ignored, cx);
                });
            }
            Command::CloseAllFolders => {
                self.change_sidebar(Sidebar::close_all_folders, cx);
            }
            Command::FindFile => self.open_palette(Scope::Files, window, cx),
            Command::SearchInFiles => self.open_palette(Scope::InFiles, window, cx),
            Command::CopyPath => self.copy_current_path(from, window, cx),
            Command::OpenInEditor => self.open_current_in_editor(from, window, cx),
            Command::NewTerminalHere => self.new_terminal_here(window, cx),
            Command::ShowInFileManager => {
                self.hand_off_current(Handoff::ShowInFileManager, from, window, cx);
            }
            Command::OpenWithDefaultApp => {
                self.hand_off_current(Handoff::OpenWithDefaultApp, from, window, cx);
            }
            Command::About => Self::about(window, cx),
            Command::ShowWelcome => self.show_welcome(window, cx),
            Command::ShowKeys => self.show_keys_bar(window, cx),
            Command::ShowPreviewBeside => self.place_preview(Place::Beside, window, cx),
            Command::ShowPreviewOver => self.place_preview(Place::Over, window, cx),
            // `Command::runs_in_window` leaves these to the app, a terminal, the sidebar, the
            // palette and the preview, so their actions never reach this listener.
            Command::Quit
            | Command::EndAllAndQuit
            | Command::NewWindow
            | Command::Copy
            | Command::Paste
            | Command::SelectAll
            | Command::Find
            | Command::ClearScrollback
            | Command::ScrollPageUp
            | Command::ScrollPageDown
            | Command::ScrollToTop
            | Command::ScrollToBottom
            | Command::SidebarSelectNext
            | Command::SidebarSelectPrevious
            | Command::SidebarOpenFolder
            | Command::SidebarCloseFolder
            | Command::SidebarOpenEntry
            | Command::SidebarLeave
            | Command::PaletteSelectNext
            | Command::PaletteSelectPrevious
            | Command::PaletteRun
            | Command::PaletteDismiss
            | Command::PaletteOtherAppearance
            | Command::PaletteNextScope
            | Command::PalettePreviousScope
            | Command::ClosePreview
            | Command::ToggleMarkdownSource
            | Command::ToggleSideBySideDiff => {}
        }
    }
}
