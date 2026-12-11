//! Finds the link at a character cell of a terminal's line: an OSC 8 hyperlink that a program
//! printed, an `http` or `https` URL in the text, or a path to a file (`docs/design.md`, Mouse),
//! and decides which link shows while the link modifier is held. This module is in the pure
//! core, so the view hands it the characters of the line and maps the result back to character
//! cells.

use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};

use alacritty_terminal::term::cell::Hyperlink;

use crate::character_cells::Point;
use crate::command::Platform;
use crate::keys::Modifiers;
use crate::markdown::link::Found;
use crate::position::Position;

/// One character of a line, as a terminal's character cell holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Character {
    /// The character that the character cell shows.
    pub(crate) symbol: char,
    /// The OSC 8 hyperlink the program printed the character with.
    pub(crate) hyperlink: Option<Hyperlink>,
}

/// A link in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    /// What the link opens.
    pub(crate) target: Target,
    /// The link's characters, as indices into the line.
    pub(crate) characters: Range<usize>,
}

/// What a link opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// A URL, which goes to the system: `http` and `https` to the default browser, and any
    /// other scheme of an OSC 8 hyperlink to the system's app for it.
    Url(String),
    /// The absolute path of a file, which opens in the preview. A path in the text is a link
    /// only when it names a file, which the caller checks off the main thread.
    File {
        /// The file.
        path: PathBuf,
        /// The line and the column that a `:line` or `:line:column` suffix names.
        position: Option<Position>,
    },
}

/// The links that may cover a character of a line, in the order that the check tries them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidates {
    /// A URL or an OSC 8 hyperlink alone, or the paths in the order of `docs/design.md`, Mouse.
    /// The first that `is_link` accepts is the link.
    pub(crate) links: Vec<Link>,
    /// The characters around the one asked for that have the same candidates, so a pointer
    /// that moves over them needs no new reading.
    pub(crate) characters: Range<usize>,
}

/// A link in the terminal's text, with the character cells it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextLink {
    /// What the link opens.
    pub(crate) target: Target,
    /// The link's first character cell.
    pub(crate) start: Point,
    /// The link's last character cell. A link that wraps ends on a later line than it starts.
    pub(crate) end: Point,
}

impl TextLink {
    /// Whether the link covers the character cell at `point`.
    pub(crate) fn has_character_cell(&self, point: Point) -> bool {
        (self.start..=self.end).contains(&point)
    }
}

/// What the pointer is on while the link modifier is held over the text of the terminal with
/// the keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Hover {
    /// A character cell without a link.
    Text(Point),
    /// Paths whose check runs or found no file, in the order that the check tries them, and
    /// the character cells around the pointer that have the same paths. The paint shows nothing
    /// and a click opens nothing.
    Paths {
        paths: Vec<TextLink>,
        around: RangeInclusive<Point>,
    },
    /// A link that the paint underlines and a click opens: a URL, or a path that names a file.
    Link(TextLink),
}

impl Hover {
    /// What the pointer at `pointer` is on, when `links` are the links that may be there, in the
    /// order of `Candidates`, and the character cells `around` it have the same links. A URL
    /// is a link at once, and paths wait for the check that one names a file.
    pub(crate) fn new(
        pointer: Point,
        links: Vec<TextLink>,
        around: RangeInclusive<Point>,
    ) -> Hover {
        let mut links = links.into_iter();
        match links.next() {
            None => Hover::Text(pointer),
            Some(
                url @ TextLink {
                    target: Target::Url(_),
                    ..
                },
            ) => Hover::Link(url),
            Some(first) => Hover::Paths {
                paths: std::iter::once(first).chain(links).collect(),
                around,
            },
        }
    }

    /// Whether the pointer at `pointer` is still on what this hover is on, so the line under it
    /// needs no reading again: the same link, the same paths, or the same character cell.
    pub(crate) fn is_at(&self, pointer: Point) -> bool {
        match self {
            Hover::Text(point) => *point == pointer,
            Hover::Paths { around, .. } => around.contains(&pointer),
            Hover::Link(link) => link.has_character_cell(pointer),
        }
    }

