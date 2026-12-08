//! Shell integration (ADR 0005 and ADR 0013): what Ruta adds to a shell's start, the folders
//! that a shell's prompt prints in OSC 7 and OSC 9;9 sequences, and the OSC 133 marks around
//! its prompt and each command, with the exit status of each command. This module is in the
//! pure core.

use std::time::{Duration, Instant};

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
/// The longest OSC sequence the scanner keeps. A percent-encoded path of `PATH_MAX` (4096
/// bytes on Linux) fits, and a longer sequence reports no folder.
const LONGEST_SEQUENCE: usize = 16 * 1024;

#[cfg(any(windows, test))]
mod folder;
mod start;

#[cfg(any(windows, test))]
pub(crate) use folder::FolderScanner;

pub(crate) use start::{Integration, STARTUP_FILES};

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
    running_since: Option<Instant>,
    last_ended: Option<EndedCommand>,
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

impl CommandReport {
    /// The report after `mark`, which arrived at `now`.
    #[must_use]
    pub(crate) fn after(self, mark: CommandMark, now: Instant) -> CommandReport {
        match mark {
            CommandMark::PromptStart | CommandMark::CommandLineStart => self,
            CommandMark::CommandStart => CommandReport {
                running_since: Some(now),
                ..self
            },
            CommandMark::CommandEnd(exit_status) => CommandReport {
                running_since: None,
                last_ended: Some(EndedCommand {
                    at: now,
                    run_time: self.running_since.map(|since| now.duration_since(since)),
                    exit_status,
                }),
            },
        }
    }

    /// The exit status of the last command that ended, `Unknown` before the first.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only the tests read the report until the ended mark uses it"
        )
    )]
    pub(crate) fn exit_status(&self) -> ExitStatus {
        self.last_ended
            .map_or(ExitStatus::Unknown, |command| command.exit_status)
    }

    /// When the command that runs now started, or `None` when the shell printed no `C` mark
    /// since its last `D` mark.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only the tests read the report until the ended mark uses it"
        )
    )]
    pub(crate) fn running_since(&self) -> Option<Instant> {
        self.running_since
    }

    /// The last command that ended, or `None` before the first `D` mark.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only the tests read the report until the ended mark uses it"
        )
    )]
    pub(crate) fn last_ended(&self) -> Option<EndedCommand> {
        self.last_ended
    }
}

/// Finds the OSC 133 marks that shell integration prints in a terminal's output, which
/// arrives in reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CommandMarkScanner {
    sequences: Sequences,
}

impl CommandMarkScanner {
    /// The marks that `output` holds, in their order.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // from read to read instead of returning a new scanner. The vector allocates only for a
    // read with a mark.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Vec<CommandMark> {
        output
            .iter()
            .filter_map(|&byte| self.sequences.step(byte).and_then(command_mark))
            .collect()
    }
}

/// The OSC sequences in a terminal's output, which arrives in reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sequences {
    state: State,
    /// The bytes of the OSC sequence so far, between `ESC ]` and its end.
    sequence: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Text,
    /// After an `ESC` in text.
    Escape,
    /// Inside an OSC sequence.
    Sequence,
    /// After an `ESC` inside an OSC sequence, which `\` makes the sequence's end.
    SequenceEscape,
}

impl Sequences {
    /// The OSC sequence that `byte` completes, without its `ESC ]` and its end.
    fn step(&mut self, byte: u8) -> Option<&[u8]> {
        let (state, complete) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape, b'\\') => (State::Text, true),
            (State::Sequence, ESCAPE) => (State::SequenceEscape, false),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => (State::Text, false),
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, false)
            }
            (State::Escape | State::SequenceEscape, b']') => {
                self.sequence.clear();
                (State::Sequence, false)
            }
            (State::Text | State::Escape | State::SequenceEscape, ESCAPE) => (State::Escape, false),
            (State::Text | State::Escape | State::SequenceEscape, _) => (State::Text, false),
        };
        self.state = state;
        complete.then_some(self.sequence.as_slice())
    }
}

/// The mark of a complete OSC 133 sequence, which may end in options after a `;`.
fn command_mark(sequence: &[u8]) -> Option<CommandMark> {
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
