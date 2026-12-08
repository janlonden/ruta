//! What Ruta decides about its offer to turn on Claude Code's bell: the question and its
//! answers, which command is Claude Code, and when the palette and the toolbar offer the bell
//! (`docs/design.md`, Claude Code's bell). This module is in the pure core.

use std::path::Path;

use crate::claude_settings::Reading;

/// The name of the palette's command and the label of the bell pill.
pub(crate) const LABEL: &str = "Turn on Claude Code's bell";

/// The question that the command and the bell pill ask before Ruta writes the file.
pub(crate) const QUESTION: &str =
    "Claude Code doesn't tell Ruta when it waits for you. Turn on its terminal bell?";

/// The detail under `QUESTION`.
pub(crate) const DETAIL: &str =
    "Claude Code then rings the bell in every terminal, not only in Ruta.";

/// An answer to `QUESTION`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Writes the file.
    TurnOn,
    /// Writes nothing and hides the bell pill for good.
    NotNow,
}

impl Answer {
    /// The answers in the order the dialog shows them.
    const ALL: [Answer; 2] = [Answer::TurnOn, Answer::NotNow];

    /// The answer's text in the dialog.
    const fn label(self) -> &'static str {
        match self {
            Answer::TurnOn => "Turn on",
            Answer::NotNow => "Not now",
        }
    }

    /// The answer that the dialog gives as the position `index` in `ANSWERS`.
    pub(crate) fn at(index: usize) -> Option<Answer> {
        Answer::ALL.get(index).copied()
    }
}

/// The texts of the answers, as the dialog takes them.
pub(crate) const ANSWERS: [&str; 2] = [Answer::ALL[0].label(), Answer::ALL[1].label()];

/// The heading in the problems box when Ruta can't turn the bell on in the file at `path`.
pub(crate) fn problem_heading(path: &Path) -> String {
    format!(
        "Ruta didn't turn on Claude Code's bell in {}:",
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

/// What Ruta knows about the offer: what the settings file said, why the bell didn't turn on,
/// and whether the bell pill may show.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Offer {
    /// `None` until the first read ends.
    reading: Option<Reading>,
    /// The line that the problems box shows under `problem_heading`.
    problem: Option<String>,
    /// Whether a terminal has run Claude Code since the launch, which brings the bell pill.
    claude_code_seen: bool,
    /// Whether the user answered "Not now", which hides the bell pill for good.
    declined: bool,
}

impl Offer {
    /// The offer after a read of the settings file that found `reading`, or after a read that
    /// failed when `reading` is `None`. Without the file's text Ruta can't tell whether to
    /// offer the bell, so a failed read keeps what Ruta knew. A file that isn't a JSON object
    /// shows in the problems box, also at launch, before any "Turn on". A file that offers the
    /// bell or holds a choice takes the problem away.
    #[must_use]
    pub(crate) fn read(self, reading: Option<Reading>) -> Offer {
        let Some(reading) = reading else {
            return self;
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
        let problem = match written {
            // The file now says `terminal_bell`, or a value that the user chose.
            Ok(Reading::Offer | Reading::Chosen | Reading::Hooked) => {
                return Offer {
                    reading: Some(Reading::Chosen),
                    problem: None,
                    ..self
                };
            }
            Ok(Reading::Problem(problem)) => problem.line(),
            Err(message) => message,
        };
        Offer {
            problem: Some(problem),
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

    /// Whether the palette offers to turn on the bell.
    pub(crate) fn is_offered(&self) -> bool {
        self.reading == Some(Reading::Offer)
    }

    /// Whether the toolbar shows the bell pill.
    pub(crate) fn shows_pill(&self) -> bool {
        self.claude_code_seen && !self.declined && self.is_offered()
    }

    /// The line that the problems box shows, or `None` when nothing went wrong.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}

#[cfg(test)]
mod tests;
