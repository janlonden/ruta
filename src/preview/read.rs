//! Reading the file or the diff that the preview shows. This module is in the edge layer, and
//! `Preview` decides what the bytes it reads become.

use std::io::Read;
use std::path::Path;

use super::{Load, MAX_TEXT_BYTES, Preview, is_image, of_diff, of_file, of_missing};
use crate::git;
use crate::markdown::link::Found;
use crate::sidebar::Target;

/// Reads what the preview shows for `target`. It runs git and reads files, so call it off
/// the main thread.
pub(crate) fn load(target: &Target, root: &Path, load: Load) -> Preview {
    match target {
        Target::File(path) => load_file(path, root, load),
        Target::Change(change) => {
            let path = root.join(&change.path);
            if is_image(&path) && path.is_file() {
                return Preview::Image(path);
            }
            of_diff(git::diff(root, change))
        }
    }
}

fn load_file(path: &Path, root: &Path, load: Load) -> Preview {
    // GPUI reads an image itself, and a file it can't read shows "This image can't be shown."
    // So only a missing image is caught here (`docs/design.md`, Look).
    if is_image(path) {
        return match std::fs::metadata(path) {
            Err(error) if is_missing(&error) => of_missing(path, root, load),
            _ => Preview::Image(path.to_path_buf()),
        };
    }
    match read_start(path) {
        Ok(bytes) => of_file(path, &bytes, Path::is_file),
        Err(error) if is_missing(&error) => of_missing(path, root, load),
        Err(_) => Preview::Message("The file can't be read.".into()),
    }
}

fn is_missing(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
}

/// What the file system has at `path`, for a link in Rendered Markdown. A path whose type
/// can't be read counts as nothing, and following it shows why.
pub(crate) fn found(path: &Path) -> Found {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Found::Folder,
        Ok(_) => Found::File,
        Err(_) => Found::Nothing,
    }
}

/// The file's bytes up to one more than `MAX_TEXT_BYTES`.
fn read_start(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_TEXT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests;
