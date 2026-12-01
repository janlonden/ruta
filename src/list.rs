//! The lists that take the keys of the palette: the command palette, the file search, the
//! context menu and a confirmation's answers. This module is in the pure core. Moving the
//! selection wraps around at both ends, and every list answers a key the same way.

/// A key that a list takes. The arrow keys, Enter and Esc are commands, so the config file
/// may change them. The text field of the palette and the file search takes the other keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Next,
    Previous,
    Confirm,
    Dismiss,
}

/// What a key asks of the view that shows a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reply<C> {
    /// The list doesn't take the key, so it goes on to the views around the list.
    Ignored,
    /// The list changed and is drawn again.
    Changed,
    /// Enter chose this entry.
    Chosen(C),
    /// Esc closes the list.
    Dismissed,
}

/// A list that takes the keys of the palette.
pub(crate) trait List: Sized {
    /// What an entry of the list does when it is chosen.
    type Choice;

    #[must_use]
    fn select_next(self) -> Self;

    #[must_use]
    fn select_previous(self) -> Self;

    /// The selected entry's choice, or `None` when nothing is selected.
    fn chosen(&self) -> Option<Self::Choice>;

    /// The list after `key`, and what the key asks of the view.
    #[must_use]
    fn take(self, key: Key) -> (Self, Reply<Self::Choice>) {
        match key {
            Key::Next => (self.select_next(), Reply::Changed),
            Key::Previous => (self.select_previous(), Reply::Changed),
            Key::Confirm => {
                let reply = self.chosen().map_or(Reply::Ignored, Reply::Chosen);
                (self, reply)
            }
            Key::Dismiss => (self, Reply::Dismissed),
        }
    }
}

/// A list that a typed query filters: the command palette and the file search.
pub(crate) trait Query {
    /// The list for `query`, with the best match selected. The field holds the query, and each
    /// change to it hands the list the whole text.
    #[must_use]
    fn with_query(self, query: &str) -> Self;
}

/// The index after `index` in a list of `count` items, which is the first after the last.
/// An empty list keeps `index`.
#[must_use]
pub(crate) fn next(index: usize, count: usize) -> usize {
    if count == 0 {
        return index;
    }
    (index + 1) % count
}

/// The index before `index` in a list of `count` items, which is the last before the first.
/// An empty list keeps `index`.
#[must_use]
pub(crate) fn previous(index: usize, count: usize) -> usize {
    if count == 0 {
        return index;
    }
    (index + count - 1) % count
}

/// The index of the first of `visible` rows to show from a list of `count` rows, so the
/// selected row is among them.
#[must_use]
pub(crate) fn first_visible(selected: usize, count: usize, visible: usize) -> usize {
    selected
        .saturating_sub(visible.saturating_sub(1))
        .min(count.saturating_sub(visible))
}

#[cfg(test)]
mod tests;
