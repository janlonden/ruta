//! The generator of the tests of many generated inputs: a small xorshift generator with a fixed
//! seed, and the near-valid changes that turn a valid sequence of a program's output into one
//! that a parser must survive. It needs no extra crate, and every run repeats the same inputs.

/// A small xorshift generator, so a randomized test needs no extra crate and every run repeats
/// the same cases.
pub(crate) struct Random(pub(crate) u64);

impl Random {
    /// A number from 0 up to but not including `n`.
    pub(crate) fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    /// One of `items`, or `None` when there are none.
    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        if items.is_empty() {
            None
        } else {
            Some(items[self.below(items.len())])
        }
    }

    /// True once in `n` times.
    pub(crate) fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// Numbers that a field can hold past what it means: zero, the edges of the integer types, a
/// sign, and more digits than any type holds.
const OUT_OF_RANGE: &[&[u8]] = &[
    b"0",
    b"1",
    b"65535",
    b"65536",
    b"2147483647",
    b"2147483648",
    b"4294967295",
    b"4294967296",
    b"-1",
    b"-2147483649",
    b"18446744073709551616",
    b"000000000000000000000000000001",
];

/// Bytes in the wrong encoding, or that end a sequence early: invalid and cut UTF-8, the C0 and
/// C1 controls that terminals act on, and a lone `ESC`.
const WRONG_BYTES: &[&[u8]] = &[
    b"\xff",
    b"\xc3",
    b"\xe2\x82",
    b"\xed\xa0\x80",
    b"\0",
    b"\x7f",
    b"\x07",
    b"\x18",
    b"\x1a",
    b"\x1b",
    b"\x1b[",
    b"\x1b\\",
    b"\x9c",
    b"\x90",
    b"\x9d",
    b"\r\n",
];

/// The ends of a control string, and endings that leave it open or start another one.
const TERMINATORS: &[&[u8]] = &[
    b"\x07", b"\x1b\\", b"\x9c", b"\x18", b"\x1a", b"\x1b[0m", b"\x1b]", b"\x1b_", b"\x1bP", b"",
];

/// The bytes that split the fields of the sequences: OSC's `;`, the `,` of Kitty's control data,
/// the `:` of an inline file and of OSC 99, and the `=` between a key and its value.
const SEPARATORS: &[u8] = b";,:=";

/// The length of a field that is too long: past the 16 KiB that the OSC framing keeps.
const LONG: usize = 17 * 1024;

/// `valid` with one to three near-valid changes: a field cut, repeated, out of range, empty or
/// very long, bytes in the wrong encoding, or another end.
pub(crate) fn near_valid(random: &mut Random, valid: &[u8]) -> Vec<u8> {
    let changes = 1 + random.below(3);
    (0..changes).fold(valid.to_vec(), |bytes, _| changed(random, bytes))
}

/// `bytes` with one near-valid change.
fn changed(random: &mut Random, mut bytes: Vec<u8>) -> Vec<u8> {
    let at = random.below(bytes.len() + 1);
    match random.below(8) {
        0 => bytes.truncate(at),
        1 => {
            let (start, end) = field(&bytes, at);
            bytes.drain(start..end);
        }
        2 => {
            let end = (at + 1 + random.below(64)).min(bytes.len());
            let repeated = bytes[at..end].to_vec();
            bytes.splice(
                at..at,
                repeated
                    .iter()
                    .copied()
                    .cycle()
                    .take(repeated.len() * (1 + random.below(3))),
            );
        }
        3 => {
            let (start, end) = number(&bytes, at);
            let number = random.pick(OUT_OF_RANGE).unwrap_or_default();
            bytes.splice(start..end, number.iter().copied());
        }
        4 => {
            let (start, end) = field(&bytes, at);
            let byte = bytes.get(start).copied().unwrap_or(b'A');
            let length = LONG + random.below(LONG);
            bytes.splice(start..end, std::iter::repeat_n(byte, length));
        }
        5 => {
            let wrong = random.pick(WRONG_BYTES).unwrap_or_default();
            bytes.splice(at..at, wrong.iter().copied());
        }
        6 => {
            let end = terminator_start(&bytes);
            let terminator = random.pick(TERMINATORS).unwrap_or_default();
            bytes.splice(end.., terminator.iter().copied());
        }
        _ => {
            let (start, end) = field(&bytes, at);
            let separator = random.pick(SEPARATORS).unwrap_or(b';');
            bytes.splice(start..end, [separator]);
        }
    }
    bytes
}

/// The field around `at`: the bytes between the separators before and after it.
fn field(bytes: &[u8], at: usize) -> (usize, usize) {
    let is_separator = |byte: &u8| SEPARATORS.contains(byte);
    let start = bytes[..at]
        .iter()
        .rposition(is_separator)
        .map_or(0, |at| at + 1);
    let end = bytes[at..]
        .iter()
        .position(is_separator)
        .map_or(bytes.len(), |end| at + end);
    (start, end)
}

/// The run of digits at or after `at`, or the empty run at `at` when none follows.
fn number(bytes: &[u8], at: usize) -> (usize, usize) {
    let Some(start) = bytes[at..]
        .iter()
        .position(u8::is_ascii_digit)
        .map(|start| at + start)
    else {
        return (at, at);
    };
    let digits = bytes[start..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    (start, start + digits)
}

/// Where the end of the sequence in `bytes` starts: its `BEL` or its `ESC \`, or the end of
/// `bytes` when it has neither.
fn terminator_start(bytes: &[u8]) -> usize {
    match bytes {
        [.., 0x1b, b'\\'] => bytes.len() - 2,
        [.., 0x07] => bytes.len() - 1,
        _ => bytes.len(),
    }
}

/// `output` split at random places into the reads that a terminal gets, which can end
/// anywhere, inside a sequence or between its `ESC` and its introducer.
pub(crate) fn reads<'a>(random: &mut Random, output: &'a [u8]) -> Vec<&'a [u8]> {
    let mut splits: Vec<usize> = (0..random.below(5))
        .map(|_| random.below(output.len() + 1))
        .collect();
    splits.sort_unstable();
    std::iter::once(0)
        .chain(splits.iter().copied())
        .zip(splits.iter().copied().chain(std::iter::once(output.len())))
        .map(|(start, end)| &output[start..end])
        .collect()
}
