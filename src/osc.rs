//! The OSC sequences in a terminal's output, for the scanners of the folder reports of shell
//! integration and of the notification sequences, which alacritty's parser ignores. This
//! module is in the pure core.

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;

/// The most bytes of an OSC sequence that the scanner keeps. A percent-encoded path of
/// `PATH_MAX` (4096 bytes on Linux) fits, and so do a notification's title and body at their
/// limits.
const LONGEST_SEQUENCE: usize = 16 * 1024;

/// Finds the OSC sequences in a terminal's output, which arrives in reads of any length.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sequences {
    state: State,
    /// The bytes of the OSC sequence so far, between `ESC ]` and its end, up to
    /// `LONGEST_SEQUENCE`.
    sequence: Vec<u8>,
    /// Whether the sequence so far had more bytes than `sequence` keeps.
    cut: bool,
}

/// A complete OSC sequence, without its `ESC ]` and its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sequence<'a> {
    /// The sequence with all its bytes.
    Whole(&'a [u8]),
    /// The first `LONGEST_SEQUENCE` bytes of a longer sequence.
    Cut(&'a [u8]),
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

impl Sequences {
    /// Takes the next byte of output. Returns the OSC sequence that the byte ends, which BEL
    /// or `ESC \` does.
    // Every byte of a terminal's output passes through here, so the buffer stays from read to
    // read and never grows past `LONGEST_SEQUENCE`.
    pub(crate) fn step(&mut self, byte: u8) -> Option<Sequence<'_>> {
        let (state, ended) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape, b'\\') => (State::Text, true),
            (State::Sequence, ESCAPE) => (State::SequenceEscape, false),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => {
                self.cut = true;
                (State::Sequence, false)
            }
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, false)
            }
            (State::Escape | State::SequenceEscape, b']') => {
                self.sequence.clear();
                self.cut = false;
                (State::Sequence, false)
            }
            (State::Text | State::Escape | State::SequenceEscape, ESCAPE) => (State::Escape, false),
            (State::Text | State::Escape | State::SequenceEscape, _) => (State::Text, false),
        };
        self.state = state;
        if !ended {
            return None;
        }
        let sequence = self.sequence.as_slice();
        Some(if self.cut {
            Sequence::Cut(sequence)
        } else {
            Sequence::Whole(sequence)
        })
    }
}

#[cfg(test)]
mod tests;
