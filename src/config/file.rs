//! Reading the config file from disk. This module is in the edge layer: it reads `HOME`,
//! `XDG_CONFIG_HOME` or `APPDATA` and the file, and `Config::parse` checks what it hands over.

use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{Config, ConfigError, file_path, windows_file_path};
use crate::command::Platform;

/// Where the config file lives: `$XDG_CONFIG_HOME/ruta/config.toml`, or
/// `~/.config/ruta/config.toml` when `XDG_CONFIG_HOME` is not set or empty. On Windows it is
/// `%APPDATA%\ruta\config.toml`.
pub fn path() -> PathBuf {
    if cfg!(windows) {
        windows_file_path(std::env::var_os("APPDATA"))
    } else {
        file_path(
            std::env::var_os("HOME"),
            std::env::var_os("XDG_CONFIG_HOME"),
        )
    }
}

/// Reads the config file. A missing file gives the defaults.
///
/// # Errors
///
/// Returns the problems that `Config::parse` finds, or one problem when the file exists but
/// can't be read.
pub(crate) fn load(path: &Path, platform: Platform) -> Result<Config, ConfigError> {
    let text = read(path).map_err(|error| ConfigError {
        problems: vec![format!("{error:#}")],
    })?;
    text.map_or_else(
        || Ok(Config::defaults(platform)),
        |text| Config::parse(&text, platform),
    )
}

/// Makes the folder of the config file at `path` when it is missing, so that the watcher can
/// watch it and an editor can save the file there. It never writes the file, which only the
/// user edits. Returns the folder.
///
/// # Errors
///
/// Fails when the folder can't be made.
pub(crate) fn make_folder(path: &Path) -> anyhow::Result<&Path> {
    let folder = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(folder)
        .with_context(|| format!("{} can't be made", folder.display()))?;
    Ok(folder)
}

/// The text of the file at `path`, or `None` when there is no file.
fn read(path: &Path) -> anyhow::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("{} can't be read", path.display())),
    }
}

#[cfg(test)]
mod tests;
