//! Finds the link at a character cell of a terminal's line: an OSC 8 hyperlink that a program
//! printed, or an `http` or `https` URL in the text (`docs/design.md`, Mouse). This module is in
//! the pure core, so the view hands it the characters of the line and maps the result back to
//! character cells.

use std::ops::Range;

use alacritty_terminal::term::cell::Hyperlink;

use crate::command::Platform;
use crate::keys::Modifiers;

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
/// several lines of the screen.
#[must_use]
pub(crate) fn at(line: &[Character], index: usize) -> Option<Link> {
    hyperlink_at(line, index).or_else(|| text_url_at(line, index))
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
