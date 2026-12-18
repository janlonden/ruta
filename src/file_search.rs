//! Finding a file of the focused terminal's file tree by letters of its path, from
//! `docs/design.md`, section "Find a file". This module is in the pure core: `FileSearch` holds
//! the files found so far and the matches of the query. The files arrive in batches from `find`
//! in the edge layer, which runs off the main thread.

use std::cmp::{Ordering, Reverse};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::command::Platform;
use crate::list::{List, Query, Scroll, Selection};

mod find;

pub(crate) use find::{Files, Stop, find};

/// The most files a search reads.
pub(crate) const LIMIT: usize = 100_000;

/// What the file search says when no file matches.
pub(crate) const NO_MATCH: &str = "No file matches";

/// How far the reading of the files has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Running,
    Done,
    /// The search stopped at `LIMIT` files.
    Limited,
}

impl Reading {
    /// The reading after `find` returned, which says whether it stopped at the limit.
    pub(crate) fn ended(limited: bool) -> Reading {
        if limited {
            Reading::Limited
        } else {
            Reading::Done
        }
    }
}

/// The files found so far, the query and the matches in rank order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FileSearch {
    /// The platform whose separators end the folders of a path.
    platform: Platform,
    files: Vec<File>,
    /// The paths of `files` in lower case, one after the other, which the query matches
    /// against. One buffer for all of them costs one allocation per batch, not one per path.
    keys: String,
    query: String,
    /// Indexes into `files`, shorter path first and then by path. Among matches with as
    /// many letters in the file name, this is the rank order.
    order: Vec<usize>,
    /// The position of each file in `order`.
    positions: Vec<usize>,
    /// Best match first.
    matches: Vec<Match>,
    /// An index into `matches`, and the rows that show.
    selection: Selection,
    /// Whether an arrow key moved the selection since the query last changed. Until then
    /// the selection stays on the best match.
    moved: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct File {
    /// Relative to the root.
    path: PathBuf,
    /// Where the path in lower case lies in `FileSearch::keys`.
    key: Range<usize>,
}

