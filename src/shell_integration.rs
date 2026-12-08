//! Shell integration (ADR 0005): the folders that a shell's prompt prints in OSC 7 and OSC
//! 9;9 sequences, and the notifications that a program sends in OSC 9, OSC 777 and OSC 99
//! (`docs/design.md`, Notifications). This module is in the pure core.

#[cfg(any(windows, test))]
use std::path::PathBuf;

#[cfg(any(windows, test))]
use crate::percent_decoding::percent_decoded;
use crate::status::{PROGRAM_TITLE_LENGTH, program_text};

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
/// The longest OSC sequence the scanner keeps. A percent-encoded path of `PATH_MAX` (4096
/// bytes on Linux) fits, and a longer sequence reports no folder.
const LONGEST_SEQUENCE: usize = 16 * 1024;

#[cfg(any(windows, test))]
mod start;

#[cfg(windows)]
pub(crate) use start::Integration;

/// The most characters of a notification's body that the app keeps.
const NOTIFICATION_BODY_LENGTH: usize = 1000;
/// The most OSC 99 notifications that wait for more parts at once. A program sends one at a
/// time, and one that never sends the last part can't make the list grow without end.
const MOST_WAITING_NOTIFICATIONS: usize = 16;

// Only Windows reads a shell's folder from its output, and the tests of the reports run on
// every platform.
#[cfg(any(windows, test))]
/// Finds the folders that shell integration prints in a terminal's output, which arrives in
/// reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FolderScanner {
    sequences: Sequences,
}

/// Finds the notifications that programs send in a terminal's output, which arrives in reads
/// of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NotificationScanner {
    sequences: Sequences,
    waiting: Waiting,
}

/// The text of a notification that a program sent. A part the program left empty is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) title: String,
    pub(crate) body: String,
}

/// Finds the OSC sequences in a terminal's output, which arrives in reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sequences {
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

#[cfg(any(windows, test))]
impl FolderScanner {
    /// The last folder that `output` reports, or `None` when it reports none.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<PathBuf> {
        output.iter().fold(None, |last, &byte| {
            self.sequences.step(byte).and_then(folder).or(last)
        })
    }
}

impl NotificationScanner {
    /// The first notification that `output` finishes, or `None` when it finishes none. A
    /// terminal posts one notification per attention mark, so a later one in the same output
    /// would post nothing.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // and the waiting OSC 99 parts from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<Message> {
        let NotificationScanner { sequences, waiting } = self;
        output.iter().fold(None, |first, &byte| {
            let finished = sequences
                .step(byte)
                .and_then(|sequence| notification(sequence, waiting));
            first.or(finished)
        })
    }
}

impl Message {
    /// The message from `title` and `body` as a program sent them.
    fn new(title: &[u8], body: &[u8]) -> Message {
        Message::default()
            .with_part(Field::Title, title)
            .with_part(Field::Body, body)
    }

    /// The message with `text` added to the end of `field`.
    #[must_use]
    fn with_part(self, field: Field, text: &[u8]) -> Message {
        let joined = |before: &str, length| {
            program_text(
                &format!("{before}{}", String::from_utf8_lossy(text)),
                length,
            )
        };
        match field {
            Field::Title => Message {
                title: joined(&self.title, PROGRAM_TITLE_LENGTH),
                ..self
            },
            Field::Body => Message {
                body: joined(&self.body, NOTIFICATION_BODY_LENGTH),
                ..self
            },
        }
    }

    /// The message that a notification shows: an empty title becomes the terminal's title,
    /// and an empty body the terminal's folder as the toolbar shows it, which a bell's
    /// notification shows too.
    #[must_use]
    pub(crate) fn or_terminal(self, title: &str, folder: &str) -> Message {
        let or = |text: String, fallback: &str| {
            if text.is_empty() {
                fallback.to_string()
            } else {
                text
            }
        };
        Message {
            title: or(self.title, title),
            body: or(self.body, folder),
        }
    }

    fn is_empty(&self) -> bool {
        self.title.is_empty() && self.body.is_empty()
    }
}

impl Sequences {
    /// Takes the next byte of output. Returns the OSC sequence that the byte ends, without its
    /// `ESC ]` and its end, which is BEL or `ESC \`.
    fn step(&mut self, byte: u8) -> Option<&[u8]> {
        let (state, ended) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape, b'\\') => (State::Text, true),
            (State::Sequence, ESCAPE) => (State::SequenceEscape, false),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => (State::Text, false),
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, false)
            }
            (State::Escape | State::SequenceEscape, b']') => {
                self.sequence.clear();
                (State::Sequence, false)
            }
            (State::Text | State::Escape | State::SequenceEscape, ESCAPE) => (State::Escape, false),
            (State::Text | State::Escape | State::SequenceEscape, _) => (State::Text, false),
        };
        self.state = state;
        ended.then_some(self.sequence.as_slice())
    }
}

