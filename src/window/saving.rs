//! A window's part of saving and restoring the arrangement, and the confirmation before the
//! window closes, from `docs/design.md`, section "Windows and quitting". This module is in the
//! shell.

use std::path::Path;

use gpui::{App, Bounds, Context, Window};

use super::{RutaWindow, home_folder};
use crate::confirmation_view::ask_before_ending;
use crate::pty::Shell;
use crate::saved::{SavedWindow, WindowBounds};
use crate::settings;

impl RutaWindow {
    /// A window rebuilt from a saved one, with an idle shell in each terminal's folder and
    /// the sidebar as it was.
    pub(crate) fn from_saved(
        shell: Shell,
        saved: &SavedWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = settings::config(cx);
        let restored = saved.rebuild(config.grid, &home_folder(), Path::is_dir);
        let mut this = RutaWindow::with_arrangement(shell, restored.arrangement, window, cx);
        for terminal in restored.terminals {
            let name = terminal.name.as_deref();
            this.start_shell(terminal.id, &terminal.folder, name, window, cx);
        }
        this.sidebar_view()
            .update(cx, |view, cx| view.set_state(saved.sidebar, cx));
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
        SavedWindow::new(&self.arrangement, Some(bounds), sidebar, |id| {
            let terminal = self.terminals.get(&id);
            let folder = terminal
                .and_then(|terminal| terminal.view.read(cx).pty().folder())
                .unwrap_or_else(home_folder);
            let name = self
                .arrangement
                .status(id)
                .and_then(|status| status.name().map(str::to_string));
            (folder, name)
        })
    }
}

/// Makes the window's close button ask first when a command is running.
pub(super) fn ask_before_closing(window: &mut Window, cx: &mut Context<RutaWindow>) {
    let this = cx.weak_entity();
    window.on_window_should_close(cx, move |window, cx| {
        let running = this
            .read_with(cx, RutaWindow::has_running_command)
            .unwrap_or(false);
        if !running {
            return true;
        }
        let close = ask_before_ending(
            "A command is running in this window.",
            "Closing the window ends it.",
            "Close",
            window,
            cx,
        );
        let handle = window.window_handle();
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
    });
}
