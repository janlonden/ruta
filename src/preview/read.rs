//! Reading the file or the diff that the preview shows. This module is in the edge layer, and
//! `Preview` decides what the bytes it reads become.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::{Image, MAX_TEXT_BYTES, Preview, is_image, of_diff, of_file, of_missing};
use crate::git;
use crate::markdown::link::Found;
use crate::sidebar::Target;

/// Reads what the preview shows for `target`. It runs git and reads files, so call it off
/// the main thread.
pub(crate) fn load(target: &Target, root: &Path) -> Preview {
    match target {
        Target::File(path) => load_file(path, root),
        Target::Change(change) => {
            let path = root.join(&change.path);
            if is_image(&path) && path.is_file() {
                return image(path);
            }
            of_diff(git::diff(root, change))
        }
    }
}

fn load_file(path: &Path, root: &Path) -> Preview {
    if is_image(path) {
        return image(path.to_path_buf());
    }
    match read_start(path) {
        Ok(bytes) => of_file(path, &bytes, Path::is_file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => of_missing(path, root),
        Err(_) => Preview::Message("The file can't be read.".into()),
    }
}

/// The preview of the image file at `path`.
fn image(path: PathBuf) -> Preview {
    let width = image_width(&path);
    Preview::Image(Image { path, width })
}

/// The width of the image at `path` in pixels, as GPUI draws it: from the header of a format
/// that GPUI decodes, else from the size that an SVG declares, in the order GPUI tries them.
/// `None` when neither reads the file, and then the sheet keeps its usual width.
fn image_width(path: &Path) -> Option<u32> {
    let raster = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    if raster.format().is_some() {
        return raster.into_dimensions().ok().map(|(width, _)| width);
    }
    let bytes = std::fs::read(path).ok()?;
    let svg = usvg::Tree::from_data(&bytes, &usvg::Options::default()).ok()?;
    Some(svg.size().width().ceil() as u32)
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
