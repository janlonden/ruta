//! The window's status poll: once per `STATUS_INTERVAL` the window asks the process probe
//! about every terminal's shell, reads the session file of each Claude Code it finds, and
//! applies what a round of `status_poll` returns. The rounds share one timer with the folder
//! poll (`RutaWindow::poll`). This module is in the shell.

use std::time::Instant;

use gpui::{App, AsyncWindowContext, Context, WeakEntity, Window};

use super::{RutaWindow, claude_session};
use crate::claude_session::TerminalSessions;
use crate::grid::TerminalId;
use crate::process_probe::{self, Answer, ProbedShell};
use crate::pty::Pty;
use crate::settings;
use crate::status::Round;
use crate::status_poll::Probed;

/// What a round of the status poll takes from the process probe and the session files.
struct RoundInput {
    /// The probe's answer for each of the window's terminals.
    found: Vec<(TerminalId, Answer)>,
    /// The Claude Code session read of each terminal, or `None` when the round reads no
    /// session files.
    sessions: Option<TerminalSessions>,
    /// When the probe started to ask.
    asked: Instant,
}

/// The shells that a round of the status poll asks the process probe about, taken from the
/// window on the main thread.
struct Question {
    /// Each terminal, in the order of `shells`.
    ids: Vec<TerminalId>,
    /// The shell of each terminal.
    shells: Vec<ProbedShell>,
    /// A command whose C mark arrives after this instant ends the rest of the folder poll, so
    /// the instant is taken before the probe asks.
    asked: Instant,
}

impl Question {
    /// Asks the process probe about each shell, and reads the sessions that `sessions` reads
    /// for the probe's answers.
    fn ask(
        self,
        sessions: impl FnOnce(&[(TerminalId, Answer)]) -> Option<TerminalSessions>,
    ) -> RoundInput {
        let found: Vec<(TerminalId, Answer)> = self
            .ids
            .into_iter()
            .zip(process_probe::probe(&self.shells))
            .collect();
        let sessions = sessions(&found);
        RoundInput {
            found,
            sessions,
            asked: self.asked,
        }
    }
}

/// Takes a round of the status poll, or fails once the window has closed.
pub(super) async fn take_status_round(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    let input = probe(this, cx).await?;
    this.update_in(cx, |this, window, cx| {
        this.take_round(input, window, cx);
    })
}

impl RutaWindow {
    /// Takes a round of the status poll on the main thread, so that a window that opens on
    /// running shells, after the last window closed or at a launch, shows each terminal's title
    /// and mark from its first frame (`docs/design.md`, "Titles and marks"). The timer's rounds
    /// ask on the background executor because they come every `STATUS_INTERVAL`, but this
    /// round comes once per window that opens, as the question at a window's close does. On
    /// macOS and Linux its probe costs a few system calls per shell, and on Windows one
    /// snapshot of the processes. The round reads no session file, because that is disk, and
    /// the poll's next round reads them.
    pub(super) fn take_first_status_round(&mut self, window: &Window, cx: &mut Context<Self>) {
        let input = self.question(cx).ask(|_| None);
        self.take_round(input, window, cx);
    }

    /// The question about each terminal's shell for a round that starts now.
    fn question(&self, cx: &App) -> Question {
        let asked = Instant::now();
        let (ids, shells) = self
            .terminals
            .iter()
            .map(|(&id, terminal)| (id, terminal.view.read(cx).pty().probed_shell()))
            .unzip();
        Question { ids, shells, asked }
    }

    /// Takes the round of the status poll of `input` and applies its changes.
    fn take_round(&mut self, input: RoundInput, window: &Window, cx: &mut Context<Self>) {
        let RoundInput {
            found,
            sessions,
            asked,
        } = input;
        let probed: Vec<Probed> = found
            .into_iter()
            .map(|(id, answer)| {
                let pty = self.terminal(id).map(|view| view.read(cx).pty());
                let report = pty.map_or_default(Pty::command_report);
                Probed {
                    id,
                    answer,
                    command_start: report.command_start(),
                    last_ended: report.last_ended(),
                    reported_folder: pty.and_then(Pty::reported_folder),
                    at_prompt: report.is_at_prompt(),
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
            asked,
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
/// Code it finds, or an error once the window has closed. The timer takes a round every
/// `STATUS_INTERVAL`, the probe lists every process on the system on Windows and the session
/// files are on disk, so the background executor asks once for all the terminals
/// (`docs/rust-standards.md`, Ownership and speed). Claude Code writes its file a moment after
/// it starts, so each round reads the file again, which also catches an id that changes while
/// the process runs.
async fn probe(
    this: &WeakEntity<RutaWindow>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<RoundInput> {
    let (question, sessions_folder) = this.update(cx, |this, cx| {
        (this.question(cx), claude_session::sessions_folder(cx))
    })?;
    let input = cx
        .background_executor()
        .spawn(async move {
            question.ask(|found| sessions_folder.map(|folder| claude_session::read(&folder, found)))
        })
        .await;
    Ok(input)
}
