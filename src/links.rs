//! Finds the link at a character cell of a terminal's line: an OSC 8 hyperlink that a program
//! printed, an `http` or `https` URL in the text, or a path to a file (`docs/design.md`, Mouse),
//! and decides which link shows while the link modifier is held. This module is in the pure
//! core, so the view hands it the characters of the line and maps the result back to character
//! cells.

use std::ops::Range;
use std::path::{Path, PathBuf};

use alacritty_terminal::term::cell::Hyperlink;

use crate::character_cells::Point;
use crate::command::Platform;
use crate::keys::Modifiers;
use crate::markdown::link::Found;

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
    File(PathBuf),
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
    /// A path whose check runs or found no file. The paint shows nothing and a click opens
    /// nothing.
    Path(TextLink),
    /// A link that the paint underlines and a click opens: a URL, or a path that names a file.
    Link(TextLink),
}

impl Hover {
    /// What the pointer at `pointer` is on, when `link` is the link there. A URL is a link at
    /// once, and a path waits for the check that it names a file.
    pub(crate) fn new(pointer: Point, link: Option<TextLink>) -> Hover {
        match link {
            None => Hover::Text(pointer),
            Some(link) => match link.target {
                Target::Url(_) => Hover::Link(link),
                Target::File(_) => Hover::Path(link),
            },
        }
    }

    /// Whether the pointer at `pointer` is still on what this hover is on, so the line under it
    /// needs no reading again: the same link or path, or the same character cell.
    pub(crate) fn is_at(&self, pointer: Point) -> bool {
        match self {
            Hover::Text(point) => *point == pointer,
            Hover::Path(link) | Hover::Link(link) => link.has_character_cell(pointer),
        }
    }

    /// The hover after the check of `path` found whether it names a file, or `None` when
    /// nothing changes: the path names no file, or the pointer has left it.
    #[must_use]
    pub(crate) fn checked(&self, path: &TextLink, is_file: bool) -> Option<Hover> {
        match self {
            Hover::Path(checked) if is_file && checked == path => {
                Some(Hover::Link(checked.clone()))
            }
            Hover::Text(_) | Hover::Path(_) | Hover::Link(_) => None,
        }
    }

    /// The link that the paint underlines and a click opens.
    pub(crate) fn shown(&self) -> Option<&TextLink> {
        match self {
            Hover::Link(link) => Some(link),
            Hover::Text(_) | Hover::Path(_) => None,
        }
    }

    /// The path that the check of the file system looks at.
    pub(crate) fn path(&self) -> Option<&TextLink> {
        match self {
            Hover::Path(path) => Some(path),
            Hover::Text(_) | Hover::Link(_) => None,
        }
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

/// The link that covers the character at `index` of `line`, a line that may wrap across
/// several lines of the screen. A path resolves against `places`.
#[must_use]
pub(crate) fn at(line: &[Character], index: usize, places: &Places) -> Option<Link> {
    hyperlink_at(line, index)
        .or_else(|| text_url_at(line, index))
        .or_else(|| path_at(line, index, places))
}

/// Whether `target` is a link: a URL always, and a path when it names a file and not a folder
/// or nothing. `found` says what the file system has at a path, and is the caller's I/O.
pub(crate) fn is_link(target: &Target, found: impl FnOnce(&Path) -> Found) -> bool {
    match target {
        Target::Url(_) => true,
        Target::File(path) => found(path) == Found::File,
    }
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

/// The path in the text that covers the character at `index`: the characters around it up to
/// a separator, without the periods, question and exclamation marks that end a sentence.
fn path_at(line: &[Character], index: usize, places: &Places) -> Option<Link> {
    let belongs = |at: usize| {
        is_path_character(&line[at])
            || (places.platform == Platform::Windows && is_drive_colon(line, at))
    };
    if index >= line.len() || !belongs(index) {
        return None;
    }
    let run = run_around(line, index, belongs);
    let kept = line[run.clone()]
        .iter()
        .rposition(|character| !".?!".contains(character.symbol))
        .map_or(0, |last| last + 1);
    let characters = run.start..run.start + kept;
    if !characters.contains(&index) {
        return None;
    }
    let written: String = line[characters.clone()]
        .iter()
        .map(|character| character.symbol)
        .collect();
    Some(Link {
        target: Target::File(resolved(&written, places)?),
        characters,
    })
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

/// Whether the character at `at` is the colon of a Windows drive, as in `C:\` or `C:/`: a
/// colon after a single letter that starts a path, and before a slash.
fn is_drive_colon(line: &[Character], at: usize) -> bool {
    let symbol = |at: usize| line.get(at).map(|character| character.symbol);
    let starts_path = at < 2 || !is_path_character(&line[at - 2]);
    symbol(at) == Some(':')
        && at >= 1
        && symbol(at - 1).is_some_and(|letter| letter.is_ascii_alphabetic())
        && starts_path
        && symbol(at + 1).is_some_and(|slash| slash == '\\' || slash == '/')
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

/// Whether `character` can be part of a path in the text. White space, control characters,
/// quotes, brackets, a comma, a semicolon and a colon end a path, and so do the characters of
/// an OSC 8 hyperlink. A colon ends it so that the line and column after a path, as in
/// `src/grid.rs:42:7`, are not part of it.
fn is_path_character(character: &Character) -> bool {
    let symbol = character.symbol;
    character.hyperlink.is_none()
        && !symbol.is_whitespace()
        && !symbol.is_control()
        && !"\"'`<>()[]{}|,;:“”‘’".contains(symbol)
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
/// a colon, a semicolon, a question or an exclamation mark, a quote, and a closing bracket
/// that closes no bracket in the URL.
fn without_trailing_punctuation(url: &[Character]) -> &[Character] {
    match url.split_last() {
        Some((last, rest))
            if ".,:;!?'".contains(last.symbol) || closes_nothing(last.symbol, url) =>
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
