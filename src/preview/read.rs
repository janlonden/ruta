//! Reading the file or the diff that the preview shows. This module is in the edge layer, and
//! `Preview` decides what the bytes it reads become.

use std::io::Read;
use std::path::Path;

use super::{MAX_TEXT_BYTES, Preview, is_image, of_diff, of_file};
use crate::git;
use crate::sidebar::Target;

/// Reads what the preview shows for `target`. It runs git and reads files, so call it off
/// the main thread.
pub(crate) fn load(target: &Target, root: &Path) -> Preview {
    match target {
        Target::File(path) => load_file(path),
        Target::Change(change) => {
            let path = root.join(&change.path);
            if is_image(&path) && path.is_file() {
                return Preview::Image(path);
            }
            of_diff(git::diff(root, change))
        }
    }
}

fn load_file(path: &Path) -> Preview {
    if is_image(path) {
        return Preview::Image(path.to_path_buf());
    }
    match read_start(path) {
        Ok(bytes) => of_file(path, &bytes),
        Err(_) => Preview::Message("The file can't be read.".into()),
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
