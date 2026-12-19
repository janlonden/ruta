//! Search in files of the focused terminal's file tree, from `docs/design.md`, section "Search
//! in files". This module is in the pure core: `PlainQuery` is the plain-text query with its
//! case rule, and `SearchInFiles` holds the matching lines found so far, grouped by file, with
//! the rows they show as. The lines arrive in batches from `find` in the edge layer, which runs off
//! the main thread.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::file_search::{Reading, stopped_at_limit, with_separators};
use crate::list::{self, List, Scroll, Selection};
use crate::position::Position;

mod find;

pub(crate) use find::find;

/// The plain-text query of a search in files. It has no regex, and it ignores case unless it
/// has a capital letter, as the search row of a terminal does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlainQuery {
    text: String,
    /// `text` in lower case, which a query without a capital letter matches.
    folded: String,
    case: Case,
}

/// Whether a query matches case exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Case {
    Exact,
    Ignored,
}

impl PlainQuery {
    /// The query for `text`, or `None` for an empty one, which searches nothing.
    pub(crate) fn new(text: &str) -> Option<PlainQuery> {
        if text.is_empty() {
            return None;
        }
        let case = if crate::search::is_case_sensitive(text) {
            Case::Exact
        } else {
            Case::Ignored
        };
        Some(PlainQuery {
            text: text.to_string(),
            folded: text.to_lowercase(),
            case,
        })
    }

    /// The text of the query, as it was typed.
    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the query matches case exactly.
    pub(crate) fn case(&self) -> Case {
        self.case
    }

    /// The first match in `text` at or after the byte `from`, as a range of bytes.
    pub(crate) fn find_in(&self, text: &str, from: usize) -> Option<Range<usize>> {
        let rest = text.get(from..)?;
        let start = match self.case {
            Case::Exact => rest.find(&self.text)?,
            // Most queries are ASCII, and their bytes compare without folding each character
            // of every line that a walk of the folder reads.
            Case::Ignored if self.folded.is_ascii() => {
                rest.as_bytes()
                    .windows(self.folded.len())
                    .position(|window| window.eq_ignore_ascii_case(self.folded.as_bytes()))?
            }
            Case::Ignored => {
                return rest.char_indices().find_map(|(offset, _)| {
                    let start = from + offset;
                    self.folded_end(text, start).map(|end| start..end)
                });
            }
        };
        Some(from + start..from + start + self.text.len())
    }

    /// The end of a match of the folded query that starts at the byte `start` of `text`, or
    /// `None` when none starts there. A character may fold to more than one, so the folded
    /// characters of `text` are compared one by one.
    fn folded_end(&self, text: &str, start: usize) -> Option<usize> {
        let mut wanted = self.folded.chars().peekable();
        for (offset, character) in text[start..].char_indices() {
            for folded in character.to_lowercase() {
                if wanted.next() != Some(folded) {
                    return None;
                }
            }
            if wanted.peek().is_none() {
                return Some(start + offset + character.len_utf8());
            }
        }
        None
    }
}

/// The characters of a line that a row shows at the default font size. The box is as wide as
/// the palette, and the line number and the space around it take the rest.
const ROOM: usize = 70;

/// The characters that a row keeps past `ROOM`, so that the row's own ellipsis shows where a
/// line goes on, also with a narrower font.
const PAST_ROOM: usize = 8;

/// What stands for the start of a line that a row leaves out.
const ELLIPSIS: &str = "…";

/// A line that matches the query: its number and the part of its text that a row shows. The
/// texts are built once, when the line is found, because the box draws them on every frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hit {
    line: u32,
    /// `line` as text.
    number: String,
    text: Arc<str>,
    matches: Vec<Range<usize>>,
}

