//! Finds the control strings that carry images in a terminal's output, which vte drops before
//! the terminal sees them (`docs/facts.md`, `alacritty_terminal`). Output arrives in reads of
//! any length, so a string can start in one read and end in a later one. This module is in the
//! pure core.

const ESCAPE: u8 = 0x1b;
/// The bell, which ends an operating system command as `ESC \\` does.
const BELL: u8 = 0x07;
/// Cancel and substitute end a control string unfinished, as vte ends it.
const CANCEL: u8 = 0x18;
const SUBSTITUTE: u8 = 0x1a;
/// The longest string the scanner keeps: the base64 of an image of the store's whole limit,
/// and its control data. A longer string carries no image.
pub(super) const LONGEST_STRING: usize = super::store::LIMIT / 3 * 4 + 4096;

/// A kind of control string, named by its introducer after `ESC`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An application program command, `ESC _ … ESC \`, which Kitty's graphics protocol uses.
    Apc,
    /// A device control string, `ESC P … ESC \`, which sixel images use.
    Dcs,
    /// An operating system command, `ESC ] … BEL` or `ESC ] … ESC \`, which iTerm2's inline
    /// files use.
    Osc,
}

impl Kind {
    /// The kind whose introducer is `byte`.
    fn introduced_by(byte: u8) -> Option<Kind> {
        match byte {
            b'_' => Some(Kind::Apc),
            b'P' => Some(Kind::Dcs),
            b']' => Some(Kind::Osc),
            _ => None,
        }
    }

    /// `ESC` and the introducer.
    pub(crate) fn introducer(self) -> &'static [u8] {
        match self {
            Kind::Apc => b"\x1b_",
            Kind::Dcs => b"\x1bP",
            Kind::Osc => b"\x1b]",
        }
    }

    /// The starts of the strings of this kind that can carry an image: `G` for Kitty's
    /// graphics protocol, `r` for the images in the state of a shell host's terminal, a
    /// parameter or the `q` of sixel, and `1337;` with `File=`, `MultipartFile=`, `FilePart=`
    /// or `FileEnd` for iTerm2's inline files. Other strings go on to vte.
    fn heads(self) -> &'static [&'static [u8]] {
        match self {
            Kind::Apc => &[b"G", b"r"],
            Kind::Dcs => &[
                b"0", b"1", b"2", b"3", b"4", b"5", b"6", b"7", b"8", b"9", b";", b"q",
            ],
            Kind::Osc => &[
                b"1337;File=",
                b"1337;MultipartFile=",
                b"1337;FilePart=",
                b"1337;FileEnd",
            ],
        }
    }

    /// The head that `start`, the first bytes of a string, can still become, or `None` when
    /// the string can't carry an image.
    fn head_of(self, start: &[u8]) -> Option<&'static [u8]> {
        self.heads().iter().copied().find(|head| {
            let length = start.len().min(head.len());
            start[..length] == head[..length]
        })
    }

    /// Whether the bell ends a string of this kind.
    fn ends_at_bell(self) -> bool {
        match self {
            Kind::Apc | Kind::Dcs => false,
            Kind::Osc => true,
        }
    }

    /// Whether `byte` ends a string of this kind: `ESC` starts its end or a new sequence, and
    /// cancel and substitute end it unfinished.
    fn ends_at(self, byte: u8) -> bool {
        matches!(byte, ESCAPE | CANCEL | SUBSTITUTE) || (byte == BELL && self.ends_at_bell())
    }
}

/// A part of the output, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    /// Bytes for vte.
    Bytes(&'a [u8]),
    /// A whole control string that can carry an image, without its introducer and its end.
    String(Kind, Vec<u8>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Text,
    /// After an `ESC` that ended the last read.
    Escape,
    /// After `ESC` and an introducer, while the string's first bytes, which the scanner holds,
    /// still match a head of `Kind::heads`.
    Introduced(Kind),
    /// Inside a string that carries images.
    Collecting(Kind),
    /// After an `ESC` inside a string, which `\` makes the string's end.
    CollectingEscape(Kind),
    /// Inside a string longer than the longest string, which is dropped.
    Discarding(Kind),
    /// After an `ESC` inside a dropped string.
    DiscardingEscape,
}

/// Splits a terminal's output into bytes for vte and the strings that carry images, keeping
/// a string that a read ends within for the next read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Scanner {
    state: State,
    /// The bytes of the string so far, its head included.
    string: Vec<u8>,
}

impl Scanner {
    /// Whether `output` goes to vte whole: no string is open from an earlier read and none
    /// that can carry an image starts in it.
    pub(crate) fn passes(&self, output: &[u8]) -> bool {
        self.state == State::Text
            && output.last() != Some(&ESCAPE)
            && !output.windows(2).enumerate().any(|(at, pair)| {
                pair[0] == ESCAPE
                    && Kind::introduced_by(pair[1])
                        .is_some_and(|kind| kind.head_of(&output[at + 2..]).is_some())
            })
    }

