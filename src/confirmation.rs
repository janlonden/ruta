//! The answers of a confirmation, and the keys that pick one. This module is in the pure core.
//! Enter picks the selected answer, Escape picks Cancel, and the arrow keys and Tab move the
//! selection.

use crate::list::{self, Key, List};

/// The answers of a confirmation and which one is selected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answers {
    count: usize,
    /// The answer named Cancel, when there is one.
    cancel: Option<usize>,
    selected: usize,
}

impl Answers {
    /// `count` answers with the first one selected.
    pub(crate) fn new(count: usize, cancel: Option<usize>) -> Answers {
        Answers {
            count,
            cancel,
            selected: 0,
        }
    }

    /// The index of the selected answer.
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }

    /// The answer that Escape picks. Without a Cancel answer it is the last one, which is the
    /// safe one in Ruta's confirmations.
    pub(crate) fn cancel(&self) -> usize {
        self.cancel.unwrap_or(self.count.saturating_sub(1))
    }

    /// The list key that the key named `name` stands for, or `None` for any other key and in
    /// a confirmation without answers.
    pub(crate) fn key(&self, name: &str) -> Option<Key> {
        if self.count == 0 {
            return None;
        }
        match name {
            "enter" => Some(Key::Confirm),
            "escape" => Some(Key::Dismiss),
            "left" | "up" => Some(Key::Previous),
            "right" | "down" | "tab" => Some(Key::Next),
            _ => None,
        }
    }
}

impl List for Answers {
    type Choice = usize;

    fn select_next(self) -> Answers {
        let selected = list::next(self.selected, self.count);
        Answers { selected, ..self }
    }

    fn select_previous(self) -> Answers {
        let selected = list::previous(self.selected, self.count);
        Answers { selected, ..self }
    }

    fn chosen(&self) -> Option<usize> {
        (self.selected < self.count).then_some(self.selected)
    }
}

#[cfg(test)]
mod tests;
