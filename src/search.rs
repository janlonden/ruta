//! Find in a terminal's scrollback, from `docs/design.md`, section "Find in the scrollback":
//! the matches of a plain-text query, their order, the case rule and which match Enter and
//! Shift+Enter go to. The Preview's Search row takes its case rule, its note and its stop at
//! the ends from here too. This module is in the pure core.

use alacritty_terminal::Term;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Direction, Point};
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};

/// What a Search row says when the query finds nothing.
const NO_MATCH: &str = "No match";

/// The matches of one query in a terminal's scrollback and screen, and the current match.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Search {
    query: String,
    /// Newest first: the match nearest the bottom comes first.
    matches: Vec<Match>,
    /// An index into `matches`.
    current: usize,
    /// How many lines the scrollback held when the search ran. Output that scrolls moves the
    /// text up by the lines the scrollback gains, and the matches move with it until the next
    /// search.
    history: usize,
}

impl Search {
    /// The matches of `query` in `term`, with the newest one current.
    pub(crate) fn find<T>(term: &Term<T>, query: &str) -> Search {
        Search {
            query: query.to_string(),
            matches: matches_in(term, query, Vec::new()),
            current: 0,
            history: term.history_size(),
        }
    }

    /// The search after new output in `term`: the query's matches found again, with the
    /// current match on the same text. New output moves text up, so the current match keeps
    /// its place counted from the oldest match. Before any match, the newest one is current.
    #[must_use]
    pub(crate) fn after_output<T>(self, term: &Term<T>) -> Search {
        let from_oldest = self.matches.len().checked_sub(self.current + 1);
        let matches = matches_in(term, &self.query, self.matches);
        let current = from_oldest.map_or(0, |from_oldest| {
            matches.len().saturating_sub(from_oldest + 1)
        });
        Search {
            query: self.query,
            matches,
            current,
            history: term.history_size(),
        }
    }

    /// The current match where its text is in `term` now, or `None` when nothing matches.
    pub(crate) fn current<T>(&self, term: &Term<T>) -> Option<Match> {
        let moved = self.moved(term);
        self.matches.get(self.current).map(|found| {
            let start = *found.start();
            let end = *found.end();
            Point::new(start.line - moved, start.column)..=Point::new(end.line - moved, end.column)
        })
    }

    /// How many lines the text has moved up in `term` since the search ran. Once the
    /// scrollback is full it gains no lines, and the matches stay where they were until the
    /// next search (`docs/design.md`, "Find in the scrollback").
    fn moved<T>(&self, term: &Term<T>) -> i32 {
        term.history_size() as i32 - self.history as i32
    }

    /// The search with the next older match current, the one above, which Enter goes to. At
    /// the oldest match it stays.
    #[must_use]
    pub(crate) fn older(self) -> Search {
        Search {
            current: (self.current + 1).min(self.matches.len().saturating_sub(1)),
            ..self
        }
    }

    /// The search with the next newer match current, the one below, which Shift+Enter goes
    /// to. At the newest match it stays.
    #[must_use]
    pub(crate) fn newer(self) -> Search {
        Search {
            current: self.current.saturating_sub(1),
            ..self
        }
    }

    /// What the search row says about the matches, with the current match's place counted
    /// from the newest.
    pub(crate) fn note(&self) -> Option<String> {
        note(&self.query, self.current, self.matches.len())
    }

    /// The walk over the matches in `term` that the paint takes with the character cells it
    /// draws, starting at `top`, the first character cell shown.
    pub(crate) fn marks<T>(&self, term: &Term<T>, top: Point) -> Marks<'_> {
        let moved = self.moved(term);
        let top = Point::new(top.line + moved, top.column);
        Marks {
            search: self,
            left: self.matches.partition_point(|found| *found.end() >= top),
            moved,
        }
    }

    /// How many matches there are.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.matches.len()
    }
}

/// Which match a character cell is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InMatch {
    /// The match that the search row went to.
    Current,
    /// Any other match.
    Other,
}