impl Hit {
    /// The row of line number `line`, whose text is `text`, for `query`.
    pub(crate) fn new(line: u32, text: &str, query: &PlainQuery) -> Hit {
        let clean: String = text
            .trim_end_matches(['\r', '\n'])
            .chars()
            .map(|character| {
                if character.is_control() {
                    ' '
                } else {
                    character
                }
            })
            .collect();
        let indent = clean.len() - clean.trim_start().len();
        let found_in_line = || {
            std::iter::successors(query.find_in(&clean, 0), |found| {
                query.find_in(&clean, found.end)
            })
        };
        // A query that starts with a space can match wholly or partly in the indent, which the
        // row leaves out.
        let start = found_in_line()
            .find(|found| found.end > indent)
            .filter(|found| clean[indent..found.end].chars().count() >= ROOM)
            .map_or(indent, |found| {
                let before = &clean[indent..found.start.max(indent)];
                before
                    .char_indices()
                    .rev()
                    .nth(ROOM / 3 - 1)
                    .map_or(indent, |(offset, _)| indent + offset)
            });
        let starts_cut = start > indent;
        // The ellipsis takes the place of the first character that would show.
        let start = if starts_cut {
            start + clean[start..].chars().next().map_or(0, char::len_utf8)
        } else {
            start
        };
        let end = clean[start..]
            .char_indices()
            .nth(ROOM + PAST_ROOM)
            .map_or(clean.len(), |(offset, _)| start + offset);
        let ellipsis = if starts_cut { ELLIPSIS } else { "" };
        let shift = ellipsis.len();
        let matches = found_in_line()
            .skip_while(|found| found.end <= start)
            .take_while(|found| found.start < end)
            .map(|found| shift + found.start.max(start) - start..shift + found.end.min(end) - start)
            .collect();
        Hit {
            line,
            number: line.to_string(),
            text: [ellipsis, &clean[start..end]].concat().into(),
            matches,
        }
    }

    /// The place in the file that the preview opens at: the line, without a column.
    pub(crate) fn position(&self) -> Position {
        Position {
            line: self.line,
            column: None,
        }
    }

    /// The line number as text.
    pub(crate) fn number(&self) -> &str {
        &self.number
    }

    /// The part of the line that the row shows, with an ellipsis first when the line has text
    /// before that part.
    pub(crate) fn text(&self) -> &Arc<str> {
        &self.text
    }

    /// The matches of the query in `text()`, as ranges of bytes.
    pub(crate) fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }
}

/// The matching lines found so far, grouped by file in the order found, and the selected one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SearchInFiles {
    /// `None` while the field is empty.
    query: Option<PlainQuery>,
    files: Vec<FileHits>,
    /// The matches of every file.
    hit_count: usize,
    /// The selected row and the rows that show. A row is a file's heading or one of its
    /// matches, and the selection is always on a match.
    selection: Selection,
}

/// One file of the search and its matches, with the texts of its heading, which are built
/// when the matches arrive because the box draws them on every frame.
#[derive(Clone, Debug, PartialEq)]
struct FileHits {
    /// Relative to the root.
    path: PathBuf,
    name: Arc<str>,
    /// The folder of `path`, which is empty at the root.
    folder: Arc<str>,
    hits: Vec<Hit>,
    /// The number of `hits`, as text.
    count: String,
    /// The position of the first of `hits` among the matches of every file.
    first: usize,
    /// The row of the file's heading among the headings and matches of every file.
    row: usize,
}

/// A row that shows in the box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row<'a> {
    /// The heading of a file's matches: its path, its name and folder, and its number of
    /// matches as text.
    Heading {
        path: &'a Path,
        name: &'a Arc<str>,
        folder: &'a Arc<str>,
        count: &'a str,
    },
    /// A match, with its position among the matches of every file.
    Hit {
        index: usize,
        /// The file's path, relative to the root.
        path: &'a Path,
        /// The width in characters of the column of line numbers: the digits of the widest
        /// that shows. The numbers line up at its right end.
        width: usize,
        hit: &'a Hit,
        selected: bool,
    },
}

// `with_hits` adds every match that a search finds, which makes it a hot path
// (`docs/rust-standards.md`, "Ownership and speed"). It takes the search by value and extends
// its lists in place, so a batch costs no copy of the matches before it.
impl SearchInFiles {
    /// A search for `query` that has found nothing yet.
    pub(crate) fn new(query: Option<PlainQuery>) -> SearchInFiles {
        SearchInFiles {
            query,
            ..SearchInFiles::default()
        }
    }

