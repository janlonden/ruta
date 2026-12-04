//! The output that the shell host keeps of one shell: the last 4 MiB of its raw bytes, and how
//! many of them the connected window received. This module is in the pure core.

use std::collections::VecDeque;

/// How many bytes of a shell's output the shell host keeps (`docs/design.md`, Windows and
/// quitting).
const LIMIT: usize = 4 * 1024 * 1024;

const ESC: u8 = 0x1b;

/// Whether a window received the bytes of a push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// The shell host sent them to the connected window.
    Sent,
    /// No window was connected, so only the buffer has them.
    Kept,
}

/// The kept bytes of a shell for a window that connects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Replay {
    /// The kept bytes, oldest first.
    pub(crate) bytes: Vec<u8>,
    /// Where the bytes that no window received start in `bytes`.
    pub(crate) unreceived: usize,
}

/// The kept output of one shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Output {
    kept: VecDeque<u8>,
    limit: usize,
    /// The bytes the shell has written since it started.
    written: u64,
    /// The bytes of `written` that a window received.
    received: u64,
    /// Where the newest line feed and the newest ESC are, counted from the shell's first byte.
    /// A trim that finds them before the bytes it must drop skips the search for one, which
    /// would read the whole buffer on every push of output that has none, such as Claude
    /// Code's.
    last_line_feed: Option<u64>,
    last_escape: Option<u64>,
}

impl Default for Output {
    /// No output yet, with the 4 MiB limit.
    fn default() -> Output {
        Output::with_limit(LIMIT)
    }
}

impl Output {
    fn with_limit(limit: usize) -> Output {
        Output {
            kept: VecDeque::new(),
            limit,
            written: 0,
            received: 0,
            last_line_feed: None,
            last_escape: None,
        }
    }

    /// The output after the shell wrote `bytes`, trimmed to the limit. The trim drops up to
    /// the first line feed it can, else up to the first ESC that isn't followed by `\`, else
    /// up to the first whole character, so the kept bytes start on a line, a sequence or a
    /// character (`docs/design.md`, Windows and quitting).
    // Every byte that a shell writes passes through here, so the buffer changes in place.
    #[must_use]
    pub(crate) fn push(mut self, bytes: &[u8], delivery: Delivery) -> Output {
        let offset = self.written;
        let last = |byte: u8| {
            bytes
                .iter()
                .rposition(|&each| each == byte)
                .map(|index| offset + index as u64)
        };
        self.last_line_feed = last(b'\n').or(self.last_line_feed);
        self.last_escape = last(ESC).or(self.last_escape);
        self.kept.extend(bytes);
        self.written += bytes.len() as u64;
        if delivery == Delivery::Sent {
            self.received = self.written;
        }
        let excess = self.kept.len().saturating_sub(self.limit);
        if excess > 0 {
            let cut = self.cut(excess);
            self.kept.drain(..cut);
        }
        self
    }

    /// How many of the oldest bytes a trim drops when it must drop at least `excess`.
    fn cut(&self, excess: usize) -> usize {
        let start = self.written - self.kept.len() as u64;
        let holds =
            |last: Option<u64>, from: usize| last.is_some_and(|at| at >= start + from as u64);
        let after_line_feed = holds(self.last_line_feed, excess - 1)
            .then(|| {
                self.kept
                    .range(excess - 1..)
                    .position(|&byte| byte == b'\n')
                    .map(|index| excess + index)
            })
            .flatten();
        let before_escape = || {
            holds(self.last_escape, excess)
                .then(|| {
                    (excess..self.kept.len().saturating_sub(1))
                        .find(|&index| self.kept[index] == ESC && self.kept[index + 1] != b'\\')
                })
                .flatten()
        };
        // A byte from 0x80 to 0xBF continues a UTF-8 character.
        let character = || {
            (excess..self.kept.len())
                .find(|&index| !(0x80..=0xbf).contains(&self.kept[index]))
                .unwrap_or(self.kept.len())
        };
        after_line_feed
            .or_else(before_escape)
            .unwrap_or_else(character)
    }

    /// The kept bytes and where the unreceived ones start, and the output with all of them
    /// counted as received.
    #[must_use]
    pub(crate) fn replay(self) -> (Output, Replay) {
        let unreceived_count = (self.written - self.received) as usize;
        let replay = Replay {
            bytes: self.kept.iter().copied().collect(),
            unreceived: self.kept.len().saturating_sub(unreceived_count),
        };
        let output = Output {
            received: self.written,
            ..self
        };
        (output, replay)
    }

    /// The bytes of the shell's output that a window received.
    #[cfg(test)]
    fn received(&self) -> u64 {
        self.received
    }

    #[cfg(test)]
    fn kept(&self) -> Vec<u8> {
        self.kept.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests;