    /// The hover after a check `found` the path that names a file, or `None` when nothing
    /// changes, because the pointer has left the paths of the check.
    #[must_use]
    pub(crate) fn checked(&self, found: &FoundPath) -> Option<Hover> {
        match self {
            Hover::Paths { paths, .. } if *paths == found.paths => {
                paths.get(found.file).map(|link| Hover::Link(link.clone()))
            }
            Hover::Text(_) | Hover::Paths { .. } | Hover::Link(_) => None,
        }
    }

    /// The link that the paint underlines and a click opens.
    pub(crate) fn shown(&self) -> Option<&TextLink> {
        match self {
            Hover::Link(link) => Some(link),
            Hover::Text(_) | Hover::Paths { .. } => None,
        }
    }

    /// The paths that the check of the file system looks at.
    pub(crate) fn paths(&self) -> Option<&[TextLink]> {
        match self {
            Hover::Paths { paths, .. } => Some(paths),
            Hover::Text(_) | Hover::Link(_) => None,
        }
    }
}

/// The paths of a check that found a file, and the index of that file. The view keeps them
/// after the link modifier goes up, until the pointer leaves the path, because a path is a link
/// in the context menu when its check has finished before the right-click (`docs/design.md`,
/// Mouse).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FoundPath {
    paths: Vec<TextLink>,
    file: usize,
}

impl FoundPath {
    /// What the check of `paths` found, when the one at index `file` names a file.
    pub(crate) fn new(paths: Vec<TextLink>, file: Option<usize>) -> Option<FoundPath> {
        file.map(|file| FoundPath { paths, file })
    }

    /// The found path that stays once the pointer is at `pointer`, or off the text with
    /// `None`: it stays while the pointer is on the path that names the file.
    #[must_use]
    pub(crate) fn kept_at(self, pointer: Option<Point>) -> Option<FoundPath> {
        let on_file = self
            .paths
            .get(self.file)
            .is_some_and(|link| pointer.is_some_and(|pointer| link.has_character_cell(pointer)));
        on_file.then_some(self)
    }
}

/// The folders that a path in a terminal's text resolves against.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Places<'a> {
    /// The terminal's folder, for a relative path, or `None` when the system doesn't say it.
    pub(crate) folder: Option<&'a Path>,
    /// The home folder, for a path that starts with `~/`, or `~\` on Windows.
    pub(crate) home: &'a Path,
    /// The platform whose paths the text writes. Only Windows has drives and `\` between
    /// folders.
    pub(crate) platform: Platform,
}

/// Whether `modifiers` are the ones that show and open links: `⌘` alone on macOS and Ctrl
/// alone on Linux and Windows, as in Ghostty.
pub(crate) fn is_link_modifier(modifiers: Modifiers, platform: Platform) -> bool {
    let link = match platform {
        Platform::MacOs => Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        Platform::Linux | Platform::Windows => Modifiers {
            control: true,
            ..Modifiers::default()
        },
    };
    modifiers == link
}

/// The links that may cover the character at `index` of `line`, a line that may wrap across
/// several lines of the screen, or `None` when no link may. A path resolves against `places`.
#[must_use]
pub(crate) fn at(line: &[Character], index: usize, places: &Places) -> Option<Candidates> {
    hyperlink_at(line, index)
        .or_else(|| text_url_at(line, index))
        .map(|link| Candidates {
            characters: link.characters.clone(),
            links: vec![link],
        })
        .or_else(|| paths_at(line, index, places))
}

/// Whether `target` is a link: a URL always, and a path when it names a file and not a folder
/// or nothing. `found` says what the file system has at a path, and is the caller's I/O.
pub(crate) fn is_link(target: &Target, found: impl FnOnce(&Path) -> Found) -> bool {
    match target {
        Target::Url(_) => true,
        Target::File { path, .. } => found(path) == Found::File,
    }
}

