//! How the app ends and what a window's close button does: the question first, what the app
//! saves, what it does with the shells of the shell host, and whether it quits or restarts.
//! `docs/design.md`, sections "Windows and quitting" and "Updates", has the rules. This module
//! is in the pure core.

use std::path::PathBuf;

use crate::confirmation::{ending_commands, restart_ending_terminals};

/// How the app ends.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ending {
    /// A quit, which leaves the shells running in the shell host.
    Quit,
    /// "End all terminals and quit", which ends every shell first.
    EndAll,
    /// A restart that starts this path, the program file or the app bundle around it, after
    /// the app quit.
    Restart(PathBuf, Shells),
    /// A quit that leaves a shell host of another protocol version and its shells running and
    /// saves nothing, so that a later launch of either Ruta finds both as they were. It is the
    /// Cancel of the question that a launch which found that shell host asks.
    LeaveOtherVersion,
}

/// What a restart does with the shells of the shell host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shells {
    /// The new program speaks the shell host's protocol version, and its launch shows the
    /// shells that run.
    Kept,
    /// The new program speaks another version. The restart ends this many shells, and the
    /// launch restores the saved windows with new shells.
    Ended(usize),
    /// The shell host speaks another version than this program. The restart ends it with
    /// this many shells, and the launch starts a new one.
    OtherVersionEnded(usize),
}

/// The question before an ending or a close, with the answer that goes ahead. Cancel is the
/// other answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Confirmation {
    pub(crate) message: String,
    pub(crate) detail: Option<String>,
    pub(crate) answer: &'static str,
}

/// What the app does to end, in this order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub(crate) save: Save,
    pub(crate) shells: ShellsAtEnd,
    pub(crate) then: Then,
}

/// What the app saves before it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Save {
    /// The windows with the shells their terminals show, for a launch that shows them again.
    WithShells,
    /// The windows without shells, for a launch that starts a new shell in each terminal.
    WithoutShells,
    /// Nothing, and no save after it either.
    Nothing,
}

/// What the app does with the shells of the shell host before it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellsAtEnd {
    /// Leaves them running.
    Leave,
    /// Ends every shell of the shell host, which then exits.
    EndAll,
    /// Ends every shell of the shell host of another protocol version, and waits until it has
    /// exited.
    EndOtherVersion,
}

/// How the app ends once it saved and dealt with the shells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    Quit,
    /// Starts this path once the app has quit.
    Restart(PathBuf),
}

impl Ending {
    /// What the app asks first, or `None` when the ending asks nothing. `running` counts the
    /// commands that run in every shell of the shell host, which only "End all terminals and
    /// quit" asks about.
    pub(crate) fn confirmation(&self, running: impl FnOnce() -> usize) -> Option<Confirmation> {
        match self {
            Ending::Quit | Ending::Restart(_, Shells::Kept) | Ending::LeaveOtherVersion => None,
            Ending::EndAll => {
                let (message, detail) = ending_commands(running(), "Quitting")?;
                Some(Confirmation {
                    message,
                    detail: Some(detail),
                    answer: "Quit",
                })
            }
            Ending::Restart(_, Shells::Ended(count) | Shells::OtherVersionEnded(count)) => {
                Some(Confirmation {
                    message: restart_ending_terminals(*count)?,
                    detail: None,
                    answer: "Restart",
                })
            }
        }
    }

    /// The ending that Cancel picks, or `None` when Cancel leaves the app running. A launch
    /// that found a shell host of another version has no terminal that works, so its Cancel
    /// quits.
    #[must_use]
    pub(crate) fn cancelled(&self) -> Option<Ending> {
        match self {
            Ending::Restart(_, Shells::OtherVersionEnded(_)) => Some(Ending::LeaveOtherVersion),
            Ending::Quit
            | Ending::EndAll
            | Ending::Restart(_, Shells::Kept | Shells::Ended(_))
            | Ending::LeaveOtherVersion => None,
        }
    }

    /// What the app does to end this way.
    #[must_use]
    pub(crate) fn plan(self) -> Plan {
        let (save, shells, then) = match self {
            Ending::Quit => (Save::WithShells, ShellsAtEnd::Leave, Then::Quit),
            Ending::EndAll => (Save::WithoutShells, ShellsAtEnd::EndAll, Then::Quit),
            Ending::Restart(path, Shells::Kept) => {
                (Save::WithShells, ShellsAtEnd::Leave, Then::Restart(path))
            }
            Ending::Restart(path, Shells::Ended(_)) => (
                Save::WithoutShells,
                ShellsAtEnd::EndAll,
                Then::Restart(path),
            ),
            Ending::Restart(path, Shells::OtherVersionEnded(_)) => (
                Save::WithoutShells,
                ShellsAtEnd::EndOtherVersion,
                Then::Restart(path),
            ),
            Ending::LeaveOtherVersion => (Save::Nothing, ShellsAtEnd::Leave, Then::Quit),
        };
        Plan { save, shells, then }
    }
}

/// What a window's close button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Close {
    /// The last window closes and leaves its shells running for the next window.
    KeepTerminals,
    /// One of several windows closes and ends its shells.
    EndTerminals,
    /// One of several windows with a running command asks first, and then ends its shells.
    AskFirst(Confirmation),
}

impl Close {
    /// What the close button of a window does while `other_windows` other Ruta windows are
    /// open. `running` says whether a command runs in the window.
    pub(crate) fn of(other_windows: usize, running: impl FnOnce() -> bool) -> Close {
        if other_windows == 0 {
            return Close::KeepTerminals;
        }
        if !running() {
            return Close::EndTerminals;
        }
        Close::AskFirst(Confirmation {
            message: "A command is running in this window.".into(),
            detail: Some("Closing the window ends it.".into()),
            answer: "Close",
        })
    }
}

#[cfg(test)]
mod tests;
