//! Which image in Rendered Markdown shows a file and which shows its alt text
//! (`docs/design.md`, Rendered Markdown). This module is in the pure core, and the caller
//! hands it the check whether a path is a file.

use std::path::{Path, PathBuf};

use super::url::local_path;

/// What Rendered Markdown shows for an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Image {
    /// The image in this file.
    File(PathBuf),
    /// The alt text, as the app never loads an image over the network.
    Remote,
    /// The alt text, as no file is at the image's path.
    Missing,
}

/// What the image at `url` in a Markdown file in `folder` shows. `is_file` checks the disk,
/// and a remote image never reaches it.
pub(crate) fn image(url: &str, folder: &Path, is_file: impl Fn(&Path) -> bool) -> Image {
    match path(url, folder) {
        None => Image::Remote,
        Some(path) if is_file(&path) => Image::File(path),
        Some(_) => Image::Missing,
    }
}

/// The path of the image at `url` in a Markdown file in `folder`, or `None` for a remote
/// image. The path resolves as a link's does (`url::local_path`).
pub(crate) fn path(url: &str, folder: &Path) -> Option<PathBuf> {
    local_path(url, folder)
}

#[cfg(test)]
mod tests;
