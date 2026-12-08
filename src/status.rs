//! A terminal's title and its mark, from `docs/design.md`, section "Titles and marks". This
//! module is in the pure core. The arrangement keeps one status per terminal, and the window
//! asks each PTY for the command in the foreground and passes it to `Arrangement::poll`.

use crate::grid::TerminalId;

/// What a terminal shows next to its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The shell waits at its prompt.
    Idle,
    /// The shell has a command in the foreground.
    Running,
    /// The program rang the bell, and the terminal hasn't been the focused terminal of the
    /// active window since.
    Attention,
    /// The terminal is minimized and its command ended while it was.
    Ended,
}

/// Where a terminal is when its program rings the bell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The focused terminal of the active window.
    Focused,
    /// Another terminal of the active window, on the grid or minimized.
    InActiveWindow,
    /// A terminal of a window that isn't the active window.
    InInactiveWindow,
}

/// What a bell does to a terminal that gets the attention mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bell {
    /// The status with the attention mark.
    pub(crate) status: Status,
    /// Whether the terminal posts a notification, because its window isn't the active
    /// window (`docs/design.md`, "Notifications").
    pub(crate) notifies: bool,
}

/// A minimized terminal as the minimized bar and the command palette list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MinimizedTerminal {
    /// The terminal.
    pub(crate) id: TerminalId,
    /// Its title.
    pub(crate) title: String,
    /// Its mark.
    pub(crate) mark: Mark,
}

/// The most characters of a title that a program sets which the app keeps.
pub(crate) const PROGRAM_TITLE_LENGTH: usize = 200;

/// `text` that a program sent, without its control characters and cut at `length`
/// characters. Any program can send text, and a title row or a notification shows it.
pub(crate) fn program_text(text: &str, length: usize) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(length)
        .collect()
}

/// A terminal's title and mark, and what they come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Status {
    shell: String,
    /// The name of the command in the foreground, while there is one.
    command: Option<String>,
    name: Option<String>,
    /// The title the program set with OSC 0 or OSC 2, until it resets it.
    program_title: Option<String>,
    minimized: bool,
    /// The name of the command that ended while the terminal was minimized.
    ended: Option<String>,
    /// Whether the program rang the bell, and the terminal hasn't been the focused terminal
    /// of the active window since.
    attention: bool,
}

impl Status {
    /// The status of a terminal whose shell has the given name, such as `zsh`.
    pub(crate) fn new(shell: &str) -> Status {
        Status {
            shell: shell.to_string(),
            command: None,
            name: None,
            program_title: None,
            minimized: false,
            ended: None,
            attention: false,
        }
    }

    /// Takes the title the program set, or `None` when it reset its title. An empty title
    /// resets it too, as in xterm. Any program can set a title, so control characters drop
    /// and the title stops at `PROGRAM_TITLE_LENGTH` characters, which keeps a title row and
    /// the window's title readable. Returns `None` when the title stays the same, because a
    /// shell may set it at every prompt.
    #[must_use]
    pub(crate) fn set_program_title(&self, title: Option<&str>) -> Option<Status> {
        let program_title = title
            .map(|title| program_text(title, PROGRAM_TITLE_LENGTH))
            .filter(|title| !title.is_empty());
        (program_title != self.program_title).then(|| Status {
            program_title,
            ..self.clone()
        })
    }

    /// Takes the name of the command in the foreground, or `None` when the shell is idle.
    /// Returns the new status, or `None` when the command stayed the same. A new command
    /// returns `Some` even when the title and the mark stay the same, as behind a rename while
    /// one command follows another.
    #[must_use]
    pub(crate) fn update(&self, command: Option<&str>) -> Option<Status> {
        if self.command.as_deref() == command {
            return None;
        }
        let ended = if self.minimized && command.is_none() {
            &self.command
        } else {
            &self.ended
        };
        Some(Status {
            command: command.map(str::to_string),
            ended: ended.clone(),
            ..self.clone()
        })
    }

    /// The status of the terminal once it is minimized.
    #[must_use]
    pub(crate) fn minimize(&self) -> Status {
        Status {
            minimized: true,
            ..self.clone()
        }
    }

    /// Minimizes the terminal with `command` in the foreground, which a command typed just
    /// before minimizing makes newer than the last poll.
    #[must_use]
    pub(crate) fn minimize_with(&self, command: Option<&str>) -> Status {
        self.update(command)
            .unwrap_or_else(|| self.clone())
            .minimize()
    }

    /// Removes the ended mark.
    #[must_use]
    pub(crate) fn restore(&self) -> Status {
        Status {
            minimized: false,
            ended: None,
            ..self.clone()
        }
    }

    /// Gives the terminal a title of its own. An empty one returns to the automatic title.
    #[must_use]
    pub(crate) fn rename(&self, name: &str) -> Status {
        let name = name.trim();
        Status {
            name: (!name.is_empty()).then(|| name.to_string()),
            ..self.clone()
        }
    }

    /// Takes a bell from the program of a terminal at `place`. Returns `None` when the
    /// terminal is the focused terminal of the active window or has the mark already, so a
    /// terminal posts one notification per mark.
    #[must_use]
    pub(crate) fn ring(&self, place: Place) -> Option<Bell> {
        let notifies = match place {
            Place::Focused => return None,
            Place::InActiveWindow => false,
            Place::InInactiveWindow => true,
        };
        (!self.attention).then(|| Bell {
            status: Status {
                attention: true,
                ..self.clone()
            },
            notifies,
        })
    }

    /// The status once the terminal is the focused terminal of the active window. Returns
    /// `None` when it had no attention mark to clear.
    #[must_use]
    pub(crate) fn see(&self) -> Option<Status> {
        self.attention.then(|| Status {
            attention: false,
            ..self.clone()
        })
    }

    /// Whether the terminal has the attention mark, even while the ended mark hides it.
    pub(crate) fn has_attention(&self) -> bool {
        self.attention
    }

    /// The title given by a rename, if any.
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The rename, else the title the program set, else the command in the foreground, else
    /// the command that ended while minimized, else the shell's name.
    pub(crate) fn title(&self) -> &str {
        self.name
            .as_deref()
            .or(self.program_title.as_deref())
            .or(self.command.as_deref())
            .or(self.ended.as_deref())
            .unwrap_or(&self.shell)
    }

    /// The mark: the first of ended, attention, running and idle that applies. Attention
    /// outranks running because a program that waits for the user keeps running, and ended
    /// outranks attention because the command that rang is gone.
    pub(crate) fn mark(&self) -> Mark {
        if self.ended.is_some() {
            Mark::Ended
        } else if self.attention {
            Mark::Attention
        } else if self.command.is_some() {
            Mark::Running
        } else {
            Mark::Idle
        }
    }
}

#[cfg(test)]
mod tests;