    /// Hands each piece of `output` to `each`, in order, and drops a string longer than
    /// `longest` bytes. An `ESC` that ends `output`, and an introducer that ends it, wait for
    /// the next read, so a piece can be bytes that an earlier read held.
    // Every byte of the output passes through here, so the scanner keeps its state and buffer
    // from read to read.
    pub(crate) fn scan<'a>(
        &mut self,
        output: &'a [u8],
        longest: usize,
        mut each: impl FnMut(Piece<'a>),
    ) {
        let mut at = 0;
        while at < output.len() {
            at = self.step(output, at, longest, &mut each);
        }
    }

    /// Takes the next piece from `output[at..]`, and returns where the rest starts.
    fn step<'a>(
        &mut self,
        output: &'a [u8],
        at: usize,
        longest: usize,
        each: &mut impl FnMut(Piece<'a>),
    ) -> usize {
        let rest = &output[at..];
        match self.state {
            State::Text => {
                let Some(escape) = rest.iter().position(|&byte| byte == ESCAPE) else {
                    each(Piece::Bytes(rest));
                    return output.len();
                };
                match rest.get(escape + 1) {
                    None => {
                        emit(each, &rest[..escape]);
                        self.state = State::Escape;
                        output.len()
                    }
                    Some(&next) => {
                        if let Some(kind) = Kind::introduced_by(next) {
                            emit(each, &rest[..escape]);
                            self.state = State::Introduced(kind);
                            at + escape + 2
                        } else {
                            // The bytes up to the next `ESC` go out with the ones after it.
                            let end = rest[escape + 1..]
                                .iter()
                                .position(|&byte| byte == ESCAPE)
                                .map_or(rest.len(), |next| escape + 1 + next);
                            each(Piece::Bytes(&rest[..end]));
                            at + end
                        }
                    }
                }
            }
            State::Escape => {
                if let Some(kind) = Kind::introduced_by(rest[0]) {
                    self.state = State::Introduced(kind);
                    at + 1
                } else {
                    each(Piece::Bytes(b"\x1b"));
                    self.state = State::Text;
                    at
                }
            }
            State::Introduced(kind) => {
                self.string.push(rest[0]);
                match kind.head_of(&self.string) {
                    Some(head) if head.len() == self.string.len() => {
                        self.state = State::Collecting(kind);
                        at + 1
                    }
                    Some(_) => at + 1,
                    None => {
                        // The bytes held before this one are the start of a head, which gives
                        // them back to vte from the head's own bytes.
                        self.string.pop();
                        let matched = self.string.len();
                        let start = kind.head_of(&self.string).unwrap_or_default();
                        each(Piece::Bytes(kind.introducer()));
                        emit(each, &start[..matched.min(start.len())]);
                        self.string.clear();
                        self.state = State::Text;
                        at
                    }
                }
            }
            State::Collecting(kind) => {
                let end = rest.iter().position(|&byte| kind.ends_at(byte));
                let taken = &rest[..end.unwrap_or(rest.len())];
                if self.string.len() + taken.len() > longest {
                    self.string = Vec::new();
                    self.state = State::Discarding(kind);
                    return at;
                }
                self.string.extend_from_slice(taken);
                match end.map(|end| (end, rest[end])) {
                    None => output.len(),
                    Some((end, ESCAPE)) => {
                        self.state = State::CollectingEscape(kind);
                        at + end + 1
                    }
                    Some((end, BELL)) => {
                        each(Piece::String(kind, std::mem::take(&mut self.string)));
                        self.state = State::Text;
                        at + end + 1
                    }
                    // vte runs the cancel or the substitute after it drops the string.
                    Some((end, _)) => {
                        self.string.clear();
                        self.state = State::Text;
                        at + end
                    }
                }
            }
            State::CollectingEscape(kind) => {
                if rest[0] == b'\\' {
                    each(Piece::String(kind, std::mem::take(&mut self.string)));
                    self.state = State::Text;
                    at + 1
                } else {
                    // The `ESC` ends the string unfinished and starts a sequence of its own.
                    self.string.clear();
                    self.state = State::Escape;
                    at
                }
            }
            State::Discarding(kind) => match rest.iter().position(|&byte| kind.ends_at(byte)) {
                None => output.len(),
                Some(end) if rest[end] == ESCAPE => {
                    self.state = State::DiscardingEscape;
                    at + end + 1
                }
                Some(end) if rest[end] == BELL => {
                    self.state = State::Text;
                    at + end + 1
                }
                Some(end) => {
                    self.state = State::Text;
                    at + end
                }
            },
            State::DiscardingEscape => {
                if rest[0] == b'\\' {
                    self.state = State::Text;
                    at + 1
                } else {
                    self.state = State::Escape;
                    at
                }
            }
        }
    }
}

/// Hands `bytes` to `each` unless there are none.
fn emit<'a>(each: &mut impl FnMut(Piece<'a>), bytes: &'a [u8]) {
    if !bytes.is_empty() {
        each(Piece::Bytes(bytes));
    }
}

#[cfg(test)]
mod tests;
