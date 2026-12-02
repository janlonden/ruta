//! Finds the link at a character cell of a terminal's line: an OSC 8 hyperlink that a program
//! printed, an `http` or `https` URL in the text, or a path to a file (`docs/design.md`, Mouse).
//! This module is in the pure core, so the view hands it the characters of the line and maps
//! the result back to character cells.

use std::ops::Range;
use std::path::{Path, PathBuf};

use alacritty_terminal::term::cell::Hyperlink;

use crate::command::Platform;
use crate::keys::Modifiers;
use crate::markdown::link::Found;

/// One character of a line, as a terminal's character cell holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Character {
    /// The character that the character cell shows.
    pub(crate) c: char,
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

/// The folders that a path in a terminal's text resolves against.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Places<'a> {
    /// The terminal's folder, for a relative path, or `None` when the system doesn't say it.
    pub(crate) folder: Option<&'a Path>,
    /// The home folder, for a path that starts with `~/`.
    pub(crate) home: &'a Path,
}

/// Whether `modifiers` are the ones that show and open links: `⌘` alone on macOS and Ctrl
/// alone on Linux, as in Ghostty.
pub(crate) fn is_link_modifier(modifiers: Modifiers, platform: Platform) -> bool {
    let link = match platform {
        Platform::MacOs => Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        Platform::Linux => Modifiers {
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
    let same = |character: &Character| character.hyperlink.as_ref() == Some(hyperlink);
    let start = line[..index]
        .iter()
        .rposition(|character| !same(character))
        .map_or(0, |before| before + 1);
    let end = line[index..]
        .iter()
        .position(|character| !same(character))
        .map_or(line.len(), |length| index + length);
    Some(Link {
        target: Target::Url(hyperlink.uri().to_string()),
        characters: start..end,
    })
}

/// The `http` or `https` URL in the text that covers the character at `index`.
fn text_url_at(line: &[Character], index: usize) -> Option<Link> {
    let text: Vec<char> = line.iter().map(|character| character.c).collect();
    let characters = url_at(&text, index)?;
    let url = text[characters.clone()].iter().collect();
    Some(Link {
        target: Target::Url(url),
        characters,
    })
}

/// The path in the text that covers the character at `index`: the characters around it up to
/// a separator, without the periods, question and exclamation marks that end a sentence.
fn path_at(line: &[Character], index: usize, places: &Places) -> Option<Link> {
    if !is_path_character(line.get(index)?) {
        return None;
    }
    let start = line[..index]
        .iter()
        .rposition(|character| !is_path_character(character))
        .map_or(0, |before| before + 1);
    let end = line[index..]
        .iter()
        .position(|character| !is_path_character(character))
        .map_or(line.len(), |length| index + length);
    let written: String = line[start..end]
        .iter()
        .map(|character| character.c)
        .collect();
    let written = written.trim_end_matches(['.', '?', '!']);
    let characters = start..start + written.chars().count();
    if !characters.contains(&index) {
        return None;
    }
    Some(Link {
        target: Target::File(resolved(written, places)?),
        characters,
    })
}

/// The absolute path that `written` names: as it is when it starts with `/`, in the home folder
/// when it starts with `~/`, and in the terminal's folder otherwise.
fn resolved(written: &str, places: &Places) -> Option<PathBuf> {
    if written.starts_with('/') {
        Some(PathBuf::from(written))
    } else if let Some(in_home) = written.strip_prefix("~/") {
        Some(places.home.join(in_home))
    } else {
        places.folder.map(|folder| folder.join(written))
    }
}

/// Whether `character` can be part of a path in the text. White space, control characters,
/// quotes, brackets, a comma, a semicolon and a colon end a path, and so do the characters of
/// an OSC 8 hyperlink. A colon ends it so that the line and column after a path, as in
/// `src/grid.rs:42:7`, are not part of it.
fn is_path_character(character: &Character) -> bool {
    let c = character.c;
    character.hyperlink.is_none()
        && !c.is_whitespace()
        && !c.is_control()
        && !"\"'`<>()[]{}|,;:“”‘’".contains(c)
}

/// The schemes of the URLs that the text links, in lower case.
const SCHEMES: [&str; 2] = ["http://", "https://"];

/// The URL in `text` that covers the character at `index`. A URL inside another, as in
/// `https://a.example/?next=https://b.example`, belongs to the outer one.
fn url_at(text: &[char], index: usize) -> Option<Range<usize>> {
    (0..text.len())
        .filter_map(|start| url_from(text, start))
        .find(|url| url.contains(&index))
}

/// The URL that starts at `start` of `text`, when a scheme starts there.
fn url_from(text: &[char], start: usize) -> Option<Range<usize>> {
    let scheme = SCHEMES
        .iter()
        .find(|scheme| starts_with(&text[start..], scheme))?;
    let after_scheme = start + scheme.len();
    let end = text[after_scheme..]
        .iter()
        .position(|&c| !is_url_character(c))
        .map_or(text.len(), |length| after_scheme + length);
    let end = start + without_trailing_punctuation(&text[start..end]).len();
    (end > after_scheme).then_some(start..end)
}

/// `url` without the punctuation at its end that ends a sentence around it: a period, a comma,
/// a colon, a semicolon, a question or an exclamation mark, a quote, and a closing bracket
/// that closes no bracket in the URL.
fn without_trailing_punctuation(url: &[char]) -> &[char] {
    match url.split_last() {
        Some((&last, rest)) if ".,:;!?'".contains(last) || closes_nothing(last, url) => {
            without_trailing_punctuation(rest)
        }
        _ => url,
    }
}

/// Whether `last`, the last character of `url`, is a closing bracket with more closing than
/// opening brackets of its kind in the URL.
fn closes_nothing(last: char, url: &[char]) -> bool {
    let opening = match last {
        ')' => '(',
        ']' => '[',
        _ => return false,
    };
    let count = |bracket: char| url.iter().filter(|&&c| c == bracket).count();
    count(opening) < count(last)
}

/// Whether `text` starts with `prefix`, in any case.
fn starts_with(text: &[char], prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text
            .iter()
            .zip(prefix.chars())
            .all(|(c, expected)| c.eq_ignore_ascii_case(&expected))
}

/// Whether `c` can be part of a URL in the text. White space, control characters, quotes and
/// the brackets that usually surround a URL end it, as in Alacritty.
fn is_url_character(c: char) -> bool {
    !c.is_whitespace() && !c.is_control() && !"<>\"{}|^`⟨⟩".contains(c)
}

#[cfg(test)]
mod tests;
