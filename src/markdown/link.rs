//! Where a link in Rendered Markdown leads (`docs/design.md`, Rendered Markdown). This module is
//! in the pure core. The caller looks at the file system, and `preview_view` follows the link.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use markdown::mdast::Node;

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    /// An `http` or `https` URL, which opens in the default browser.
    Web(String),
    /// A file, which opens in the preview.
    File(PathBuf),
    /// A folder, which opens in the file manager.
    Folder(PathBuf),
    /// A path with nothing at it.
    Missing(PathBuf),
    /// A heading in the same file, by its anchor without the `#`.
    Anchor(String),
    /// A URL of another scheme, such as `mailto:`, which goes to the system's app for it.
    Other(String),
}

/// What the file system has at a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    File,
    Folder,
    Nothing,
}

/// Where `link`, as written in the Markdown file at `file`, leads. `found` says what the file
/// system has at a path, and is the caller's I/O. A relative path resolves against the file's
/// folder, and an anchor after a path is left out.
pub(crate) fn resolve(link: &str, file: &Path, found: impl FnOnce(&Path) -> Found) -> Link {
    if let Some(anchor) = link.strip_prefix('#') {
        return Link::Anchor(percent_decoded(anchor));
    }
    if let Some(scheme) = scheme(link) {
        return if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            Link::Web(link.to_string())
        } else {
            Link::Other(link.to_string())
        };
    }
    let written = link.split_once('#').map_or(link, |(path, _)| path);
    let path = without_dots(
        &file
            .parent()
            .unwrap_or(Path::new(""))
            .join(percent_decoded(written)),
    );
    match found(&path) {
        Found::File => Link::File(path),
        Found::Folder => Link::Folder(path),
        Found::Nothing => Link::Missing(path),
    }
}

/// The source range of the heading in the Markdown `source` that `anchor` names. The anchor is
/// the heading's text in lower case, without punctuation and with a hyphen for each space, and
/// a repeated anchor gets `-1`, `-2` and on, as GitHub writes them.
pub(crate) fn heading(source: &str, anchor: &str) -> Option<Range<usize>> {
    let mut options = markdown::ParseOptions::gfm();
    // Rendered Markdown reads frontmatter, so its fences aren't a heading's underline.
    options.constructs.frontmatter = true;
    let root = markdown::to_mdast(source, &options).ok()?;
    let anchor = anchor.to_lowercase();
    let mut seen: HashMap<String, usize> = HashMap::new();
    headings(&root).into_iter().find_map(|node| {
        let slug = slug(&node.to_string());
        let count = seen.entry(slug.clone()).or_default();
        let numbered = if *count == 0 {
            slug
        } else {
            format!("{slug}-{count}")
        };
        *count += 1;
        let position = node.position()?;
        (numbered == anchor).then_some(position.start.offset..position.end.offset)
    })
}

/// The headings under `node`, in the order of the source.
fn headings(node: &Node) -> Vec<&Node> {
    match node {
        Node::Heading(_) => vec![node],
        _ => node
            .children()
            .map_or_default(|children| children.iter().flat_map(headings).collect()),
    }
}

/// The anchor of a heading with `text`.
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'))
        .map(|character| if character == ' ' { '-' } else { character })
        .collect()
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
fn percent_decoded(text: &str) -> String {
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

#[cfg(test)]
mod tests;
