//! The lists that take the keys of the palette: the command palette, the file search, the search in
//! files, the context menu and a confirmation's answers. This module is in the pure core. Moving
//! the selection wraps around at both ends, and every list answers a key the same way. The wheel
//! scrolls the palette, the file search and the search in files and stops at both ends.

use std::ops::Range;

/// The most rows the palette, the file search and the search in files show at once, where the box
/// has room for them. The arrow keys and the wheel scroll through the rest.
pub(crate) const VISIBLE_ROWS: usize = 12;

/// A key that a list takes. The arrow keys, Enter and Esc are commands, so the config file may
/// change them. The text field of the palette, the file search and the search in files takes the
/// other keys.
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

/// A list that shows at most `VISIBLE_ROWS` rows at once, which the wheel scrolls: the command
/// palette, the file search and the search in files.
pub(crate) trait Scroll {
    /// The rows that show.
    fn shown(&self) -> Range<usize>;

    /// The list after the wheel turned `rows` rows, down for a positive number. The selection
    /// stays where it is.
    #[must_use]
    fn scrolled(self, rows: f32) -> Self;
}

/// A list whose box shows only the rows that fit in it: the command palette and Themes. The
/// window's height and the font size change the room, so the view fits the list on each frame.
pub(crate) trait Fit: Sized {
    /// The most rows that show in the box.
    fn room(&self) -> usize;

    /// The list in a box with room for `rows` rows. A selected row that showed stays in view.
    /// With room for no row, the selected row shows alone, without its heading.
    #[must_use]
    fn fitting(self, rows: usize) -> Self;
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

/// The selected row of the palette, the file search or the search in files, the first of the rows
/// that show, the part of a row that the wheel turned, and how many rows the box has room for.
/// The wheel moves the rows and leaves the selection, so the first row that shows is state of
/// its own (`docs/design.md`, "Command palette").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Selection {
    index: usize,
    first: usize,
    /// The part of a row that the wheel turned and that no scroll has used yet, so the small
    /// steps of a trackpad add up.
    remainder: f32,
    /// The most rows that show, from 0 to `VISIBLE_ROWS`: fewer where a short window or a large
    /// font size leaves the box no room for `VISIBLE_ROWS`. With room for no row, one row shows
    /// alone.
    room: usize,
    /// The least rows that show whatever the room: 1, or 2 in a list whose entries lie under
    /// headings, so the selected entry shows with its heading.
    least: usize,
}

impl Default for Selection {
    /// The first row selected and shown at the top, with room for `VISIBLE_ROWS`.
    fn default() -> Selection {
        Selection {
            index: 0,
            first: 0,
            remainder: 0.,
            room: VISIBLE_ROWS,
            least: 1,
        }
    }
}

impl Selection {
    /// The position of the selected row in the list.
    pub(crate) fn index(self) -> usize {
        self.index
    }

    /// The most rows that the box has room for.
    pub(crate) fn room(self) -> usize {
        self.room
    }

    /// The selection of a list whose entries lie under headings when `headings` holds. Such a
    /// list shows at least a heading and one entry, also in a box with room for one row, and
    /// the entry alone in a box with room for no row.
    #[must_use]
    pub(crate) fn with_headings(self, headings: bool) -> Selection {
        Selection {
            least: 1 + usize::from(headings),
            ..self
        }
    }

    /// The most rows that show: the room, and at least the heading and one entry of a list
    /// with headings, or one row in a box with room for none.
    pub(crate) fn rows(self) -> usize {
        if self.room == 0 {
            1
        } else {
            self.room.max(self.least)
        }
    }

    /// The rows that show from a list of `count` rows.
    pub(crate) fn shown(self, count: usize) -> Range<usize> {
        let first = self.first.min(self.first_shown_at_end(count));
        first..(first + self.rows()).min(count)
    }

    /// The selection in a box with room for `rows` rows of a list of `count`, at most
    /// `VISIBLE_ROWS`. A selected row that showed stays in view.
    #[must_use]
    pub(crate) fn fitting(self, rows: usize, count: usize) -> Selection {
        let room = rows.min(VISIBLE_ROWS);
        let showed = self.shown(count).contains(&self.index);
        let fitting = Selection { room, ..self };
        if showed {
            let first = fitting.shown(count).start;
            Selection {
                first: first.max((self.index + 1).saturating_sub(fitting.rows())),
                ..fitting
            }
        } else {
            fitting
        }
    }