/// The index of the first of `targets` that is a link, as `is_link` decides with `found`.
pub(crate) fn first_link<'a>(
    targets: impl IntoIterator<Item = &'a Target>,
    found: impl Fn(&Path) -> Found,
) -> Option<usize> {
    targets
        .into_iter()
        .position(|target| is_link(target, &found))
}

/// The OSC 8 hyperlink that covers the character at `index`: the characters around it that the
/// program printed with the same hyperlink.
fn hyperlink_at(line: &[Character], index: usize) -> Option<Link> {
    let hyperlink = line.get(index)?.hyperlink.as_ref()?;
    Some(Link {
        target: Target::Url(hyperlink.uri().to_string()),
        characters: run_around(line, index, |at| {
            line[at].hyperlink.as_ref() == Some(hyperlink)
        }),
    })
}

/// The `http` or `https` URL in the text that covers the character at `index`.
fn text_url_at(line: &[Character], index: usize) -> Option<Link> {
    let characters = url_at(line, index)?;
    let url = line[characters.clone()]
        .iter()
        .map(|character| character.symbol)
        .collect();
    Some(Link {
        target: Target::Url(url),
        characters,
    })
}

/// The paths in the text that may cover the character at `index`, in the order of
/// `docs/design.md`, Mouse: the text of the quotes around it, the word under it, and that word
/// grown over the spaces around it, longest first. Each comes as it is written, then without a
/// `:line` suffix and a `:line:column` suffix, and then cut at each colon from the last. A path
/// that an earlier candidate already names is left out.
fn paths_at(line: &[Character], index: usize, places: &Places) -> Option<Candidates> {
    if index >= line.len() {
        return None;
    }
    let escapes = has_escaped_spaces(places.platform);
    let word = word_at(line, index, escapes);
    let bare = word
        .clone()
        .into_iter()
        .chain(grown(line, index, word.as_ref(), escapes))
        .map(|text| (text, Quoting::Bare { escapes }));
    let spellings: Vec<Spelling> = quoted_around(line, index)
        .into_iter()
        .map(|text| (text, Quoting::Quoted))
        .chain(bare)
        .flat_map(|(text, quoting)| spellings(line, text, quoting, places.platform))
        .collect();
    let characters = spellings
        .iter()
        .flat_map(|spelling| [spelling.characters.start, spelling.characters.end])
        .fold(word.unwrap_or(index..index + 1), |around, bound| {
            if bound <= index {
                around.start.max(bound)..around.end
            } else {
                around.start..around.end.min(bound)
            }
        });
    let links = spellings
        .into_iter()
        .filter(|spelling| spelling.characters.contains(&index))
        .filter_map(|spelling| {
            Some(Link {
                target: Target::File {
                    path: resolved(&spelling.written, places)?,
                    position: spelling.position,
                },
                characters: spelling.characters,
            })
        })
        .fold(Vec::new(), |mut links: Vec<Link>, link| {
            if !links.iter().any(|kept| kept.path() == link.path()) {
                links.push(link);
            }
            links
        });
    (!links.is_empty()).then_some(Candidates { links, characters })
}

impl Link {
    /// The file of a path link.
    fn path(&self) -> Option<&Path> {
        match &self.target {
            Target::File { path, .. } => Some(path),
            Target::Url(_) => None,
        }
    }
}

/// One way to read a text as a path.
#[derive(Clone, Debug, PartialEq)]
struct Spelling {
    /// The characters of the link, as indices into the line.
    characters: Range<usize>,
    /// The path as the text writes it.
    written: String,
    /// The line and the column after the path.
    position: Option<Position>,
}

/// How a text reads as a path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Quoting {
    /// The text inside quotes or backticks, all of it.
    Quoted,
    /// A text without quotes, without the periods, question and exclamation marks and colons
    /// that end a sentence. With `escapes`, a backslash before a space is not part of the path.
    Bare { escapes: bool },
}

