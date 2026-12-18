//! What Ruta decides about its offer to turn on Claude Code's notifications in Ruta: the
//! question and its answers, which command is Claude Code, and when the palette and the toolbar
//! make the offer (`docs/design.md`, Claude Code's notifications). This module is in the pure
//! core.

use std::path::Path;

use crate::claude_settings::Reading;

/// The name of the palette's command and the label of the Notifications button.
pub(crate) const LABEL: &str = "Turn on Claude Code's notifications in Ruta";

/// The question that the command and the Notifications button ask before Ruta writes the file.
pub(crate) const QUESTION: &str =
    "Claude Code doesn't tell Ruta when it waits for you. Add a hook to its settings so it does?";

/// The detail under `QUESTION`.
pub(crate) const DETAIL: &str = "The hook does nothing outside Ruta.";

/// An answer to `QUESTION`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Writes the file.
    TurnOn,
    /// Writes nothing and hides the Notifications button for good.
    NotNow,
}

impl Answer {
    /// The answers in the order the dialog shows them. The first one is the dialog's default,
    /// which Return picks.
    pub(crate) const ALL: [Answer; 2] = [Answer::TurnOn, Answer::NotNow];

    /// The answer's text in the dialog.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Answer::TurnOn => "Turn on",
            Answer::NotNow => "Not now",
        }
    }

    /// Whether Esc picks the answer, as it picks "Cancel" in Ruta's other questions
    /// (`docs/design.md`, Mouse).
    pub(crate) const fn is_cancel(self) -> bool {
        matches!(self, Answer::NotNow)
    }

    /// The answer that the dialog gives as the position `index` in `ALL`.
    pub(crate) fn at(index: usize) -> Option<Answer> {
        Answer::ALL.get(index).copied()
    }
}

/// The heading in the problems box when Ruta can't add its hook to the file at `path`.
pub(crate) fn problem_heading(path: &Path) -> String {
    format!(
        "Ruta didn't turn on Claude Code's notifications in {}:",
        path.display()
    )
}

/// Whether a terminal's command in the foreground, with the name `command` and the program
/// file `program`, is Claude Code. Its installer links `claude` to a file named after the
/// version in `claude/versions`, and macOS names the process after that file
/// (`docs/facts.md`, Claude Code in Ruta and in tests).
pub(crate) fn is_claude_code(command: &str, program: Option<&Path>) -> bool {
    command == "claude"
        || program
            .and_then(Path::parent)
            .is_some_and(|folder| folder.ends_with("claude/versions"))
}

/// What Ruta knows about the offer: what the settings file said, why the hook wasn't added,
/// and whether the Notifications button may show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Offer {
    /// `None` until the first read ends.
    reading: Option<Reading>,
    /// The line that the problems box shows under `problem_heading`.
    problem: Option<String>,
    /// Whether a terminal has run Claude Code since the launch, which brings the notifications
    /// button.
    claude_code_seen: bool,
    /// Whether the user answered "Not now", which hides the Notifications button for good.
    declined: bool,
}

impl Offer {
    /// The offer after a read of the settings file that found `reading`, or after a read that
    /// failed with the message in `Err`. Without the file's text Ruta can't tell whether to
    /// offer the hook, so a failed read keeps what Ruta knew and shows its message in the
    /// problems box. So does a file that isn't a JSON object, also at launch, before any
    /// "Turn on". A file that offers the hook, holds it or holds a choice takes the problem
    /// away.
    #[must_use]
    pub(crate) fn read(self, reading: Result<Reading, String>) -> Offer {
        let reading = match reading {
            Ok(reading) => reading,
            Err(message) => {
                return Offer {
                    problem: Some(message),
                    ..self
                };
            }
        };
        let problem = match &reading {
            Reading::Offer | Reading::Chosen | Reading::Hooked => None,
            Reading::Problem(problem) => Some(problem.line()),
        };
        Offer {
            reading: Some(reading),
            problem,
            ..self
        }
    }

    /// The offer after "Turn on" wrote the file, which said `written` before, or failed with
    /// the message in `Err`. After a problem the command stays, so the user can run it again
    /// once the file is fixed.
    #[must_use]
    pub(crate) fn written(self, written: Result<Reading, String>) -> Offer {
        let after = match written {
            // The file offered the hook, so it now holds it.
            Ok(Reading::Offer) => Reading::Hooked,
            Ok(Reading::Problem(problem)) => {
                return Offer {
                    problem: Some(problem.line()),
                    ..self
                };
            }
            // Another change came first, and Ruta wrote nothing.
            Ok(before @ (Reading::Chosen | Reading::Hooked)) => before,
            Err(message) => {
                return Offer {
                    problem: Some(message),
                    ..self
                };
            }
        };
        Offer {
            reading: Some(after),
            problem: None,
            ..self
        }
    }

    /// The offer once a terminal has run Claude Code.
    #[must_use]
    pub(crate) fn claude_code_started(self) -> Offer {
        Offer {
            claude_code_seen: true,
            ..self
        }
    }

    /// The offer with the answer "Not now" when `declined`, as the state file keeps it.
    #[must_use]
    pub(crate) fn declined(self, declined: bool) -> Offer {
        Offer { declined, ..self }
    }

    /// Whether the user answered "Not now".
    pub(crate) fn is_declined(&self) -> bool {
        self.declined
    }

    /// Whether the palette offers to turn on Claude Code's notifications.
    pub(crate) fn is_offered(&self) -> bool {
        self.reading == Some(Reading::Offer)
    }

    /// Whether the toolbar shows the Notifications button.
    pub(crate) fn shows_button(&self) -> bool {
        self.claude_code_seen && !self.declined && self.is_offered()
    }

    /// The line that the problems box shows, or `None` when nothing went wrong.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}

#[cfg(test)]
mod tests;