    /// The most rows, from `most` down to one, for which `fits` holds of that count and of the
    /// rows of a list of `count` that show in a box with room for them, or one when it holds
    /// for none.
    pub(crate) fn most_rows_where(
        self,
        most: usize,
        count: usize,
        fits: impl Fn(usize, Range<usize>) -> bool,
    ) -> usize {
        (1..=most)
            .rev()
            .find(|&rows| fits(rows, self.fitting(rows, count).shown(count)))
            .unwrap_or(1)
    }

    /// The first row selected and shown at the top, in a box with the same room.
    #[must_use]
    pub(crate) fn cleared(self) -> Selection {
        Selection {
            room: self.room,
            least: self.least,
            ..Selection::default()
        }
    }

    /// The selection on the next row, which wraps from the last to the first and shows.
    #[must_use]
    pub(crate) fn next(self, count: usize) -> Selection {
        self.showing(next(self.index, count), count)
    }

    /// The selection on the previous row, which wraps from the first to the last and shows.
    #[must_use]
    pub(crate) fn previous(self, count: usize) -> Selection {
        self.showing(previous(self.index, count), count)
    }

    /// The selection after its row moved to `index` in a list that is now `count` rows long,
    /// as when the file search ranks new files above it. A selected row that showed stays in
    /// view, and one that the wheel scrolled away from leaves the rows where they are.
    #[must_use]
    pub(crate) fn relocated(self, index: usize, count: usize) -> Selection {
        if self.shown(count).contains(&self.index) {
            self.showing(index, count)
        } else {
            Selection { index, ..self }
        }
    }

    /// The selection on `index`, with the rows moved as little as it takes to show it. The part
    /// of a row that the wheel turned before is dropped, so the next turn starts from whole
    /// rows.
    fn showing(self, index: usize, count: usize) -> Selection {
        self.showing_below(index, count, 0)
    }

    /// `showing`, for a list whose first `covered` rows that show are covered, as the heading
    /// of the top file covers the first row of the search in files. The selected row then shows
    /// below them.
    #[must_use]
    pub(crate) fn showing_below(self, index: usize, count: usize, covered: usize) -> Selection {
        let first = if index < self.first + covered {
            index.saturating_sub(covered)
        } else {
            self.first.max((index + 1).saturating_sub(self.rows()))
        };
        Selection {
            index,
            first: first.min(self.first_shown_at_end(count)),
            remainder: 0.,
            ..self
        }
    }

    /// The selection after the wheel turned `rows` rows in a list of `count`, down for a
    /// positive number. The rows stop at the first and the last row, and the part of a row
    /// that turned past them is dropped.
    #[must_use]
    pub(crate) fn scrolled(self, rows: f32, count: usize) -> Selection {
        let turned = self.remainder + rows;
        let whole = turned.trunc();
        let last = self.first_shown_at_end(count);
        let first = (self.first.min(last) as f32 + whole).clamp(0., last as f32) as usize;
        let remainder = turned - whole;
        // A part of a row past the end where the rows stopped would delay the next turn
        // back by that part.
        let past_an_end = (first == 0 && remainder < 0.) || (first == last && remainder > 0.);
        Selection {
            first,
            remainder: if past_an_end { 0. } else { remainder },
            ..self
        }
    }

    /// The first row that shows when a list of `count` rows is scrolled to its end.
    fn first_shown_at_end(self, count: usize) -> usize {
        count.saturating_sub(self.rows())
    }

    /// The selection with its rows moved when the first `covered` rows, which a heading
    /// covers, hide the selected row after a turn of the wheel. After a turn `down` the rows
    /// step past the selected row, so the next row comes into view. After a turn up, and at the
    /// end of the list, they move back so the selected row shows under the heading.
    #[must_use]
    pub(crate) fn uncovered(self, down: bool, count: usize, covered: usize) -> Selection {
        let first = self.shown(count).start;
        if !(first..first + covered).contains(&self.index) {
            return self;
        }
        let past = self.index + 1;
        let first = if down && past <= self.first_shown_at_end(count) {
            past
        } else {
            self.index.saturating_sub(covered)
        };
        Selection {
            first,
            remainder: 0.,
            ..self
        }
    }
}

/// The items of a list that show in the rows `shown`, each with its position in the list.
pub(crate) fn shown_rows<T>(
    items: impl IntoIterator<Item = T>,
    shown: Range<usize>,
) -> impl Iterator<Item = (usize, T)> {
    items
        .into_iter()
        .enumerate()
        .skip(shown.start)
        .take(shown.len())
}

#[cfg(test)]
mod tests;
