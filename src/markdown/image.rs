//! Which image in Rendered Markdown shows a file and which shows its alt text
//! (`docs/design.md`, Rendered Markdown). This module is in the pure core, and the caller
//! hands it the check whether a path is a file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use markdown::mdast::Node;

use super::url::local_path;
use super::{nodes, syntax_tree};

/// The images of a Markdown file, found while the file loads in the background, so drawing it
/// reads nothing from the disk (`docs/rust-standards.md`, Ownership and speed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Images {
    /// The file that each image shows, by the image's URL as the Markdown file writes it. An
    /// image without a file shows its alt text.
    files: HashMap<String, Arc<Path>>,
}

impl Images {
    /// The images of the Markdown `source` of a file in `folder`. `is_file` checks the disk
    /// for each local image, and is the caller's I/O. A remote image never reaches it.
    pub(crate) fn of(source: &str, folder: &Path, is_file: impl Fn(&Path) -> bool) -> Images {
        let Some(root) = syntax_tree(source) else {
            return Images::default();
        };
        let nodes = nodes(&root);
        // CommonMark uses the first definition of a name.
        let definitions = nodes
            .iter()
            .filter_map(|node| match node {
                Node::Definition(definition) => {
                    Some((definition.identifier.as_str(), definition.url.as_str()))
                }
                _ => None,
            })
            .fold(HashMap::new(), |mut definitions, (identifier, url)| {
                definitions.entry(identifier).or_insert(url);
                definitions
            });
        let files = nodes
            .iter()
            .filter_map(|node| match node {
                Node::Image(image) => Some(image.url.as_str()),
                Node::ImageReference(reference) => {
                    definitions.get(reference.identifier.as_str()).copied()
                }
                _ => None,
            })
            .filter_map(|url| match image(url, folder, &is_file) {
                Image::File(path) => Some((url.to_string(), path.into())),
                Image::Remote | Image::Missing => None,
            })
            .collect();
        Images { files }
    }

    /// The file that the image at `url` shows, or `None` for an image that shows its alt text.
    pub(crate) fn file(&self, url: &str) -> Option<&Arc<Path>> {
        self.files.get(url)
    }
}

/// What Rendered Markdown shows for an image.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Image {
    /// The image in this file.
    File(PathBuf),
    /// The alt text, as the app never loads an image over the network.
    Remote,
    /// The alt text, as no file is at the image's path.
    Missing,
}

/// What the image at `url` in a Markdown file in `folder` shows. `is_file` checks the disk,
/// and a remote image never reaches it. The path resolves as a link's does
/// (`url::local_path`).
fn image(url: &str, folder: &Path, is_file: impl Fn(&Path) -> bool) -> Image {
    match local_path(url, folder) {
        None => Image::Remote,
        Some(path) if is_file(&path) => Image::File(path),
        Some(_) => Image::Missing,
    }
}

#[cfg(test)]
mod tests;
