//! A window's part of saving and restoring the arrangement, and what its close button does:
//! the last window keeps its terminals, and another one asks before it ends a running command.
//! `docs/design.md`, section "Windows and quitting", has the rules. This module is in the
//! shell.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{App, Bounds, Context, Window};

use super::{RutaWindow, home_folder};
use crate::confirmation_view::ask_before_ending;
use crate::ending::Close;
use crate::grid::TerminalId;
use crate::pty::Pty;
use crate::saved::{Restored, SavedWindow, WindowBounds};
use crate::shell_program::Shell;
use crate::sidebar::SidebarState;

impl RutaWindow {
    /// A window rebuilt from a saved one, with the sidebar as it was. A terminal that showed
    /// a shell that still runs in the shell host shows it again, and every other terminal gets
    /// an idle shell in its folder, below the text that a shell host saved of its old shell.
    pub(crate) fn from_saved(
        shell: Shell,
        restored: Restored,
        sidebar: SidebarState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = RutaWindow::with_arrangement(shell, restored.arrangement, window, cx);
        for terminal in restored.terminals {
            let name = terminal.name.as_deref();
            let file = terminal.terminal_file.as_deref();
            let folder = &terminal.folder;
            if let Some(hosted) = terminal.shell {
                this.show_hosted_shell(terminal.id, hosted, folder, name, window, cx);
            } else {
                let restored = super::shell_host::take_restored_shell(file, cx);
                this.start_shell(terminal.id, folder, None, name, &restored, window, cx);
            }
        }
        this.change_sidebar(|current| current.set_state(sidebar), cx);
        this.focus_terminal(window, cx);
        this
    }

    /// The window as a launch would restore it.
    pub(crate) fn saved(&self, window: &Window, cx: &App) -> SavedWindow {
        // GPUI opens a window with its content size but reports the size of its frame, which
        // includes the title bar. The window would grow by that much on every launch.
        let bounds = match window.window_bounds() {
            gpui::WindowBounds::Windowed(frame) => Bounds {
                origin: frame.origin,
                size: window.viewport_size(),
            },
            other => other.get_bounds(),
        };
        let bounds = WindowBounds {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
        };
        let sidebar = self.sidebar_state(cx);
        let pty = |id: TerminalId| {
            self.terminals
                .get(&id)
                .map(|terminal| terminal.view.read(cx).pty())
        };
        SavedWindow::new(
            &self.arrangement,
            Some(bounds),
            sidebar,
            |id| pty(id).and_then(Pty::folder).unwrap_or_else(home_folder),
            |id| pty(id).map(Pty::shell_id),
        )
    }

    /// Starts a save when the folder of a terminal changed since the last poll, so a crash
    /// after a `cd` restores the new folder (`docs/design.md`, Windows and quitting). A new
    /// terminal started its own save when it joined the arrangement.
    pub(super) fn save_after_folder_change(&mut self, cx: &mut Context<Self>) {
        let folders: HashMap<TerminalId, PathBuf> = self
            .terminals
            .iter()
            .filter_map(|(&id, terminal)| Some((id, terminal.view.read(cx).pty().folder()?)))
            .collect();
        let changed = folders
            .iter()
            .any(|(id, folder)| self.folders.get(id).is_some_and(|before| before != folder));
        self.folders = folders;
        if changed {
            crate::windows::save_soon(cx);
        }
    }
}

/// Makes the window's close button keep the terminals of the last window, and end the
/// terminals of one of several windows after asking when a command is running in it
/// (`docs/design.md`, Windows and quitting).
pub(super) fn on_close(window: &mut Window, cx: &mut Context<RutaWindow>) {
    let this = cx.weak_entity();
    window.on_window_should_close(cx, move |window, cx| {
        let handle = window.window_handle();
        let other_windows = cx
            .windows()
            .iter()
            .filter(|other| {
                other.window_id() != handle.window_id() && other.downcast::<RutaWindow>().is_some()
            })
            .count();
        let running = || {
            this.read_with(cx, RutaWindow::has_running_command)
                .unwrap_or(false)
        };
        match Close::of(other_windows, running) {
            Close::KeepTerminals => {
                // The update fails only once the window is gone already.
                this.update(cx, |this, cx| {
                    this.detach_terminals(cx);
                    crate::windows::remember_closed(this.saved(window, cx), cx);
                })
                .ok();
                true
            }
            Close::EndTerminals => true,
            Close::AskFirst(question) => {
                let close = ask_before_ending(
                    &question.message,
                    question.detail.as_deref(),
                    question.answer,
                    window,
                    cx,
                );
                cx.spawn(async move |cx| {
                    if close.await {
                        // The update fails only once the window is gone already.
                        handle
                            .update(cx, |_, window, _| window.remove_window())
                            .ok();
                    }
                })
                .detach();
                false
            }
        }
    });
}
