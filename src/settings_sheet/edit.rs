//! The steps of an edit in the settings sheet: what a key, a click on a row and the keyboard
//! leaving a row's field ask of the sheet, and in which order, from `docs/design.md`, section
//! "Settings sheet". This module is in the pure core.

use super::{Commit, Defaults, Editing, Row, Setting, Sheet, Step, Written, commit, enter, value};
use crate::config::Config;
use crate::list::{Key, List, Reply};

/// What the user does to the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Key(Key),
    /// A click on a row.
    Click(Row),
    /// The keyboard left the open field, as for a click on the query.
    Blur,
}

/// What the sheet's view carries out after an input, `field` before `step`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    /// The value that the open field writes as it closes.
    pub(crate) field: Option<(Setting, Written)>,
    pub(crate) step: Step,
}

impl Answer {
    /// An answer without a write of a field.
    pub(crate) fn of(step: Step) -> Answer {
        Answer { field: None, step }
    }
}

impl Sheet {
    /// The sheet after `input`, and what its view carries out. `typed` is the text of the open
    /// field, which lives in the view, and the sheet reads it only while a field is open.
    #[must_use]
    pub(crate) fn answer(
        self,
        input: Input,
        typed: &str,
        config: &Config,
        defaults: &Defaults,
    ) -> (Sheet, Answer) {
        let editing = self.editing.is_some();
        if editing && input == Input::Key(Key::Dismiss) {
            let sheet = Sheet {
                editing: None,
                ..self
            };
            return (sheet, Answer::of(Step::Redraw));
        }
        // Every input but Esc closes the open field with a write, before it does what it does
        // without a field.
        let (sheet, field) = self.closed(typed);
        let (sheet, step) = match input {
            Input::Key(Key::Confirm) if editing => (sheet, Step::Redraw),
            Input::Blur => (sheet, Step::Redraw),
            Input::Key(key) => sheet.keyed(key, config, defaults),
            Input::Click(row) => sheet.select(row).entered(row, config, defaults),
        };
        (sheet, Answer { field, step })
    }

    /// The sheet with its field closed, and the value that the field writes. A text that the
    /// sheet refuses becomes the problem of its row, and a write ends the last refusal.
    fn closed(self, typed: &str) -> (Sheet, Option<(Setting, Written)>) {
        let Some(editing) = &self.editing else {
            return (self, None);
        };
        let setting = editing.setting;
        let commit = commit(setting, typed, &editing.shown);
        let sheet = Sheet {
            editing: None,
            ..self
        };
        match commit {
            Commit::Unchanged => (sheet, None),
            Commit::Write(written) => {
                let sheet = Sheet {
                    refused: None,
                    ..sheet
                };
                (sheet, Some((setting, written)))
            }
            Commit::Refused(problem) => {
                let sheet = Sheet {
                    refused: Some((setting, problem.into())),
                    ..sheet
                };
                (sheet, None)
            }
        }
    }

    /// The sheet after `key` while no field is open, as every list answers a key.
    fn keyed(self, key: Key, config: &Config, defaults: &Defaults) -> (Sheet, Step) {
        let (sheet, reply) = self.take(key);
        match reply {
            Reply::Ignored | Reply::Changed => (sheet, Step::Redraw),
            Reply::Chosen(row) => sheet.entered(row, config, defaults),
            Reply::Dismissed => (sheet, Step::Dismiss),
        }
    }

    /// The sheet after Enter on `row`, and what Enter asks. A text row opens its field with the
    /// value it shows, and a write ends the last refusal.
    fn entered(self, row: Row, config: &Config, defaults: &Defaults) -> (Sheet, Step) {
        let step = enter(row, config);
        let sheet = match &step {
            Step::Write(..) => Sheet {
                refused: None,
                ..self
            },
            Step::Edit(setting) => Sheet {
                editing: Some(Editing {
                    setting: *setting,
                    shown: value(*setting, config, defaults).as_text().to_string(),
                }),
                ..self
            },
            Step::Redraw | Step::ChooseTheme(_) | Step::OpenConfig | Step::Dismiss => self,
        };
        (sheet, step)
    }
}