impl File {
    /// The path in lower case, out of the search's `keys`.
    fn key<'a>(&self, keys: &'a str) -> &'a str {
        &keys[self.key.clone()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Match {
    /// An index into `files`.
    file: usize,
    /// How many letters of the query fall in the file name.
    in_name: usize,
}

// `with_files`, and `with_query` of `Query`, rank up to `LIMIT` files on every batch and every
// change to the query, which makes them a hot path (`docs/rust-standards.md`, "Ownership and
// speed"). They take the search by value and sort and extend its own lists in place, so a
// change costs no copy of 100,000 paths.
impl Default for FileSearch {
    /// An empty search on the platform that the app runs on.
    fn default() -> FileSearch {
        FileSearch::new(Platform::current())
    }
}

impl FileSearch {
    /// An empty search of paths that `platform` writes.
    pub(crate) fn new(platform: Platform) -> FileSearch {
        FileSearch {
            platform,
            files: Vec::new(),
            keys: String::new(),
            query: String::new(),
            order: Vec::new(),
            positions: Vec::new(),
            matches: Vec::new(),
            selection: Selection::default(),
            moved: false,
        }
    }

    /// The text of the query field.
    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The number of files found so far.
    fn file_count(&self) -> usize {
        self.files.len()
    }

    /// The search with more found files. A selection that an arrow key moved stays on the
    /// same file.
    #[must_use]
    pub(crate) fn with_files(mut self, paths: Vec<PathBuf>) -> FileSearch {
        let selected = self
            .selected_match()
            .filter(|_| self.moved)
            .map(|found| found.file);
        let first = self.files.len();
        let keys = &mut self.keys;
        self.files.extend(paths.into_iter().map(|path| File {
            key: push_key(keys, &path),
            path,
        }));
        let (files, keys) = (&self.files, self.keys.as_str());
        let mut added: Vec<usize> = (first..files.len()).collect();
        added.sort_by(|&a, &b| path_order(keys, &files[a], &files[b]));
        self.order = merge(self.order, added, |&a, &b| {
            path_order(keys, &files[a], &files[b])
        });
        // `order` holds every file, so the loop writes each position, old ones included.
        self.positions.resize(files.len(), 0);
        for (position, &file) in self.order.iter().enumerate() {
            self.positions[file] = position;
        }
        let letters = letters(&self.query);
        let mut added: Vec<Match> = self.score(&letters, first..self.files.len()).collect();
        let positions = &self.positions;
        added.sort_unstable_by_key(|found| rank(positions, found));
        self.matches = merge(self.matches, added, |a, b| {
            rank(positions, a).cmp(&rank(positions, b))
        });
        if let Some(file) = selected {
            let index = self
                .matches
                .iter()
                .position(|found| found.file == file)
                .unwrap_or(0);
            self.selection = self.selection.relocated(index, self.matches.len());
        }
        self
    }

    /// The paths of the matching files, best match first.
    pub(crate) fn matches(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.matches
            .iter()
            .map(|found| self.files[found.file].path.as_path())
    }

    /// The selected match, relative to the root, or `None` when nothing matches.
    pub(crate) fn selected(&self) -> Option<&Path> {
        self.selected_match()
            .map(|found| self.files[found.file].path.as_path())
    }

    /// The position of the selected file in `matches()`, or `None` when nothing matches.
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.selected_match().map(|_| self.selection.index())
    }

    /// The search with the selection moved by an arrow key, or unchanged when nothing matches.
    fn moved_to(self, step: fn(Selection, usize) -> Selection) -> FileSearch {
        let count = self.matches.len();
        if count == 0 {
            return self;
        }
        FileSearch {
            selection: step(self.selection, count),
            moved: true,
            ..self
        }
    }

    /// The search in a box with room for `rows` rows.
    #[must_use]
    pub(crate) fn fitting(self, rows: usize) -> FileSearch {
        let selection = self.selection.fitting(rows, self.matches.len());
        FileSearch { selection, ..self }
    }

    /// The search with the best match selected, as after a change to the query.
    #[must_use]
    pub(crate) fn at_best_match(self) -> FileSearch {
        FileSearch {
            selection: self.selection.cleared(),
            moved: false,
            ..self
        }
    }

    fn selected_match(&self) -> Option<&Match> {
        self.matches.get(self.selection.index())
    }

    /// The dim line under the rows: whether the reading still runs or stopped at the limit,
    /// and when nothing matches.
    pub(crate) fn note(&self, reading: Reading) -> Option<String> {
        match reading {
            Reading::Limited => Some(stopped_at_limit().into()),
            Reading::Running => Some(format!(
                "Reading files: {}",
                with_separators(self.file_count())
            )),
            Reading::Done if self.selected().is_none() => Some(NO_MATCH.into()),
            Reading::Done => None,
        }
    }

    /// The matches of `letters` among `files`, in the order of `files`.
    fn score<'a>(
        &'a self,
        letters: &'a str,
        files: impl IntoIterator<Item = usize> + 'a,
    ) -> impl Iterator<Item = Match> + 'a {
        files.into_iter().filter_map(|file| {
            letters_in_name(letters, self.files[file].key(&self.keys), self.platform)
                .map(|in_name| Match { file, in_name })
        })
    }
}

impl List for FileSearch {
    type Choice = PathBuf;

    /// The search with the next match selected, wrapping at the end.
    fn select_next(self) -> FileSearch {
        self.moved_to(Selection::next)
    }

    /// The search with the previous match selected, wrapping at the start.
    fn select_previous(self) -> FileSearch {
        self.moved_to(Selection::previous)
    }

    fn chosen(&self) -> Option<PathBuf> {
        self.selected().map(Path::to_path_buf)
    }
}

impl Scroll for FileSearch {
    fn shown(&self) -> Range<usize> {
        self.selection.shown(self.matches.len())
    }

    fn scrolled(self, rows: f32) -> FileSearch {
        let selection = self.selection.scrolled(rows, self.matches.len());
        FileSearch { selection, ..self }
    }
}

impl Query for FileSearch {
    /// The search for `query`, with the best match selected.
    fn with_query(mut self, query: &str) -> FileSearch {
        let extends = query.starts_with(self.query.as_str());
        self.query.clear();
        self.query.push_str(query);
        if extends {
            self.narrowed()
        } else {
            self.rescored()
        }
    }
}

impl FileSearch {
    /// The search after letters were added to the end of the query.
    fn narrowed(mut self) -> FileSearch {
        // A longer query matches only files that the shorter one matched, so the matches are
        // scored again where they lie.
        let letters = letters(&self.query);
        let (files, keys, platform) = (&self.files, self.keys.as_str(), self.platform);
        self.matches.retain_mut(|found| {
            let Some(in_name) = letters_in_name(&letters, files[found.file].key(keys), platform)
            else {
                return false;
            };
            found.in_name = in_name;
            true
        });
        let positions = &self.positions;
        self.matches
            .sort_unstable_by_key(|found| rank(positions, found));
        FileSearch {
            selection: self.selection.cleared(),
            moved: false,
            ..self
        }
    }