/// A part of a notification's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Title,
    Body,
}

/// The OSC 99 notifications whose parts wait for more, by their `i=` id.
#[derive(Clone, Debug, Default, PartialEq)]
struct Waiting(Vec<(Vec<u8>, Message)>);

impl Waiting {
    /// Takes the OSC 99 part with `metadata` and `payload`. Returns the notification that it
    /// finishes, or `None` while its parts wait for more or when none of them had text.
    // A step of the scanner's hot path, so the parts wait in place.
    fn part(&mut self, metadata: &[u8], payload: &[u8]) -> Option<Message> {
        let part = Part::of(metadata);
        let index = self.0.iter().position(|(id, _)| id == part.id);
        let before = index.map_or_default(|index| self.0.remove(index).1);
        let message = match part.field {
            Some(field) => before.with_part(field, payload),
            None => before,
        };
        if part.done {
            return (!message.is_empty()).then_some(message);
        }
        if self.0.len() == MOST_WAITING_NOTIFICATIONS {
            self.0.remove(0);
        }
        self.0.push((part.id.to_vec(), message));
        None
    }
}

/// The metadata of an OSC 99 part, which Kitty's protocol writes as `key=value` pairs between
/// colons.
struct Part<'a> {
    /// The `i=` id that joins the parts of one notification.
    id: &'a [u8],
    /// Whether the notification posts with this part, which `d=0` says it doesn't.
    done: bool,
    /// The part of the text that the payload adds to, or `None` when it adds nothing: a
    /// payload that isn't the title or the body, or one in base64 (`e=1`).
    field: Option<Field>,
}

impl Part<'_> {
    fn of(metadata: &[u8]) -> Part<'_> {
        let start = Part {
            id: b"",
            done: true,
            field: Some(Field::Title),
        };
        metadata
            .split(|&byte| byte == b':')
            .filter_map(|pair| split_once(pair, b'='))
            .fold(start, |part, (key, value)| match key {
                b"i" => Part { id: value, ..part },
                b"d" => Part {
                    done: value != b"0",
                    ..part
                },
                b"p" => Part {
                    field: match value {
                        b"title" => Some(Field::Title),
                        b"body" => Some(Field::Body),
                        _ => None,
                    },
                    ..part
                },
                b"e" if value == b"1" => Part {
                    field: None,
                    ..part
                },
                _ => part,
            })
    }
}

/// The notification that a complete OSC sequence finishes, without its `ESC ]` and its end.
// A step of the scanner's hot path, so the waiting OSC 99 parts change in place.
fn notification(sequence: &[u8], waiting: &mut Waiting) -> Option<Message> {
    match sequence {
        [b'9', b';', text @ ..] if !is_conemu_command(text) => Some(Message::new(b"", text)),
        [b'7', b'7', b'7', b';', rest @ ..] => {
            let text = rest.strip_prefix(b"notify;")?;
            let (title, body) = split_once(text, b';').unwrap_or((text, b""));
            Some(Message::new(title, body))
        }
        [b'9', b'9', b';', rest @ ..] => {
            let (metadata, payload) = split_once(rest, b';').unwrap_or((rest, b""));
            waiting.part(metadata, payload)
        }
        _ => None,
    }
}

/// Whether the text of an OSC 9 sequence starts with a number and a semicolon, which makes it
/// a terminal command, such as `9;4` (progress) or `9;9` (the folder), and no notification.
fn is_conemu_command(text: &[u8]) -> bool {
    let digits = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    digits > 0 && text.get(digits) == Some(&b';')
}

/// `bytes` before and after the first `separator`, or `None` when it has none.
fn split_once(bytes: &[u8], separator: u8) -> Option<(&[u8], &[u8])> {
    let index = bytes.iter().position(|&byte| byte == separator)?;
    Some((&bytes[..index], &bytes[index + 1..]))
}

/// The folder of a complete OSC sequence, without its `ESC ]` and its end.
#[cfg(any(windows, test))]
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
#[cfg(any(windows, test))]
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
#[cfg(any(windows, test))]
fn windows_path(path: &[u8]) -> Option<String> {
    let unquoted = path
        .strip_prefix(b"\"")
        .and_then(|path| path.strip_suffix(b"\""))
        .unwrap_or(path);
    String::from_utf8(unquoted.to_vec()).ok()
}

#[cfg(test)]
mod tests;
