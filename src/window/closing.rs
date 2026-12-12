//! A window's part of "Reopen closed terminal": what the close command keeps of a terminal,
//! and the reopen that brings it back (`docs/design.md`, Grid and terminals). This module is in
//! the shell.

use std::time::SystemTime;

use gpui::{App, Context, Window};

use super::{NewShell, RutaWindow, home_folder};
use crate::arrangement::Arrangement;
use crate::closed_terminals::ClosedTerminal;
use crate::grid::TerminalId;
use crate::shell_host::RestoredShell;
use crate::status::Status;

impl RutaWindow {
    /// Closes terminal `id` for the close command, and keeps what "Reopen closed terminal"
    /// brings back of it (`docs/design.md`, Grid and terminals).
    pub(super) fn close_terminal(
        &mut self,
        id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(closed) = self.closed_terminal(id, cx) {
            self.closed_terminals = std::mem::take(&mut self.closed_terminals).with(closed);
        }
        self.remove_terminal(id, Arrangement::close, window, cx);
    }

    /// What "Reopen closed terminal" brings back of terminal `id` if it closes now.
    fn closed_terminal(&self, id: TerminalId, cx: &App) -> Option<ClosedTerminal> {
        let pty = self.terminal(id)?.read(cx).pty();
        Some(ClosedTerminal {
            rect: self.arrangement.rect_of(id)?,
            grid: self.arrangement.grid().size(),
            name: self
                .arrangement
                .status(id)
                .and_then(Status::name)
                .map(str::to_owned),
            folder: pty.folder().unwrap_or_else(home_folder),
            text: pty.text(),
            claude_session: self.status_poll.claude_session(id).cloned(),
            closed: SystemTime::now(),
        })
    }

    /// Brings back the terminal that the close command ended last, with its rectangle, its
    /// rename, its folder and its old output above a new shell, and resumes the Claude Code
    /// session that ran in it (`docs/design.md`, Grid and terminals). Does nothing when the
    /// window has no closed terminal or no room for it, which keeps it for a later reopen.
    pub(super) fn reopen_closed_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(newest) = self.closed_terminals.newest() else {
            return;
        };
        let cell = self.cell_shape(window, cx);
        let Ok((arrangement, id)) = self.arrangement.reopen(newest.rect, newest.grid, cell) else {
            return;
        };
        let Some((closed, rest)) = std::mem::take(&mut self.closed_terminals).take_newest() else {
            return;
        };
        self.closed_terminals = rest;
        let utc_offset = crate::local_time::utc_offset(closed.closed_seconds());
        let restored = RestoredShell {
            restored_text: closed.reopened_text(utc_offset),
            claude_session: closed.claude_session,
        };
        let start = NewShell {
            folder: &closed.folder,
            shell: self.shell_to_run(None, cx),
            size: self.text_size(&arrangement, id, window, cx),
            restored,
        };
        self.open_placed(&arrangement, id, start, closed.name.as_deref(), window, cx);
    }
}
