//! Shell integration (ADR 0005 and ADR 0013): what Ruta adds to a shell's start, the folders
//! that a shell's prompt prints in OSC 7 and OSC 9;9 sequences, and the OSC 133 marks around
//! its prompt and each command, with the exit status of each command. This module is in the
//! pure core.

use std::time::{Duration, Instant};

use crate::osc::Sequence;

mod folder;
mod start;

pub(crate) use folder::{FOLDER_NUMBERS, folder};

pub(crate) use start::IntegrationStart;
#[cfg(unix)]
pub(crate) use start::STARTUP_FILES;

/// Whether a new shell starts with shell integration, from `shell-integration` in the config
/// file (`docs/design.md`, "Terminal features").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellIntegration {
    On,
    Off,
}

/// A mark that a shell prints in OSC 133 around its prompt and each command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandMark {
    /// `A`: the prompt starts.
    PromptStart,
    /// `B`: the prompt ends, and the line the user types starts.
    CommandLineStart,
    /// `C`: the command starts to run.
    CommandStart,
    /// `D`: the command ended.
    CommandEnd(ExitStatus),
}

/// How a terminal's last command ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExitStatus {
    /// The shell reported no exit code.
    #[default]
    Unknown,
    /// The command exited with code 0.
    Clean,
    /// The command exited with this nonzero code.
    Failed(i32),
}

/// What a terminal's shell reported last in OSC 133 marks: the command that runs and the
/// last command that ended. A terminal whose shell prints no marks keeps the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CommandReport {
    /// When the `C` mark of the command that runs now arrived.
    command_start: Option<Instant>,
    /// When the last `C` mark arrived, which a `D` mark doesn't clear.
    latest_start: Option<Instant>,
    last_ended: Option<EndedCommand>,
    /// Whether the last mark started the prompt or the command line, so the shell waits at
    /// its prompt.
    at_prompt: bool,
}

/// A command whose shell printed its `D` mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EndedCommand {
    /// When the `D` mark arrived.
    pub(crate) at: Instant,
    /// The time from the command's `C` mark to its `D` mark, or `None` when the shell printed
    /// no `C` mark since the last `D` mark.
    pub(crate) run_time: Option<Duration>,
    pub(crate) exit_status: ExitStatus,
}

impl EndedCommand {
    /// When the command's `C` mark arrived, or `None` without one.
    pub(crate) fn started(&self) -> Option<Instant> {
        self.run_time
            .and_then(|run_time| self.at.checked_sub(run_time))
    }
}

impl CommandReport {
    /// The report after `mark`, which arrived at `now`.
    #[must_use]
    pub(crate) fn after(self, mark: CommandMark, now: Instant) -> CommandReport {
        match mark {
            CommandMark::PromptStart | CommandMark::CommandLineStart => CommandReport {
                at_prompt: true,
                ..self
            },
            CommandMark::CommandStart => CommandReport {
                command_start: Some(now),
                latest_start: Some(now),
                at_prompt: false,
                ..self
            },
            CommandMark::CommandEnd(exit_status) => CommandReport {
                command_start: None,
                latest_start: self.latest_start,
                last_ended: Some(EndedCommand {
                    at: now,
                    run_time: self.command_start.map(|start| now.duration_since(start)),
                    exit_status,
                }),
                at_prompt: false,
            },
        }
    }

    /// When the `C` mark of the command that runs now arrived, or `None` when a `D` mark
    /// followed the last `C` mark.
    pub(crate) fn command_start(&self) -> Option<Instant> {
        self.command_start
    }

    /// The last command that ended, or `None` before the first `D` mark.
    pub(crate) fn last_ended(&self) -> Option<EndedCommand> {
        self.last_ended
    }

    /// Whether the shell's last mark was `A` or `B`, so it waits at its prompt. A shell that
    /// printed no mark may run a command that no mark told of.
    pub(crate) fn is_at_prompt(&self) -> bool {
        self.at_prompt
    }

    /// Whether a `C` mark arrived after `instant`.
    pub(crate) fn started_after(&self, instant: Instant) -> bool {
        self.latest_start.is_some_and(|start| start > instant)
    }
}

/// The numbers of the OSC sequences that hold the marks that shell integration prints.
pub(crate) const COMMAND_MARK_NUMBERS: &[&[u8]] = &[b"133"];

/// The mark of a complete OSC sequence, which is an OSC 133 sequence that may end in options
/// after a `;`. A cut sequence reports none, because no mark is that long.
pub(crate) fn command_mark(sequence: Sequence) -> Option<CommandMark> {
    let Sequence::Whole(sequence) = sequence else {
        return None;
    };
    let mark = sequence.strip_prefix(b"133;")?;
    let (kind, rest) = mark.split_first()?;
    let first_option = match rest {
        [] => None,
        [b';', options @ ..] => options.split(|&byte| byte == b';').next(),
        _ => return None,
    };
    match kind {
        b'A' => Some(CommandMark::PromptStart),
        b'B' => Some(CommandMark::CommandLineStart),
        b'C' => Some(CommandMark::CommandStart),
        b'D' => Some(CommandMark::CommandEnd(exit_status(first_option))),
        _ => None,
    }
}

/// The exit status of a `D` mark whose first option is `code`.
fn exit_status(code: Option<&[u8]>) -> ExitStatus {
    let code = code
        .and_then(|code| std::str::from_utf8(code).ok())
        .and_then(|code| code.parse::<i32>().ok());
    match code {
        None => ExitStatus::Unknown,
        Some(0) => ExitStatus::Clean,
        Some(code) => ExitStatus::Failed(code),
    }
}

#[cfg(test)]
mod tests;
