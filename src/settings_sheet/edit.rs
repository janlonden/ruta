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
    /// The second or a later press of a double or triple click, on a row. It acts only on the
    /// row of the first press, which is the selected one, because the first press can move the
    /// rows under the pointer. On a text row it does nothing, because the first press opened the
    /// field or closed it.
    ClickAgain(Row),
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
        let edited = self.editing.as_ref().map(|editing| editing.setting);
        if edited.is_some() && input == Input::Key(Key::Dismiss) {
            let sheet = Sheet {
                editing: None,
                ..self
            };
            return (sheet, Answer::of(Step::Redraw));
        }
        if let Input::ClickAgain(row) = input
            && (row != self.selected() || matches!(enter(row, config), Step::Edit(_)))
        {
            return (self, Answer::of(Step::Redraw));
        }
        // Every other input closes the open field with a write, before it does what it does
        // without a field.
        let (sheet, field) = self.closed(typed);
        let (sheet, step) = match input {
            Input::Key(Key::Confirm) if edited.is_some() => (sheet, Step::Redraw),
            Input::Click(Row::Setting(setting)) if edited == Some(setting) => (sheet, Step::Redraw),
            Input::Blur => (sheet, Step::Redraw),
            Input::Key(key) => sheet.keyed(key, config, defaults),
            Input::Click(row) | Input::ClickAgain(row) => {
                let (sheet, step) = sheet.select(row).entered(row, config, defaults);
                (sheet.with_field_of_click(true), step)
            }
        };
        (sheet, Answer { field, step })
    }

    /// The sheet after a press of the left button inside the open field, and whether the field
    /// takes the press. `again` says that it is the second or a later press of a double or triple
    /// click. The field leaves such a press out when the first press opened the field, so its
    /// whole value stays selected.
    #[must_use]
    pub(crate) fn press_in_field(self, again: bool) -> (Sheet, bool) {
        let of_click = self.editing.as_ref().is_some_and(|field| field.of_click);
        let left_out = again && of_click;
        (self.with_field_of_click(left_out), !left_out)
    }

    /// The sheet with `of_click` set on its open field, if it has one.
    fn with_field_of_click(self, of_click: bool) -> Sheet {
        Sheet {
            editing: self.editing.map(|editing| Editing {
                of_click,
                ..editing
            }),
            ..self
        }
    }

    /// The sheet with its field closed, and the value that the field writes. A text that the
    /// sheet refuses becomes the problem of its row, and any other text ends that problem.
    fn closed(self, typed: &str) -> (Sheet, Option<(Setting, Written)>) {
        let Some(editing) = &self.editing else {
            return (self, None);
        };
        let setting = editing.setting;
        let commit = commit(setting, typed, &editing.shown);
        let (written, problem) = match commit {
            Commit::Unchanged => (None, None),
            Commit::Write(written) => (Some((setting, written)), None),
            Commit::Refused(problem) => (None, Some((setting, problem.into()))),
        };
        let refused = self
            .refused
            .into_iter()
            .filter(|(refused, _)| *refused != setting)
            .chain(problem)
            .collect();
        let sheet = Sheet {
            editing: None,
            refused,
            ..self
        };
        (sheet, written)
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
    /// value it shows.
    fn entered(self, row: Row, config: &Config, defaults: &Defaults) -> (Sheet, Step) {
        let step = enter(row, config);
        let sheet = match &step {
            Step::Edit(setting) => Sheet {
                editing: Some(Editing {
                    setting: *setting,
                    shown: value(*setting, config, defaults).as_text().to_string(),
                    of_click: false,
                }),
                ..self
            },
            Step::Redraw
            | Step::Write(..)
            | Step::ChooseTheme(_)
            | Step::OpenConfig
            | Step::Dismiss => self,
        };
        (sheet, step)
    }
}
