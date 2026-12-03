//! Shell integration (ADR 0005): the folders that a shell's prompt prints in OSC 7 and OSC
//! 9;9 sequences. This module is in the pure core.

use std::path::PathBuf;

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
/// The longest OSC sequence the scanner keeps. A percent-encoded path of `PATH_MAX` (4096
/// bytes on Linux) fits, and a longer sequence reports no folder.
const LONGEST_SEQUENCE: usize = 16 * 1024;

#[cfg(any(windows, test))]
mod start;

#[cfg(windows)]
pub(crate) use start::Integration;

/// Finds the folders that shell integration prints in a terminal's output, which arrives in
/// reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FolderScanner {
    state: State,
    /// The bytes of the OSC sequence so far, between `ESC ]` and its end.
    sequence: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Text,
    /// After an `ESC` in text.
    Escape,
    /// Inside an OSC sequence.
    Sequence,
    /// After an `ESC` inside an OSC sequence, which `\` makes the sequence's end.
    SequenceEscape,
}

impl FolderScanner {
    /// The last folder that `output` reports, or `None` when it reports none.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<PathBuf> {
        output
            .iter()
            .fold(None, |last, &byte| self.step(byte).or(last))
    }

    fn step(&mut self, byte: u8) -> Option<PathBuf> {
        let (state, folder) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape, b'\\') => {
                (State::Text, folder(&self.sequence))
            }
            (State::Sequence, ESCAPE) => (State::SequenceEscape, None),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => (State::Text, None),
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, None)
            }
            (State::Escape | State::SequenceEscape, b']') => {
                self.sequence.clear();
                (State::Sequence, None)
            }
            (State::Text | State::Escape | State::SequenceEscape, ESCAPE) => (State::Escape, None),
            (State::Text | State::Escape | State::SequenceEscape, _) => (State::Text, None),
        };
        self.state = state;
        folder
    }
}

/// The folder of a complete OSC sequence, without its `ESC ]` and its end.
fn folder(sequence: &[u8]) -> Option<PathBuf> {
    let path = match sequence {
        [b'7', b';', url @ ..] => file_url_path(url)?,
        [b'9', b';', b'9', b';', path @ ..] => windows_path(path)?,
        _ => return None,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The percent-decoded path of a `file://host/path` URL. A Windows path comes as
/// `/C:/Users`, and the drive goes first.
fn file_url_path(url: &[u8]) -> Option<String> {
    let after_scheme = url.strip_prefix(b"file://")?;
    let path_start = after_scheme.iter().position(|&byte| byte == b'/')?;
    let path = &after_scheme[path_start..];
    let path = match path {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
        _ => path,
    };
    String::from_utf8(percent_decoded(path)).ok()
}

/// The path of an OSC 9;9 sequence, which Windows Terminal's documentation writes in quotes.
fn windows_path(path: &[u8]) -> Option<String> {
    let unquoted = path
        .strip_prefix(b"\"")
        .and_then(|path| path.strip_suffix(b"\""))
        .unwrap_or(path);
    String::from_utf8(unquoted.to_vec()).ok()
}

/// `text` with each `%` and two hex digits replaced by the byte they name. A `%` without two
/// hex digits after it stays as it is. The URL of a link in Markdown is decoded with it too.
pub(crate) fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let mut rest = text;
    std::iter::from_fn(|| {
        let (&first, after) = rest.split_first()?;
        let escaped = match (first, after) {
            (b'%', [high, low, ..]) => hex_value(*high).zip(hex_value(*low)),
            _ => None,
        };
        let (byte, next) =
            escaped.map_or((first, after), |(high, low)| (high * 16 + low, &after[2..]));
        rest = next;
        Some(byte)
    })
    .collect()
}

fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit).to_digit(16).map(|value| value as u8)
}

#[cfg(test)]
mod tests;