    /// The query that the search is for, or `None` while the field is empty.
    pub(crate) fn query(&self) -> Option<&PlainQuery> {
        self.query.as_ref()
    }

    /// The dim text beside the query: the matches and their files, and whether the search
    /// still runs.
    pub(crate) fn count(&self, reading: Reading) -> Option<String> {
        self.query.as_ref()?;
        let files = self.files.len();
        let found = (self.hit_count > 0).then(|| {
            format!(
                "{} in {} {}",
                with_separators(self.hit_count),
                with_separators(files),
                if files == 1 { "file" } else { "files" }
            )
        });
        match (reading, found) {
            (Reading::Running, Some(found)) => Some(format!("{SEARCHING}: {found}")),
            (Reading::Running, None) => Some(SEARCHING.into()),
            (Reading::Done | Reading::Limited, found) => found,
        }
    }

    /// The dim lines under the rows: the rule of the query while the field is empty, and
    /// whether the search found nothing or stopped at the limit.
    pub(crate) fn notes(&self, reading: Reading) -> impl Iterator<Item = &'static str> {
        let empty = self.query.is_none();
        let rule = empty.then_some(QUERY_RULE);
        let no_match =
            (!empty && reading != Reading::Running && self.hit_count == 0).then_some(NO_MATCH);
        let limited = (!empty && reading == Reading::Limited).then(stopped_at_limit);
        rule.into_iter().chain(no_match).chain(limited)
    }

    /// The search with more matching lines, each with its path relative to the root. The
    /// lines of one file arrive together, so a line of the last file joins its group.
    #[must_use]
    pub(crate) fn with_hits(mut self, hits: Vec<(PathBuf, Hit)>) -> SearchInFiles {
        let had_hits = self.hit_count > 0;
        // The last file may gain matches, and so may every file that the batch adds.
        let touched = self.files.len().saturating_sub(1);
        for (path, hit) in hits {
            match self.files.last_mut() {
                Some(last) if last.path == path => last.hits.push(hit),
                _ => {
                    let row = self.row_count();
                    self.files.push(FileHits {
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into(),
                        folder: path
                            .parent()
                            .unwrap_or(Path::new(""))
                            .to_string_lossy()
                            .into(),
                        path,
                        hits: vec![hit],
                        count: String::new(),
                        first: self.hit_count,
                        row,
                    });
                }
            }
            self.hit_count += 1;
        }
        for file in &mut self.files[touched..] {
            file.count = file.hits.len().to_string();
        }
        if !had_hits && self.hit_count > 0 {
            return self.at_first_match();
        }
        self
    }

    /// The search in a box with room for `rows` rows. The heading of the top file covers the
    /// first row, so it shows the heading and a match also with room for one row. With room for
    /// no row it shows the selected match alone.
    #[must_use]
    pub(crate) fn fitting(self, rows: usize) -> SearchInFiles {
        let count = self.row_count();
        let selection = self.selection.with_headings(true).fitting(rows, count);
        let selection = selection.uncovered(false, count, covered(selection));
        SearchInFiles { selection, ..self }
    }

    /// The search with its first match selected and shown under its file's heading.
    #[must_use]
    pub(crate) fn at_first_match(self) -> SearchInFiles {
        let cleared = self.selection.cleared();
        let selection = if self.hit_count > 0 {
            cleared.showing_below(1, self.row_count(), covered(cleared))
        } else {
            cleared
        };
        SearchInFiles { selection, ..self }
    }

    /// The rows that show. The first is always a heading: the heading of the file whose
    /// match or heading would show there.
    pub(crate) fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        let shown = self.shown();
        let width = shown
            .clone()
            .filter_map(|row| self.hit_at(row))
            .map(|(_, hit)| digits(hit.line))
            .max()
            .unwrap_or(0)
            .max(LINE_NUMBER_DIGITS);
        let top = shown.start..shown.start + covered(self.selection);
        shown.filter_map(move |row| {
            let file = self.file_at(row)?;
            match self.hit_at(row) {
                Some((index, hit)) if !top.contains(&row) => Some(Row::Hit {
                    index,
                    path: &file.path,
                    width,
                    hit,
                    selected: row == self.selection.index(),
                }),
                Some(_) | None => Some(Row::Heading {
                    path: &file.path,
                    name: &file.name,
                    folder: &file.folder,
                    count: &file.count,
                }),
            }
        })
    }

    /// The headings and the matches.
    fn row_count(&self) -> usize {
        self.files.len() + self.hit_count
    }

    /// The file whose heading or match is the row `row`.
    fn file_at(&self, row: usize) -> Option<&FileHits> {
        let after = self.files.partition_point(|file| file.row <= row);
        self.files.get(after.checked_sub(1)?)
    }

    /// The match on the row `row`, with its position among every match, or `None` on a
    /// heading.
    fn hit_at(&self, row: usize) -> Option<(usize, &Hit)> {
        let file = self.file_at(row)?;
        let in_file = row.checked_sub(file.row + 1)?;
        file.hits
            .get(in_file)
            .map(|hit| (file.first + in_file, hit))
    }

    /// The row of the match at `index` among every match.
    fn row_of(&self, index: usize) -> usize {
        let after = self.files.partition_point(|file| file.first <= index);
        let file = &self.files[after - 1];
        file.row + 1 + index - file.first
    }

    /// The search with the selection on the match after the selected one, as `step` counts.
    fn moved_to(self, step: fn(usize, usize) -> usize) -> SearchInFiles {
        let Some((index, _)) = self.hit_at(self.selection.index()) else {
            return self;
        };
        let row = self.row_of(step(index, self.hit_count));
        SearchInFiles {
            selection: self
                .selection
                .showing_below(row, self.row_count(), covered(self.selection)),
            ..self
        }
    }
}

