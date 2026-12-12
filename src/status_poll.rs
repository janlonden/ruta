//! A round of the status poll, from `docs/design.md`, sections "Titles and marks" and
//! "Windows and quitting": what the process probe and each terminal's shell said turns into
//! the titles and marks that changed, the Claude Code sessions the shell host must hear of,
//! whether to save and whether Claude Code started. This module is in the pure core, and the
//! window asks the probe and applies the result.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::arrangement::Arrangement;
use crate::claude_notifications::offer;
use crate::claude_session::{self, SessionId, TerminalSessions};
use crate::grid::TerminalId;
use crate::process_probe::Answer;
use crate::shell_integration::{CommandReport, EndedCommand};
use crate::status::{Found, Round};

/// How often the window asks for the command in the foreground of each terminal. Nothing
/// signals a change of the foreground process group, so the window polls it.
pub(crate) const STATUS_INTERVAL: Duration = Duration::from_millis(500);

/// What a round of the poll learned of one terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Probed {
    pub(crate) id: TerminalId,
    /// What the process probe found of the terminal's shell.
    pub(crate) answer: Answer,
    /// When the `C` mark of the command that runs now arrived, by the shell's OSC 133 marks.
    pub(crate) command_start: Option<Instant>,
    /// The last command whose end the shell reported with an OSC 133 `D` mark.
    pub(crate) last_ended: Option<EndedCommand>,
    /// The folder that the shell reported last through shell integration (OSC 7 or OSC 9;9).
    pub(crate) reported_folder: Option<PathBuf>,
    /// Whether the shell's last OSC 133 mark says that it waits at its prompt.
    pub(crate) at_prompt: bool,
}

/// What the poll keeps from one round to the next: each terminal's folder, so that a `cd`
/// starts a save, the Claude Code session that the shell host was told of each terminal,
/// so that it hears only of a change, the terminals whose folder poll rests, and whether the
/// rounds rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusPoll {
    folders: HashMap<TerminalId, PathBuf>,
    told: HashMap<TerminalId, Option<SessionId>>,
    /// What the last round found, or `None` before the first round.
    last_round: Option<LastRound>,
    /// When input last went to a terminal's shell or its output last arrived.
    last_input_or_output: Option<Instant>,
}

/// What the poll keeps of the last round to decide whether the polls rest.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LastRound {
    /// When the probe started to ask about the shells.
    asked: Instant,
    /// The terminals whose shell the probe found idle at its prompt in the folder it reported
    /// last.
    resting: HashSet<TerminalId>,
    /// Whether the round found every shell idle at its prompt with no notification that waits
    /// for a round, and no input or output arrived since the round before it asked.
    idle_at_prompt: bool,
}

/// What a round asks of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Changes {
    /// The arrangement with the titles and marks that changed, or `None` when none did.
    pub(crate) arrangement: Option<Arrangement>,
    /// The terminals whose Claude Code session the shell host must hear of, with the session.
    pub(crate) sessions: TerminalSessions,
    /// Whether a terminal's folder changed since the last round, so that a crash after a `cd`
    /// restores the new folder.
    pub(crate) save: bool,
    /// Whether a terminal started Claude Code since the last round.
    pub(crate) claude_code_started: bool,
    /// The focused terminal's folder, which the sidebar follows.
    pub(crate) focused_folder: Option<PathBuf>,
}

/// What the window's folder poll and status poll wait for before their next turn
/// (`RutaWindow::poll`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    /// Both polls rest, so only a wake ends the wait.
    Wake,
    /// The folder poll rests, so a wake or the end of the time until the status round ends the
    /// wait.
    WakeOrTimer(Duration),
    /// The folder poll runs, so only the end of the time ends the wait. A wake meanwhile asks
    /// for nothing that the next turn doesn't do.
    Timer(Duration),
}

