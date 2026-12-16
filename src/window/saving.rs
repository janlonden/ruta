//! A window's part of saving and restoring the arrangement, and what its close button does:
//! the last window keeps its terminals, and another one asks before it ends a running command.
//! `docs/design.md`, section "Windows and quitting", has the rules. This module is in the
//! shell.

use gpui::{App, Bounds, Context, Window};

use super::{NewShell, RutaWindow, ShellToShow, TakeOut, home_folder};
use crate::arrangement::Arrangement;
use crate::confirmation_view::ask_before_ending;
use crate::ending::Close;
use crate::grid::TerminalId;
use crate::pty::Pty;
use crate::saved::{Restored, SavedWindow, TerminalStart, WindowBounds};
use crate::shell_host_connection;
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
        // A restore is the one place where the arrangement holds terminals without views: the
        // saved arrangement places them all at once, with their rectangles, the minimized ones
        // and the focus, and no step of `Arrangement` adds a terminal at a saved place. The
        // loop below gives each one its view or takes it out before this function returns,
        // so nothing draws or saves the window while the two records differ.
        let mut this = RutaWindow::with_arrangement(shell, restored.arrangement, window, cx);
        // The sidebar's width decides the size of each new shell.
        this.change_sidebar(|current| current.set_state(sidebar), cx);
        for terminal in restored.terminals {
            let folder = &terminal.folder;
            // A shell that ended since the launch listed it takes its terminal out, as an exit
            // does.
            let (started, take_out): (_, TakeOut) = match terminal.start {
                TerminalStart::Running(shell) => {
                    (ShellToShow::attach(shell, folder, cx), Arrangement::exit)
                }
                TerminalStart::New { terminal_file } => {
                    let file = terminal_file.as_deref();
                    let start = NewShell {
                        folder,
                        shell: this.shell_to_run(None, cx),
                        size: this.text_size(&this.arrangement, terminal.id, window, cx),
                        restored: shell_host_connection::take_restored_shell(file, cx),
                    };
                    (this.start_shell(start, cx), Arrangement::close)
                }
            };
            match started {
                Some(started) => {
                    let placed = this.arrangement.clone();
                    let name = terminal.name.as_deref();
                    this.add_terminal(&placed, terminal.id, started, name, window, cx);
                }
                None => this.take_out_terminal(terminal.id, take_out, window, cx),
            }
        }
        this.take_first_status_round(window, cx);
        this.focus_terminal(window, cx);
        // The saved arrangement came with its focus, so no change of the arrangement moved it.
        this.follow_focus(window, cx);
        this
    }

    /// The window as a launch would restore it.
    pub(crate) fn saved(&self, window: &Window, cx: &App) -> SavedWindow {
        // GPUI opens a window with its content size but reports the size of its frame, which
        // includes the title bar. The window would grow by that much on every launch.
        // Any other kind of GPUI's WindowBounds is saved as GPUI gives it.
        #[allow(clippy::wildcard_enum_match_arm)]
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