    /// The search after any other change to the query, which may match files that the old
    /// query did not.
    fn rescored(mut self) -> FileSearch {
        let letters = letters(&self.query);
        // Scoring in path order leaves only the letters in the file name to sort by. The new
        // matches go into the buffer of the old ones.
        let mut matches = std::mem::take(&mut self.matches);
        matches.clear();
        matches.extend(self.score(&letters, self.order.iter().copied()));
        matches.sort_by_key(|found| Reverse(found.in_name));
        FileSearch {
            matches,
            selection: self.selection.cleared(),
            moved: false,
            ..self
        }
    }
}

/// The dim line of a search that stopped at `LIMIT` files. It is built once, because the box
/// that shows it draws it on every frame.
pub(crate) fn stopped_at_limit() -> &'static str {
    static STOPPED: LazyLock<String> =
        LazyLock::new(|| format!("The search stopped at {} files.", with_separators(LIMIT)));
    &STOPPED
}

/// `count` with a comma between each group of three digits, such as `100,000`.
pub(crate) fn with_separators(count: usize) -> String {
    let digits = count.to_string();
    digits
        .chars()
        .enumerate()
        .fold(String::new(), |mut text, (index, digit)| {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                text.push(',');
            }
            text.push(digit);
            text
        })
}

/// The letters of a query that the paths must contain, in lower case. Spaces don't count.
fn letters(query: &str) -> String {
    query
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// More letters in the file name come first, then the order of `path_order`, given as the
/// position of each file.
fn rank(positions: &[usize], found: &Match) -> (Reverse<usize>, usize) {
    (Reverse(found.in_name), positions[found.file])
}

/// The shorter path first, then by path.
fn path_order(keys: &str, a: &File, b: &File) -> Ordering {
    let (a_key, b_key) = (a.key(keys), b.key(keys));
    a_key
        .len()
        .cmp(&b_key.len())
        .then_with(|| a_key.cmp(b_key))
        .then_with(|| a.path.cmp(&b.path))
}

/// Appends `path` in lower case to `keys`, and returns where it lies. The search reads up to
/// `LIMIT` paths, so an ASCII path, which most are, changes case in place. A path with other
/// letters goes through `to_lowercase`, which knows their rules.
fn push_key(keys: &mut String, path: &Path) -> Range<usize> {
    let start = keys.len();
    let text = path.to_string_lossy();
    if text.is_ascii() {
        keys.push_str(&text);
        keys[start..].make_ascii_lowercase();
    } else {
        keys.push_str(&text.to_lowercase());
    }
    start..keys.len()
}

/// Two sorted lists as one, which costs less than sorting them together when many files
/// have been found.
fn merge<T>(old: Vec<T>, new: Vec<T>, compare: impl Fn(&T, &T) -> Ordering) -> Vec<T> {
    let mut merged = Vec::with_capacity(old.len() + new.len());
    let mut old = old.into_iter().peekable();
    let mut new = new.into_iter().peekable();
    loop {
        let next = match (old.peek(), new.peek()) {
            (Some(a), Some(b)) if compare(a, b) != Ordering::Greater => old.next(),
            (_, Some(_)) => new.next(),
            (Some(_), None) => old.next(),
            (None, None) => break,
        };
        merged.extend(next);
    }
    merged
}

/// How many letters of `query` fall in the file name of `key`, a path that `platform` writes,
/// or `None` when the letters don't all appear in `key` in order. Matching from the end puts
/// as many letters as possible in the file name.
fn letters_in_name(query: &str, key: &str, platform: Platform) -> Option<usize> {
    let name_start = key
        .rfind(|character| platform.is_separator(character))
        .map_or(0, |separator| separator + 1);
    // No byte of a character outside ASCII equals an ASCII byte, so for an ASCII query the
    // bytes match the same letters as the characters do, in less time.
    if query.is_ascii() {
        match_from_end(query.bytes(), key.bytes().enumerate(), name_start)
    } else {
        match_from_end(query.chars(), key.char_indices(), name_start)
    }
}

/// `letters_in_name` over the letters of a query and the positioned letters of a key.
fn match_from_end<T: PartialEq>(
    query: impl DoubleEndedIterator<Item = T>,
    key: impl DoubleEndedIterator<Item = (usize, T)>,
    name_start: usize,
) -> Option<usize> {
    let mut letters = query.rev().peekable();
    let mut in_name = 0;
    for (position, key_letter) in key.rev() {
        let Some(letter) = letters.peek() else {
            break;
        };
        if key_letter == *letter {
            letters.next();
            if position >= name_start {
                in_name += 1;
            }
        }
    }
    letters.peek().is_none().then_some(in_name)
}

#[cfg(test)]
mod tests;
