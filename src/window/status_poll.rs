//! The window's status poll: once per `STATUS_INTERVAL` the window asks the process probe
//! about every terminal's shell, reads the session file of each Claude Code it finds, and
//! applies what a round of `status_poll` returns. The rounds share one timer with the folder
//! poll (`RutaWindow::poll`). This module is in the shell.

use std::time::{Duration, Instant};

use gpui::{AsyncWindowContext, Context, WeakEntity, Window};

use super::{RutaWindow, claude_session};
use crate::claude_session::TerminalSessions;
use crate::grid::TerminalId;
use crate::process_probe::{self, Answer};
use crate::pty::Pty;
use crate::settings;
use crate::status::Round;
use crate::status_poll::Probed;

/// How often the window asks for the command in the foreground of each terminal. Nothing
/// signals a change of the foreground process group, so the window polls it.
pub(crate) const STATUS_INTERVAL: Duration = Duration::from_millis(500);

/// What a round of the status poll takes from the background executor: the probe's answer for
/// each of the window's terminals, the Claude Code session read of each, or `None` when the
/// window reads no session files, and when the probe started to ask.
type RoundInput = (Vec<(TerminalId, Answer)>, Option<TerminalSessions>, Instant);

/// Takes a round of the status poll, or fails once the window has closed.
pub(super) async fn take_status_round(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    let (found, sessions, asked) = probe(this, cx).await?;
    this.update_in(cx, |this, window, cx| {
        this.take_round(found, sessions, asked, window, cx);
    })
}

impl RutaWindow {
    /// Takes the round of the status poll in which the probe, which started to ask at `asked`,
    /// answered `found` and the session files said `sessions`, and applies its changes.
    fn take_round(
        &mut self,
        found: Vec<(TerminalId, Answer)>,
        sessions: Option<TerminalSessions>,
        asked: Instant,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let probed: Vec<Probed> = found
            .into_iter()
            .map(|(id, answer)| {
                let pty = self.terminal(id).map(|view| view.read(cx).pty());
                let report = pty.map_or_default(Pty::command_report);
                Probed {
                    id,
                    answer,
                    last_ended: report.last_ended(),
                    reported_folder: pty.and_then(Pty::reported_folder),
                    at_prompt: report.is_at_prompt(),
                    asked,
                }
            })
            .collect();
        // The shell's marks carry the instants of `Instant::now`, so the round's instant comes
        // from the same clock.
        let round = Round {
            now: Instant::now(),
            notify_after: settings::config(cx).notify_after,
        };
        let (poll, changes) = std::mem::take(&mut self.status_poll).take_round(
            &self.arrangement,
            &probed,
            sessions,
            window.is_window_active(),
            round,
        );
        self.status_poll = poll;
        if let Some(arrangement) = changes.arrangement {
            self.set_arrangement(arrangement, window, cx);
        }
        if changes.save {
            crate::windows::save_soon(cx);
        }
        if changes.claude_code_started {
            crate::claude_notifications::claude_code_started(cx);
        }
        if let Some(folder) = changes.focused_folder {
            self.follow_folder(folder, cx);
        }
        for (id, session) in changes.sessions {
            if let Some(view) = self.terminal(id) {
                view.read(cx).pty().record_claude_session(session.as_ref());
            }
        }
    }
}

/// What the probe answers for each of the window's terminals, with the session of each Claude
/// Code it finds, or an error once the window has closed. The probe lists every process on
/// the system on Windows and the session files are on disk, so the background executor asks
/// once for all the terminals (`docs/rust-standards.md`, Ownership and speed). Claude Code
/// writes its file a moment after it starts, so each round reads the file again, which also
/// catches an id that changes while the process runs.
async fn probe(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<RoundInput> {
    // A command whose C mark arrives after this instant ends the rest of the folder poll, so
    // the instant is taken before the probe asks.
    let asked = Instant::now();
    let (ids, shells, sessions_folder) = this.update(cx, |this, cx| {
        let (ids, shells): (Vec<TerminalId>, Vec<_>) = this
            .terminals
            .iter()
            .map(|(&id, terminal)| (id, terminal.view.read(cx).pty().probed_shell()))
            .unzip();
        (ids, shells, claude_session::sessions_folder(cx))
    })?;
    let found = cx
        .background_executor()
        .spawn(async move {
            let found: Vec<(TerminalId, Answer)> =
                ids.into_iter().zip(process_probe::probe(&shells)).collect();
            let sessions = sessions_folder.map(|folder| claude_session::read(&folder, &found));
            (found, sessions, asked)
        })
        .await;
    Ok(found)
}
