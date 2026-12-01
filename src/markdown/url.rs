//! Where a URL in a Markdown file points, the same for a link and an image (`docs/design.md`,
//! Rendered Markdown). This module is in the pure core.

use std::path::{Component, Path, PathBuf};

/// The local path that `url`, written in a Markdown file in `folder`, names, or `None` for a
/// URL that the network or another app serves: one with a scheme, such as `https:` or
/// `mailto:`, and one that starts with `//`. A relative path resolves against `folder`. Its
/// `%` escapes are decoded, its `.` and `..` parts resolved, and an anchor after it is left out.
pub(super) fn local_path(url: &str, folder: &Path) -> Option<PathBuf> {
    // `//host/a` is a URL without its scheme, which a browser loads over the network.
    if url.starts_with("//") || scheme(url).is_some() {
        return None;
    }
    let written = url.split_once('#').map_or(url, |(path, _)| path);
    Some(without_dots(&folder.join(percent_decoded(written))))
}

/// The scheme of `link`, such as `https`: a letter, then letters, digits, `+`, `-` or `.`, up
/// to the first colon (RFC 3986, section 3.1). A path such as `./a:b.md` has none.
pub(super) fn scheme(link: &str) -> Option<&str> {
    let (scheme, _) = link.split_once(':')?;
    let mut characters = scheme.chars();
    let starts_with_letter = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic());
    let rest_fits =
        characters.all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character));
    (starts_with_letter && rest_fits).then_some(scheme)
}

/// `text` with each `%` and two hex digits replaced by the byte they stand for, as a link
/// writes a space as `%20`. Text that doesn't decode to UTF-8 stays as written.
pub(super) fn percent_decoded(text: &str) -> String {
    // Each piece after the first followed a `%`.
    let decoded: Vec<u8> = text
        .split('%')
        .enumerate()
        .flat_map(|(index, piece)| {
            let byte = piece
                .get(..2)
                .filter(|hex| index > 0 && hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            let (first, rest) = match (index, byte) {
                (0, _) => (None, piece),
                (_, Some(byte)) => (Some(byte), &piece[2..]),
                (_, None) => (Some(b'%'), piece),
            };
            first.into_iter().chain(rest.bytes())
        })
        .collect();
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_string())
}

/// `path` without its `.` parts, and with each `..` taking away the part before it, so the
/// title row can show the path relative to the root.
fn without_dots(path: &Path) -> PathBuf {
    path.components()
        .fold(PathBuf::new(), |mut parts, component| {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    parts.pop();
                }
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                    parts.push(component);
                }
            }
            parts
        })
}