/// Whether a backslash before a space makes the space part of a path, as the shells of macOS
/// and Linux read it. On Windows a backslash separates folders.
fn has_escaped_spaces(platform: Platform) -> bool {
    match platform {
        Platform::MacOs | Platform::Linux => true,
        Platform::Windows => false,
    }
}

/// Whether the character at `at` is a space after a backslash of a path.
fn is_escaped_space(line: &[Character], at: usize) -> bool {
    line[at].symbol == ' '
        && line[at].hyperlink.is_none()
        && at > 0
        && line[at - 1].symbol == '\\'
        && is_path_character(&line[at - 1])
}

/// The characters that make the text between two of them one path candidate.
const QUOTES: [char; 3] = ['\'', '"', '`'];

/// The texts inside the quotes or backticks around the character at `index`, the innermost
/// first. A quote pairs with the nearest one of its kind on the other side, so an apostrophe
/// before a quoted path leaves the path whole.
fn quoted_around(line: &[Character], index: usize) -> Vec<Range<usize>> {
    let mut quoted: Vec<Range<usize>> = QUOTES
        .iter()
        .filter_map(|&quote| {
            let is_quote = |at: usize| line[at].symbol == quote && line[at].hyperlink.is_none();
            if is_quote(index) {
                return None;
            }
            let open = (0..index).rev().find(|&at| is_quote(at))?;
            let close = (index + 1..line.len()).find(|&at| is_quote(at))?;
            Some(open + 1..close)
        })
        .collect();
    quoted.sort_by_key(|text| std::cmp::Reverse(text.start));
    quoted
}

/// The word of path characters around the character at `index`.
fn word_at(line: &[Character], index: usize, escapes: bool) -> Option<Range<usize>> {
    let belongs = |at: usize| is_in_word(line, at, escapes);
    belongs(index).then(|| run_around(line, index, belongs))
}

/// Whether the character at `at` can be part of a word of a path. With `escapes`, a space after
/// a backslash is.
fn is_in_word(line: &[Character], at: usize, escapes: bool) -> bool {
    is_path_character(&line[at]) || (escapes && is_escaped_space(line, at))
}

/// The most spaces that a path without quotes grows over (`docs/design.md`, Mouse).
const MOST_SPACES: usize = 4;

/// The texts that grow from the character at `index` over the spaces around it to whole words
/// on both sides, across at most `MOST_SPACES` spaces, the longest first. `word`, the word
/// under the pointer, is not one of them.
fn grown(
    line: &[Character],
    index: usize,
    word: Option<&Range<usize>>,
    escapes: bool,
) -> Vec<Range<usize>> {
    let belongs = |at: usize| is_in_word(line, at, escapes);
    let is_space =
        |at: usize| line[at].symbol == ' ' && line[at].hyperlink.is_none() && !belongs(at);
    let crosses = |at: &usize| belongs(*at) || is_space(*at);
    let starts: Vec<usize> = (0..=index)
        .rev()
        .take_while(crosses)
        .filter(|&at| belongs(at) && (at == 0 || !belongs(at - 1)))
        .take(MOST_SPACES + 1)
        .collect();
    let ends: Vec<usize> = (index..line.len())
        .take_while(crosses)
        .filter(|&at| belongs(at) && (at + 1 == line.len() || !belongs(at + 1)))
        .map(|last| last + 1)
        .take(MOST_SPACES + 1)
        .collect();
    let mut grown: Vec<Range<usize>> = starts
        .iter()
        .flat_map(|&start| ends.iter().map(move |&end| start..end))
        .filter(|text| Some(text) != word)
        .filter(|text| text.clone().filter(|&at| is_space(at)).count() <= MOST_SPACES)
        .collect();
    grown.sort_by_key(|text| std::cmp::Reverse(text.len()));
    grown
}