impl StatusPoll {
    /// Takes a round in which the process probe, which started to ask at `asked`, and the
    /// shells said `probed` of the terminals of `arrangement`. `sessions` is the Claude Code
    /// session read of each terminal, or `None` when the window reads no session files.
    /// `window_active` says whether the window is the active window.
    #[must_use]
    pub(crate) fn take_round(
        self,
        arrangement: &Arrangement,
        probed: &[Probed],
        asked: Instant,
        sessions: Option<TerminalSessions>,
        window_active: bool,
        round: Round,
    ) -> (StatusPoll, Changes) {
        let found: Vec<(TerminalId, Found)> = probed
            .iter()
            .map(|probed| {
                let command = probed.answer.foreground.as_ref();
                let found = Found {
                    command: command.map(|foreground| foreground.name.as_str()),
                    command_start: probed.command_start,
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
        let resting = probed
            .iter()
            .filter(|probed| {
                probed.answer.foreground.is_none()
                    && probed.at_prompt
                    && probed.reported_folder.is_some()
                    && probed.answer.folder == probed.reported_folder
            })
            .map(|probed| probed.id)
            .collect();
        let focused_folder = arrangement.focused().and_then(|focused| {
            probed
                .iter()
                .find(|probed| probed.id == focused)
                .and_then(|probed| probed.answer.folder.clone())
        });
        let polled = arrangement.poll(&found, window_active, round);
        // A round that comes right after a key may ask before the shell has read it, so a
        // round rests only when the shell has had a whole round's time to act on its input.
        let quiet_since_last_round = self.last_input_or_output.is_none_or(|input_or_output| {
            self.last_round
                .as_ref()
                .is_some_and(|last| input_or_output <= last.asked)
        });
        let idle_at_prompt = quiet_since_last_round
            && !probed.is_empty()
            && probed
                .iter()
                .all(|probed| probed.answer.foreground.is_none() && probed.at_prompt)
            && !polled
                .as_ref()
                .unwrap_or(arrangement)
                .has_waiting_notification();
        let changes = Changes {
            arrangement: polled,
            sessions,
            save,
            claude_code_started,
            focused_folder,
        };
        let poll = StatusPoll {
            folders,
            told,
            last_round: Some(LastRound {
                asked,
                resting,
                idle_at_prompt,
            }),
            last_input_or_output: self.last_input_or_output,
        };
        (poll, changes)
    }

    /// Whether the folder poll rests for terminal `id`, whose shell reported `report` in its
    /// OSC 133 marks (`docs/design.md`, Sidebar). It rests while the last round found the shell
    /// idle at its prompt in the folder it reported last, and no command started since the
    /// probe asked. The shell then reports a new folder at its next prompt, so the window
    /// needn't ask the system for it. A shell that prints no marks, such as nu, which may
    /// report its folder, tells of no command that starts, so its folder poll runs.
    pub(crate) fn folder_poll_rests(&self, id: TerminalId, report: CommandReport) -> bool {
        self.last_round
            .as_ref()
            .is_some_and(|last| last.resting.contains(&id) && !report.started_after(last.asked))
    }

    /// Whether the window takes no round of the status poll (`docs/design.md`, "Titles and
    /// marks"). The rounds rest while the last one found every shell idle at its prompt, with
    /// no notification that waits for a round, and no input went to a shell and no output
    /// arrived since the probe of the round before it asked. A command that a shell starts
    /// without a `C` mark goes unseen until then.
    pub(crate) fn rests(&self) -> bool {
        self.last_round.as_ref().is_some_and(|last| {
            last.idle_at_prompt
                && self
                    .last_input_or_output
                    .is_none_or(|input_or_output| input_or_output <= last.asked)
        })
    }

    /// What the polls wait for when `focused` is the focused terminal with its shell's report
    /// of OSC 133 marks, the status round is due after `until_round` and the folder poll ticks
    /// each `folder_interval`.
    pub(crate) fn wait(
        &self,
        focused: Option<(TerminalId, CommandReport)>,
        until_round: Duration,
        folder_interval: Duration,
    ) -> Wait {
        let folder_poll_rests =
            focused.is_some_and(|(id, report)| self.folder_poll_rests(id, report));
        match (folder_poll_rests, self.rests()) {
            (true, true) => Wait::Wake,
            (true, false) => Wait::WakeOrTimer(until_round),
            (false, true) => Wait::Timer(folder_interval),
            (false, false) => Wait::Timer(folder_interval.min(until_round)),
        }
    }

    /// Whether the next turn of the polls takes a status round, when the round is due after
    /// `until_round`. Otherwise it follows the focused terminal's folder.
    pub(crate) fn is_round_due(&self, until_round: Duration) -> bool {
        until_round.is_zero() && !self.rests()
    }

    /// The poll after input went to a terminal's shell or its output arrived at `at`, which
    /// ends the rest of the rounds.
    #[must_use]
    pub(crate) fn after_input_or_output(self, at: Instant) -> StatusPoll {
        StatusPoll {
            last_input_or_output: Some(at),
            ..self
        }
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
