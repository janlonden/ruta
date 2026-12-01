//! Where a link in Rendered Markdown leads (`docs/design.md`, Rendered Markdown). This module is
//! in the pure core. The caller looks at the file system, and `preview_view` follows the link.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use markdown::mdast::Node;

use super::url::{local_path, percent_decoded, scheme};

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
/// system has at a path, and is the caller's I/O. A path resolves as `url::local_path` says.
pub(crate) fn resolve(link: &str, file: &Path, found: impl FnOnce(&Path) -> Found) -> Link {
    if let Some(anchor) = link.strip_prefix('#') {
        return Link::Anchor(percent_decoded(anchor));
    }
    let folder = file.parent().unwrap_or(Path::new(""));
    let Some(path) = local_path(link, folder) else {
        return remote(link);
    };
    match found(&path) {
        Found::File => Link::File(path),
        Found::Folder => Link::Folder(path),
        Found::Nothing => Link::Missing(path),
    }
}

/// Where `link`, a URL that isn't a local path, leads. A URL that starts with `//` has no
/// scheme, and opens over `https` as on GitHub.
fn remote(link: &str) -> Link {
    if link.starts_with("//") {
        return Link::Web(format!("https:{link}"));
    }
    match scheme(link) {
        Some(scheme)
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            Link::Web(link.to_string())
        }
        Some(_) | None => Link::Other(link.to_string()),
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

#[cfg(test)]
mod tests;
