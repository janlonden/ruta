//! The steps of an edit in the scope Settings: what a key, a click on a row and the keyboard
//! leaving a row's field ask of the scope, and in which order, from `docs/design.md`, section
//! "Settings". This module is in the pure core.

use super::{
    Commit, Defaults, Editing, Part, Row, Setting, SettingsScope, Step, Stepped, Written, act_on,
    commit, enter, is_steppable, value,
};
use crate::config::Config;
use crate::list::{Key, List, Reply};

/// What the user does to the scope.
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
    /// A click on a part of a row's control: a segment, or the stepper's minus or plus.
    Part(Setting, Part),
    /// The second or a later press of a double or triple click on a part of a row's control.
    /// As `ClickAgain`, it acts only on the selected row.
    PartAgain(Setting, Part),
    /// The keyboard left the open field, as for a click on the query.
    Blur,
}

/// What the scope's view carries out after an input, `field` before `step`.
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

impl SettingsScope {
    /// The scope after `input`, and what its view carries out. `typed` is the text of the open
    /// field, which lives in the view, and the scope reads it only while a field is open.
    #[must_use]
    pub(crate) fn answer(
        self,
        input: Input,
        typed: &str,
        config: &Config,
        defaults: &Defaults,
    ) -> (SettingsScope, Answer) {
        let edited = self.editing.as_ref().map(|editing| editing.setting);
        if edited.is_some() && input == Input::Key(Key::Dismiss) {
            let scope = SettingsScope {
                editing: None,
                ..self
            };
            return (scope, Answer::of(Step::Redraw));
        }
        if let Input::ClickAgain(row) = input
            && (row != self.selected() || matches!(enter(row, config), Step::Edit(_)))
        {
            return (self, Answer::of(Step::Redraw));
        }
        if let Input::PartAgain(setting, _) = input
            && Row::Setting(setting) != self.selected()
        {
            return (self, Answer::of(Step::Redraw));
        }
        // Every other input closes the open field with a write, before it does what it does
        // without a field.
        let (scope, field) = self.closed(typed);
        let (scope, step) = match input {
            Input::Key(Key::Confirm) if edited.is_some() => (scope, Step::Redraw),
            Input::Click(Row::Setting(setting)) if edited == Some(setting) => (scope, Step::Redraw),
            Input::Blur => (scope, Step::Redraw),
            Input::Key(key) => scope.keyed(key, config, defaults),
            Input::Click(row) | Input::ClickAgain(row) => {
                let (scope, step) = scope.select(row).entered(row, config, defaults);
                (scope.with_field_of_click(true), step)
            }
            Input::Part(setting, part) | Input::PartAgain(setting, part) => {
                let pending = scope
                    .stepped
                    .clone()
                    .filter(|stepped| stepped.setting == setting);
                let from = pending.as_ref().and_then(Stepped::last);
                let step = act_on(setting, part, config, from);
                let number = match &step {
                    Step::Write(_, Written::Integer(number)) => Some(*number as f64),
                    Step::Write(_, Written::Float(number)) => Some(*number),
                    Step::Write(..)
                    | Step::Redraw
                    | Step::Edit(_)
                    | Step::ChooseTheme(_)
                    | Step::OpenConfig
                    | Step::Dismiss => None,
                };
                let stepped = match (number, pending) {
                    (Some(number), Some(pending)) => Some(Stepped {
                        written: [pending.written, vec![number]].concat(),
                        ..pending
                    }),
                    (Some(number), None) => Some(Stepped {
                        setting,
                        written: vec![number],
                    }),
                    (None, _) => None,
                };
                let scope = scope.select(Row::Setting(setting));
                let scope = SettingsScope {
                    stepped: stepped.or(scope.stepped),
                    ..scope
                };
                (scope, step)
            }
        };
        (scope, Answer { field, step })
    }

    /// The scope after a press of the left button inside the open field, and whether the field
    /// takes the press. `again` says that it is the second or a later press of a double or triple
    /// click. The field leaves such a press out when the first press opened the field, so its
    /// whole value stays selected.
    #[must_use]
    pub(crate) fn press_in_field(self, again: bool) -> (SettingsScope, bool) {
        let of_click = self.editing.as_ref().is_some_and(|field| field.of_click);
        let left_out = again && of_click;
        (self.with_field_of_click(left_out), !left_out)
    }

    /// The scope with `of_click` set on its open field, if it has one.
    fn with_field_of_click(self, of_click: bool) -> SettingsScope {
        SettingsScope {
            editing: self.editing.map(|editing| Editing {
                of_click,
                ..editing
            }),
            ..self
        }
    }

    /// The scope with its field closed, and the value that the field writes. A text that the
    /// scope refuses becomes the problem of its row, and any other text ends that problem.
    fn closed(self, typed: &str) -> (SettingsScope, Option<(Setting, Written)>) {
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
        // The next step starts from the field's number, also before the reload of the file
        // shows it, when the stepper could step from it. Another setting's steps stay on their
        // way, and so do the steps written before the number, so a reload of one of them keeps
        // the number.
        let number = match &written {
            Some((_, Written::Integer(number))) => Some(*number as f64),
            Some((_, Written::Float(number))) => Some(*number),
            Some((_, Written::Text(_) | Written::Bool(_) | Written::Words(_))) | None => None,
        }
        .filter(|&number| is_steppable(setting, number));
        let stepped = match (self.stepped, number) {
            (Some(other), _) if other.setting != setting => Some(other),
            (pending, Some(number)) => Some(Stepped {
                setting,
                written: [
                    pending.map_or_default(|pending| pending.written),
                    vec![number],
                ]
                .concat(),
            }),
            (pending, None) => pending.filter(|_| written.is_none()),
        };
        let scope = SettingsScope {
            editing: None,
            refused,
            stepped,
            ..self
        };
        (scope, written)
    }

    /// The scope after `key` while no field is open, as every list answers a key.
    fn keyed(self, key: Key, config: &Config, defaults: &Defaults) -> (SettingsScope, Step) {
        let (scope, reply) = self.take(key);
        match reply {
            Reply::Ignored | Reply::Changed => (scope, Step::Redraw),
            Reply::Chosen(row) => scope.entered(row, config, defaults),
            Reply::Dismissed => (scope, Step::Dismiss),
        }
    }

    /// The scope after Enter on `row`, and what Enter asks. A text row opens its field with the
    /// value it shows.
    fn entered(self, row: Row, config: &Config, defaults: &Defaults) -> (SettingsScope, Step) {
        let step = enter(row, config);
        let scope = match &step {
            Step::Edit(setting) => SettingsScope {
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
        (scope, step)
    }
}