/// The ways to read `text` as a path: as it is, without a `:line` and a `:line:column` suffix,
/// and then cut at each of its colons from the last, each read in the same ways. On Windows the
/// colon after a drive letter is part of the path and no cut.
fn spellings(
    line: &[Character],
    text: Range<usize>,
    quoting: Quoting,
    platform: Platform,
) -> Vec<Spelling> {
    let kept = match quoting {
        Quoting::Quoted => text.len(),
        Quoting::Bare { .. } => line[text.clone()]
            .iter()
            .rposition(|character| !".?!:".contains(character.symbol))
            .map_or(0, |last| last + 1),
    };
    let text = text.start..text.start + kept;
    if text.is_empty() {
        return Vec::new();
    }
    let escapes = matches!(quoting, Quoting::Bare { escapes: true });
    let drive = match platform {
        Platform::Windows => line[text.start].symbol.is_ascii_alphabetic(),
        Platform::MacOs | Platform::Linux => false,
    };
    let first_cut = text.start + if drive { 2 } else { 1 };
    let cuts = (first_cut..text.end)
        .rev()
        .filter(|&at| line[at].symbol == ':')
        .map(|colon| text.start..colon);
    std::iter::once(text.clone())
        .chain(cuts)
        .flat_map(|shown| numbered(line, shown, escapes))
        .collect()
}

/// `shown` read as a path, then without a `:line` suffix, then without a `:line:column` suffix.
/// Each reading covers all of `shown`. With `escapes`, a backslash before a space is left out.
fn numbered(line: &[Character], shown: Range<usize>, escapes: bool) -> Vec<Spelling> {
    let spelling = |path: Range<usize>, position| Spelling {
        characters: shown.clone(),
        written: path
            .clone()
            .filter(|&at| !(escapes && path.contains(&(at + 1)) && is_escaped_space(line, at + 1)))
            .map(|at| line[at].symbol)
            .collect(),
        position,
    };
    let whole = spelling(shown.clone(), None);
    let Some((without_line, first)) = without_number(line, shown.clone()) else {
        return vec![whole];
    };
    let with_line = spelling(
        without_line.clone(),
        Some(Position {
            line: first,
            column: None,
        }),
    );
    match without_number(line, without_line) {
        Some((path, second)) => vec![
            whole,
            with_line,
            spelling(
                path,
                Some(Position {
                    line: second,
                    column: Some(first),
                }),
            ),
        ],
        None => vec![whole, with_line],
    }
}

/// `text` without a `:digits` suffix, and the number, when it ends in one after at least one
/// other character.
fn without_number(line: &[Character], text: Range<usize>) -> Option<(Range<usize>, u32)> {
    let digits = line[text.clone()]
        .iter()
        .rev()
        .take_while(|character| character.symbol.is_ascii_digit())
        .count();
    let colon = text.end.checked_sub(digits + 1)?;
    if digits == 0 || colon <= text.start || line[colon].symbol != ':' {
        return None;
    }
    let number = line[colon + 1..text.end]
        .iter()
        .map(|character| character.symbol)
        .collect::<String>()
        .parse()
        .ok()?;
    Some((text.start..colon, number))
}

/// The characters around the one at `index` of `line` whose indices `belongs` accepts, as
/// indices into the line. The character at `index` belongs.
fn run_around(line: &[Character], index: usize, belongs: impl Fn(usize) -> bool) -> Range<usize> {
    let start = (0..index)
        .rev()
        .find(|&at| !belongs(at))
        .map_or(0, |before| before + 1);
    let end = (index..line.len())
        .find(|&at| !belongs(at))
        .unwrap_or(line.len());
    start..end
}

/// The absolute path that `written` names: as it is when it starts with `/`, in the home folder
/// when it starts with `~/`, and in the terminal's folder otherwise. On Windows a path that
/// starts with a drive or `\\` stays as it is, and `~\` is the home folder too.
fn resolved(written: &str, places: &Places) -> Option<PathBuf> {
    let (absolute, in_home) = match places.platform {
        Platform::MacOs | Platform::Linux => (written.starts_with('/'), written.strip_prefix("~/")),
        Platform::Windows => (
            is_absolute_on_windows(written),
            written
                .strip_prefix("~/")
                .or_else(|| written.strip_prefix("~\\")),
        ),
    };
    if absolute {
        Some(PathBuf::from(written))
    } else if let Some(in_home) = in_home {
        Some(places.home.join(in_home))
    } else {
        places.folder.map(|folder| folder.join(written))
    }
}