/// A walk over the matches in reading order, which tells for each character cell the paint
/// draws whether a match covers it. The paint runs for every character cell on every frame,
/// so the walk keeps one index into the matches and allocates nothing.
pub(crate) struct Marks<'a> {
    search: &'a Search,
    /// How many matches the walk has not passed. The matches are newest first, so the next one
    /// is at `left - 1`.
    left: usize,
    /// How many lines the text has moved up since the search ran.
    moved: i32,
}

impl Marks<'_> {
    /// Which match covers the character cell at `point`. Each call takes a point after the one
    /// before. The method takes `&mut self` on the paint's hot path, so the walk moves forward
    /// in place (`docs/rust-standards.md`, "Ownership and speed").
    pub(crate) fn at(&mut self, point: Point) -> Option<InMatch> {
        // The matches hold the places of the text when the search ran.
        let point = Point::new(point.line + self.moved, point.column);
        let matches = &self.search.matches;
        while self.left > 0 && *matches[self.left - 1].end() < point {
            self.left -= 1;
        }
        let index = self.left.checked_sub(1)?;
        if *matches[index].start() > point {
            return None;
        }
        Some(if index == self.search.current {
            InMatch::Current
        } else {
            InMatch::Other
        })
    }
}

/// The matches of `query` in `term`, newest first, in `buffer`, whose old matches go. A search
/// after output passes its old matches, so the search allocates nothing when the number of
/// matches doesn't grow.
fn matches_in<T>(term: &Term<T>, query: &str, buffer: Vec<Match>) -> Vec<Match> {
    let mut matches = buffer;
    matches.clear();
    if let Some(mut regex) = regex(query) {
        let bottom = Point::new(term.bottommost_line(), term.last_column());
        let top = Point::new(term.topmost_line(), Column(0));
        matches.extend(RegexIter::new(
            bottom,
            top,
            Direction::Left,
            term,
            &mut regex,
        ));
    }
    matches
}

/// The regex that finds `query` as plain text, or `None` for an empty query, which finds
/// nothing.
fn regex(query: &str) -> Option<RegexSearch> {
    if query.is_empty() {
        return None;
    }
    // alacritty's `RegexSearch` applies the same rule to the regex it gets, and the flag keeps
    // the rule here, where the design's case rule lives.
    let flag = if is_case_sensitive(query) {
        "(?-i)"
    } else {
        "(?i)"
    };
    let pattern: String = flag
        .chars()
        .chain(query.chars().flat_map(|character| {
            let escape = REGEX_SPECIAL.contains(character).then_some('\\');
            escape.into_iter().chain([character])
        }))
        .collect();
    // An escaped query is a valid regex, and alacritty's limits on the size of a regex are far
    // above a query that a person types, so a failure here has no case to show.
    RegexSearch::new(&pattern).ok()
}

/// What a Search row, a terminal's or the Preview's, says about `count` matches of `query`
/// whose current one has the index `current`: "No match", or the current match's place and
/// the number of matches, such as "3 of 17". An empty query looks for nothing, so it has no
/// note.
pub(crate) fn note(query: &str, current: usize, count: usize) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    if count == 0 {
        return Some(NO_MATCH.to_string());
    }
    Some(format!("{} of {count}", current + 1))
}

/// Whether the match at index `current` of `count` matches is the last one, or with `backward`
/// the first one. A Search row stops there and doesn't go round to the other end
/// (`docs/design.md`, "Find in the scrollback"). Without a match it is at both ends.
pub(crate) fn is_at_end(current: usize, count: usize, backward: bool) -> bool {
    if backward {
        current == 0
    } else {
        current + 1 >= count
    }
}

/// Whether `query` matches case exactly, which a capital letter in it asks for. A query in
/// lowercase matches any case.
pub(crate) fn is_case_sensitive(query: &str) -> bool {
    query.chars().any(char::is_uppercase)
}

/// The characters that mean something in a regex, which a plain-text query escapes. They are
/// the ones that `regex_syntax::escape` escapes.
const REGEX_SPECIAL: &str = "\\.+*?()|[]{}^$#&-~";

#[cfg(test)]
mod tests;
