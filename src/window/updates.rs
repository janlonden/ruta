//! The update pill at the right end of the toolbar and what the palette's entries of an Update
//! do (`docs/design.md`, Updates). This module is in the shell.

use gpui::{App, Context, IntoElement, MouseButton, SharedString, Window, prelude::*};

use super::{RutaWindow, home_folder};
use crate::command::Platform;
use crate::look::UPDATE_PILL_ICON;
use crate::over_grid::Transition;
use crate::shell_program::Shell;
use crate::toolbar::Pill;
use crate::update;
use crate::updates;

impl RutaWindow {
    /// The update pill, with `label` or, as `pill` says, its icon and `label` in a tooltip. A
    /// click on it installs the Update, or restarts Ruta once an install changed the program
    /// file.
    pub(super) fn render_update_pill(
        label: SharedString,
        pill: Pill,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        Self::render_pill("update-pill", label.clone(), UPDATE_PILL_ICON, pill, cx)
            .debug_selector(move || format!("update-pill: {label}"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    // The toolbar under the pill would start to move the window.
                    cx.stop_propagation();
                    if let Some(target) = updates::offer(cx).map(|offer| offer.target()) {
                        this.run(target, window, cx);
                    }
                }),
            )
    }

    /// Installs the Update, from a click on the update pill or the palette's "Install Ruta":
    /// opens the terminal "Update Ruta", which splits the focused terminal, and types the
    /// install command into its shell (`docs/design.md`, Updates). While the terminal that
    /// this window opened for the install is open, it focuses that terminal instead.
    pub(super) fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A closed terminal's id stays here, and the arrangement never gives it to another one.
        let open = self
            .install_terminal
            .filter(|id| self.terminals.contains_key(id));
        if let Some(id) = open {
            if let Some(shown) = self.arrangement.show(id, self.cell_shape(window, cx)) {
                self.set_arrangement(shown, window, cx);
                self.change_over_grid(Transition::TerminalTakesKeyboard, window, cx);
            }
            return;
        }
        // A refused split leaves the keyboard where it is, so the preview stays open with it.
        if !self.has_room_to_open_terminal(window, cx) {
            return;
        }
        let shell = update::install_runs_powershell(Platform::current()).then(Shell::login);
        let split = self.longer_side(window, cx);
        let Some(id) = self.split_terminal(split, &home_folder(), shell.as_ref(), window, cx)
        else {
            return;
        };
        self.install_terminal = Some(id);
        let rename = update::install_terminal_rename();
        self.change_arrangement(|arrangement| arrangement.rename(id, &rename), window, cx);
        let Some(view) = self.terminal(id) else {
            return;
        };
        let platform = Platform::current();
        let line = format!("{}{}", install_command(cx), platform.enter());
        view.read(cx).pty().write(line.into_bytes());
    }

    /// Opens the page of the Update's Release in the browser.
    pub(super) fn open_release_notes(cx: &App) {
        if let Some(update) = updates::update(cx) {
            cx.open_url(&update.url);
        }
    }
}

/// The install command that the terminal "Update Ruta" runs.
#[cfg(not(test))]
fn install_command(_cx: &App) -> &'static str {
    crate::update::install_command(Platform::current())
}

/// The command that a test puts in place of the install command, so that it installs nothing.
#[cfg(test)]
pub(super) struct InstallCommand(pub(super) String);

#[cfg(test)]
impl gpui::Global for InstallCommand {}

/// The test's `InstallCommand`. A test that sets none fails here, and so never runs the real
/// install.
#[cfg(test)]
fn install_command(cx: &App) -> &str {
    &cx.global::<InstallCommand>().0
}
