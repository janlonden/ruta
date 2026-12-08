//! Reads and writes Claude Code's settings file. This module is in the edge layer.

use std::path::Path;

use anyhow::Context;

use super::{Reading, hooked, read};

/// The text of the settings file at `path`, or `None` when there is no file.
///
/// # Errors
///
/// When the file exists and can't be read as UTF-8 text.
pub(crate) fn text(path: &Path) -> anyhow::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("reading the file"),
    }
}

/// Adds Ruta's Notification hook to the settings file at `path` when the file offers it, and
/// gives what the file said before. A missing file and its folder are created.
///
/// # Errors
///
/// When the file can't be read or written.
pub(crate) fn turn_on(path: &Path) -> anyhow::Result<Reading> {
    let text = text(path)?;
    if let Some(new) = hooked(text.as_deref()) {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).context("making the file's folder")?;
        }
        // A write in place keeps a link: some users link the file into a folder of dotfiles.
        std::fs::write(path, new).context("writing the file")?;
    }
    Ok(read(text.as_deref()))
}
