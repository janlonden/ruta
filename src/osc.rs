//! The OSC sequences in a terminal's output, which the output reader frames once for the
//! folder reports and the OSC 133 marks of shell integration and for the notification
//! sequences, which alacritty's parser ignores. This module is in the pure core.

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;

/// The most bytes of an OSC sequence that the scanner keeps. A percent-encoded path of
/// `PATH_MAX` (4096 bytes on Linux) fits, and so do a notification's title and body at their
/// limits.
const LONGEST_SEQUENCE: usize = 16 * 1024;

/// Finds the OSC sequences of some numbers in a terminal's output, which arrives in reads of
/// any length.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sequences {
    /// The numbers of the sequences that the scanner returns, such as `b"9"`.
    numbers: Vec<&'static [u8]>,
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
    /// Inside an OSC sequence, in the digits of its number.
    Number,
    /// Inside an OSC sequence of a kept number, after the `;` that ends the number.
    Sequence,
    /// Inside an OSC sequence of another number, or of none, until its end.
    Skipped,
    /// After an `ESC` inside an OSC sequence, which `\` makes the sequence's end. `kept` says
    /// whether the scanner returns the sequence.
    SequenceEscape { kept: bool },
}

impl Sequences {
    /// A scanner that returns the sequences of `numbers` and drops the others.
    pub(crate) fn keeping(numbers: &[&'static [u8]]) -> Sequences {
        Sequences {
            numbers: numbers.to_vec(),
            state: State::default(),
            sequence: Vec::new(),
            cut: false,
        }
    }

    /// Takes bytes from `output` up to the end of the next OSC sequence of a kept number,
    /// which BEL or `ESC \` ends, and returns that sequence. Returns `None` once it took every
    /// byte of `output`, and a later output then goes on with a sequence that hasn't ended.
    // Every byte of a terminal's output passes through here, so the buffer stays from read to
    // read and never grows past `LONGEST_SEQUENCE`. Both roles of the output reader run this
    // one loop, because the compiler inlines `step` only while it has one caller. With `step`
    // as a call for each byte, the `cat` of 100 MB in `docs/performance.md` took 17 % longer.
    pub(crate) fn next_in(&mut self, output: &mut std::slice::Iter<u8>) -> Option<Sequence<'_>> {
        output.any(|&byte| self.step(byte)).then(|| {
            let sequence = self.sequence.as_slice();
            if self.cut {
                Sequence::Cut(sequence)
            } else {
                Sequence::Whole(sequence)
            }
        })
    }

    /// Takes the next byte of output, and says whether it ends a sequence of a kept number. A
    /// sequence of another number, such as an OSC 1337 image of megabytes, is dropped at the
    /// first byte that no kept number has there, and none of its bytes is copied.
    fn step(&mut self, byte: u8) -> bool {
        let (state, ended) = match (self.state, byte) {
            (State::Sequence, BELL) | (State::SequenceEscape { kept: true }, b'\\') => {
                (State::Text, true)
            }
            (State::Number | State::Skipped, BELL)
            | (State::SequenceEscape { kept: false }, b'\\') => (State::Text, false),
            (State::Sequence, ESCAPE) => (State::SequenceEscape { kept: true }, false),
            (State::Number | State::Skipped, ESCAPE) => {
                (State::SequenceEscape { kept: false }, false)
            }
            (State::Number, b';') if self.numbers.contains(&self.sequence.as_slice()) => {
                self.sequence.push(byte);
                (State::Sequence, false)
            }
            (State::Number, _) if self.continues_a_number(byte) => {
                self.sequence.push(byte);
                (State::Number, false)
            }
            (State::Number | State::Skipped, _) => (State::Skipped, false),
            (State::Sequence, _) if self.sequence.len() == LONGEST_SEQUENCE => {
                self.cut = true;
                (State::Sequence, false)
            }
            (State::Sequence, _) => {
                self.sequence.push(byte);
                (State::Sequence, false)
            }
            (State::Escape | State::SequenceEscape { .. }, b']') => {
                self.sequence.clear();
                self.cut = false;
                (State::Number, false)
            }
            (State::Text | State::Escape | State::SequenceEscape { .. }, ESCAPE) => {
                (State::Escape, false)
            }
            (State::Text | State::Escape | State::SequenceEscape { .. }, _) => (State::Text, false),
        };
        self.state = state;
        ended
    }

    /// Whether a kept number goes on with `byte` after the digits read so far.
    fn continues_a_number(&self, byte: u8) -> bool {
        let read = self.sequence.as_slice();
        self.numbers
            .iter()
            .any(|number| number.starts_with(read) && number.get(read.len()) == Some(&byte))
    }
}

#[cfg(test)]
mod tests;
