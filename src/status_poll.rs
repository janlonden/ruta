//! A round of the status poll, from `docs/design.md`, sections "Titles and marks" and
//! "Windows and quitting": what the process probe and each terminal's shell said turns into
//! the titles and marks that changed, the Claude Code sessions the shell host must hear of,
//! whether to save and whether Claude Code started. This module is in the pure core, and the
//! window asks the probe and applies the result.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::arrangement::Arrangement;
use crate::claude_notifications::offer;
use crate::claude_session::{self, SessionId};
use crate::grid::TerminalId;
use crate::process_probe::Answer;
use crate::shell_integration::EndedCommand;
use crate::status::{Found, Round};

/// What a round of the poll learned of one terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Probed {
    pub(crate) id: TerminalId,
    /// What the process probe found of the terminal's shell.
    pub(crate) answer: Answer,
    /// The last command whose end the shell reported with an OSC 133 `D` mark.
    pub(crate) last_ended: Option<EndedCommand>,
}

/// What the poll keeps from one round to the next: each terminal's folder, so that a `cd`
/// starts a save, and the Claude Code session that the shell host was told of each terminal,
/// so that it hears only of a change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusPoll {
    folders: HashMap<TerminalId, PathBuf>,
    told: HashMap<TerminalId, Option<SessionId>>,
}

/// What a round asks of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Changes {
    /// The arrangement with the titles and marks that changed, or `None` when none did.
    pub(crate) arrangement: Option<Arrangement>,
    /// The terminals whose Claude Code session the shell host must hear of, with the session.
    pub(crate) sessions: Vec<(TerminalId, Option<SessionId>)>,
    /// Whether a terminal's folder changed since the last round, so that a crash after a `cd`
    /// restores the new folder.
    pub(crate) save: bool,
    /// Whether a terminal started Claude Code since the last round.
    pub(crate) claude_code_started: bool,
}

impl StatusPoll {
    /// Takes a round in which the process probe and the shells said `probed` of the terminals
    /// of `arrangement`. `sessions` is the Claude Code session read of each terminal, or `None`
    /// when the window reads no session files. `window_active` says whether the window is the
    /// active window.
    #[must_use]
    pub(crate) fn round(
        self,
        arrangement: &Arrangement,
        probed: &[Probed],
        sessions: Option<Vec<(TerminalId, Option<SessionId>)>>,
        window_active: bool,
        round: Round,
    ) -> (StatusPoll, Changes) {
        let found: Vec<(TerminalId, Found)> = probed
            .iter()
            .map(|probed| {
                let command = probed.answer.foreground.as_ref();
                let found = Found {
                    command: command.map(|foreground| foreground.name.as_str()),
                    last_ended: probed.last_ended,
                };
                (probed.id, found)
            })
            .collect();
        let claude_code_started = arrangement.new_commands(&found).any(|(id, _)| {
            probed
                .iter()
                .any(|probed| probed.id == id && claude_code(&probed.answer).is_some())
        });
        let folders: HashMap<TerminalId, PathBuf> = probed
            .iter()
            .filter_map(|probed| Some((probed.id, probed.answer.folder.clone()?)))
            .collect();
        let save = folders
            .iter()
            .any(|(id, folder)| self.folders.get(id).is_some_and(|before| before != folder));
        let (told, sessions) = match sessions {
            Some(sessions) => {
                let changed = claude_session::changed_sessions(&self.told, &sessions)
                    .into_iter()
                    .map(|(id, session)| (id, session.cloned()))
                    .collect();
                (sessions.into_iter().collect(), changed)
            }
            None => (self.told, Vec::new()),
        };
        let changes = Changes {
            arrangement: arrangement.poll(&found, window_active, round),
            sessions,
            save,
            claude_code_started,
        };
        (StatusPoll { folders, told }, changes)
    }

    /// The Claude Code session that the shell host was told of terminal `id`, which "Reopen
    /// closed terminal" resumes.
    pub(crate) fn claude_session(&self, id: TerminalId) -> Option<&SessionId> {
        self.told.get(&id)?.as_ref()
    }
}

/// The process of the Claude Code in the foreground of the shell of `answer`, whose number
/// names its session file, or `None` when the shell runs something else or nothing.
pub(crate) fn claude_code(answer: &Answer) -> Option<u32> {
    let foreground = answer.foreground.as_ref()?;
    offer::is_claude_code(&foreground.name, foreground.program.as_deref()).then_some(foreground.pid)
}

#[cfg(test)]
mod tests;