/// Whether `written` starts with a drive, as in `C:\` or `C:/`, or with `\\`, as a path on
/// another computer does.
fn is_absolute_on_windows(written: &str) -> bool {
    let mut characters = written.chars();
    let drive = characters
        .next()
        .is_some_and(|letter| letter.is_ascii_alphabetic())
        && characters.next() == Some(':')
        && characters
            .next()
            .is_some_and(|slash| slash == '\\' || slash == '/');
    drive || written.starts_with("\\\\")
}

/// Whether `character` can be part of a word of a path in the text. White space, control
/// characters, quotes, brackets, a comma and a semicolon end a word, and so do the characters of
/// an OSC 8 hyperlink.
fn is_path_character(character: &Character) -> bool {
    let symbol = character.symbol;
    character.hyperlink.is_none()
        && !symbol.is_whitespace()
        && !symbol.is_control()
        && !"\"'`<>()[]{}|,;“”‘’".contains(symbol)
}

/// The schemes of the URLs that the text links, in lower case.
const SCHEMES: [&str; 2] = ["http://", "https://"];

/// The URL in `line` that covers the character at `index`. A URL inside another, as in
/// `https://a.example/?next=https://b.example`, belongs to the outer one.
fn url_at(line: &[Character], index: usize) -> Option<Range<usize>> {
    (0..line.len())
        .filter_map(|start| url_from(line, start))
        .find(|url| url.contains(&index))
}

/// The URL that starts at `start` of `line`, when a scheme starts there.
fn url_from(line: &[Character], start: usize) -> Option<Range<usize>> {
    let scheme = SCHEMES
        .iter()
        .find(|scheme| starts_with(&line[start..], scheme))?;
    let after_scheme = start + scheme.len();
    let end = line[after_scheme..]
        .iter()
        .position(|character| !is_url_character(character.symbol))
        .map_or(line.len(), |length| after_scheme + length);
    let end = start + without_trailing_punctuation(&line[start..end]).len();
    (end > after_scheme).then_some(start..end)
}

/// `url` without the punctuation at its end that ends a sentence around it: a period, a comma,
/// a colon, a semicolon, a question or an exclamation mark, a quote, also a curly one, and a
/// closing bracket that closes no bracket in the URL.
fn without_trailing_punctuation(url: &[Character]) -> &[Character] {
    match url.split_last() {
        Some((last, rest))
            if ".,:;!?'“”‘’".contains(last.symbol) || closes_nothing(last.symbol, url) =>
        {
            without_trailing_punctuation(rest)
        }
        _ => url,
    }
}

/// Whether `last`, the last character of `url`, is a closing bracket with more closing than
/// opening brackets of its kind in the URL.
fn closes_nothing(last: char, url: &[Character]) -> bool {
    let opening = match last {
        ')' => '(',
        ']' => '[',
        _ => return false,
    };
    let count = |bracket: char| {
        url.iter()
            .filter(|character| character.symbol == bracket)
            .count()
    };
    count(opening) < count(last)
}

/// Whether `line` starts with `prefix`, in any case.
fn starts_with(line: &[Character], prefix: &str) -> bool {
    line.len() >= prefix.len()
        && line
            .iter()
            .zip(prefix.chars())
            .all(|(character, expected)| character.symbol.eq_ignore_ascii_case(&expected))
}

/// Whether `symbol` can be part of a URL in the text. White space, control characters, quotes
/// and the brackets that usually surround a URL end it, as in Alacritty.
fn is_url_character(symbol: char) -> bool {
    !symbol.is_whitespace() && !symbol.is_control() && !"<>\"{}|^`⟨⟩".contains(symbol)
}

#[cfg(test)]
mod tests;