/// What the box says under an empty field.
const QUERY_RULE: &str = "Plain text. A capital letter makes the search match case.";

/// What the count beside the query starts with while the search runs.
const SEARCHING: &str = "Searching";

/// What the box says when the search found nothing.
pub(crate) const NO_MATCH: &str = "No match";

/// The rows at the top that the heading of the top file covers with `selection`: one, or none
/// where only one row shows, which is then the selected match.
fn covered(selection: Selection) -> usize {
    usize::from(selection.rows() > 1)
}

/// The least digits that the column of line numbers has room for.
const LINE_NUMBER_DIGITS: usize = 3;

/// The digits of `number`.
fn digits(number: u32) -> usize {
    number.checked_ilog10().map_or(1, |log| log as usize + 1)
}

impl List for SearchInFiles {
    /// The file of a match, and its place in the file.
    type Choice = (PathBuf, Position);

    /// The search with the next match selected, wrapping at the end. Headings can't be
    /// selected.
    fn select_next(self) -> SearchInFiles {
        self.moved_to(list::next)
    }

    /// The search with the previous match selected, wrapping at the start.
    fn select_previous(self) -> SearchInFiles {
        self.moved_to(list::previous)
    }

    fn chosen(&self) -> Option<(PathBuf, Position)> {
        let row = self.selection.index();
        let (_, hit) = self.hit_at(row)?;
        let file = self.file_at(row)?;
        Some((file.path.clone(), hit.position()))
    }
}

impl Scroll for SearchInFiles {
    fn shown(&self) -> Range<usize> {
        self.selection.shown(self.row_count())
    }

    /// The search after the wheel turned. The heading of the top file covers the top row, so
    /// the rows never stop where it would hide the selected match (`docs/design.md`, Search in
    /// files).
    fn scrolled(self, rows: f32) -> SearchInFiles {
        let count = self.row_count();
        let selection = self.selection.scrolled(rows, count).uncovered(
            rows > 0.,
            count,
            covered(self.selection),
        );
        SearchInFiles { selection, ..self }
    }
}

#[cfg(test)]
mod tests;
