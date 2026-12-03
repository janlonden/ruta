//! The decoding of `%` escapes, which both a `file://` URL from shell integration and a link
//! in a Markdown file use. This module is in the pure core.

/// `text` with each `%` and two hex digits replaced by the byte they name. A `%` without two
/// hex digits after it stays as it is.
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
