//! The notifications that a program sends in OSC 9, OSC 777 and OSC 99 (`docs/design.md`,
//! Notifications). This module is in the pure core.

use crate::osc::{Sequence, Sequences};
use crate::status::{PROGRAM_TITLE_LENGTH, program_text};

/// The most characters of a notification's body that the app keeps.
const NOTIFICATION_BODY_LENGTH: usize = 1000;
/// The most OSC 99 notifications that wait for more parts at once. A program sends one at a
/// time, and one that never sends the last part can't make the list grow without end.
const MOST_WAITING_NOTIFICATIONS: usize = 16;

/// Finds the notifications that programs send in a terminal's output, which arrives in reads
/// of any length, and keeps `T` of each one's text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NotificationScanner<T = NotificationText> {
    sequences: Sequences,
    waiting: Waiting<T>,
}

impl<T> Default for NotificationScanner<T> {
    fn default() -> NotificationScanner<T> {
        NotificationScanner {
            sequences: Sequences::keeping(&[b"9", b"777", b"99"]),
            waiting: Waiting::default(),
        }
    }
}

/// What a `NotificationScanner` keeps of a notification's text.
pub(crate) trait KeptText: Default {
    /// The kept text with `text`, as a program sent it, added to the end of `field`.
    #[must_use]
    fn with_part(self, field: Field, text: &[u8]) -> Self;

    /// Whether the text has no character, which makes an OSC 99 notification post nothing.
    fn is_empty(&self) -> bool;
}

/// The title and the body of a notification that a program sent. A part the program left
/// empty is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NotificationText {
    pub(crate) title: String,
    pub(crate) body: String,
}

/// Whether a notification has any text, which is all the shell host keeps: it posts nothing,
/// and a notification in output that no window received sets the attention mark when a
/// window connects (`docs/design.md`, Notifications).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnyText(bool);

impl<T: KeptText> NotificationScanner<T> {
    /// The first notification that `output` finishes, or `None` when it finishes none. A
    /// terminal posts one notification per attention mark, so a later one in the same output
    /// would post nothing.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // and the waiting OSC 99 parts from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<T> {
        let NotificationScanner { sequences, waiting } = self;
        output.iter().fold(None, |first, &byte| {
            let finished = sequences
                .step(byte)
                .and_then(|sequence| notification(sequence, waiting));
            first.or(finished)
        })
    }
}

impl KeptText for NotificationText {
    fn with_part(self, field: Field, text: &[u8]) -> NotificationText {
        let joined = |before: &str, length| {
            program_text(
                &format!("{before}{}", String::from_utf8_lossy(text)),
                length,
            )
        };
        match field {
            Field::Title => NotificationText {
                title: joined(&self.title, PROGRAM_TITLE_LENGTH),
                ..self
            },
            Field::Body => NotificationText {
                body: joined(&self.body, NOTIFICATION_BODY_LENGTH),
                ..self
            },
        }
    }

    fn is_empty(&self) -> bool {
        self.title.is_empty() && self.body.is_empty()
    }
}

impl KeptText for AnyText {
    /// `program_text` drops the control characters, so a part of only those adds nothing. An
    /// invalid byte adds the replacement character, as it does to a `NotificationText`.
    // A step of the shell host's hot path, so the part's characters are read in place.
    fn with_part(self, _field: Field, text: &[u8]) -> AnyText {
        AnyText(
            self.0
                || text.utf8_chunks().any(|chunk| {
                    !chunk.invalid().is_empty()
                        || chunk
                            .valid()
                            .chars()
                            .any(|character| !character.is_control())
                }),
        )
    }

    fn is_empty(&self) -> bool {
        !self.0
    }
}

impl NotificationText {
    /// The text that a notification shows: an empty title becomes the terminal's title, and
    /// an empty body the terminal's folder as the toolbar shows it, which a bell's
    /// notification shows too.
    #[must_use]
    pub(crate) fn or_terminal(self, title: &str, folder: &str) -> NotificationText {
        let or = |text: String, fallback: &str| {
            if text.is_empty() {
                fallback.to_string()
            } else {
                text
            }
        };
        NotificationText {
            title: or(self.title, title),
            body: or(self.body, folder),
        }
    }
}

/// The kept text of `title` and `body` as a program sent them.
fn kept<T: KeptText>(title: &[u8], body: &[u8]) -> T {
    T::default()
        .with_part(Field::Title, title)
        .with_part(Field::Body, body)
}

/// A part of a notification's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Title,
    Body,
}

/// The OSC 99 notifications whose parts wait for more, by their `i=` id.
#[derive(Clone, Debug, PartialEq)]
struct Waiting<T>(Vec<(Vec<u8>, T)>);

// A derived `Default` would ask for `T: Default`, which an empty list doesn't need.
impl<T> Default for Waiting<T> {
    fn default() -> Waiting<T> {
        Waiting(Vec::new())
    }
}

impl<T: KeptText> Waiting<T> {
    /// Takes the OSC 99 part with `metadata` and `payload`. Returns the notification that it
    /// finishes, or `None` while its parts wait for more or when none of them had text.
    // A step of the scanner's hot path, so the parts wait in place.
    fn part(&mut self, metadata: &[u8], payload: &[u8]) -> Option<T> {
        let part = Part::of(metadata);
        let index = self.0.iter().position(|(id, _)| id == part.id);
        let before = index.map_or_default(|index| self.0.remove(index).1);
        let text = match part.field {
            Some(field) => before.with_part(field, payload),
            None => before,
        };
        if part.done {
            return (!text.is_empty()).then_some(text);
        }
        if self.0.len() == MOST_WAITING_NOTIFICATIONS {
            self.0.remove(0);
        }
        self.0.push((part.id.to_vec(), text));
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

/// The notification that a complete OSC sequence finishes. A cut sequence still posts, because
/// its first bytes hold the title and the body up to their limits, unless control characters
/// or a title far over its limit fill them.
// A step of the scanner's hot path, so the waiting OSC 99 parts change in place.
fn notification<T: KeptText>(sequence: Sequence, waiting: &mut Waiting<T>) -> Option<T> {
    let (Sequence::Whole(sequence) | Sequence::Cut(sequence)) = sequence;
    match sequence {
        [b'9', b';', text @ ..] if !is_conemu_command(text) => Some(kept(b"", text)),
        [b'7', b'7', b'7', b';', rest @ ..] => {
            let text = rest.strip_prefix(b"notify;")?;
            let (title, body) = split_once(text, b';').unwrap_or((text, b""));
            Some(kept(title, body))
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

#[cfg(test)]
mod tests;
