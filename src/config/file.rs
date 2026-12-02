//! Reading the config file from disk. This module is in the edge layer: it reads `HOME`,
//! `XDG_CONFIG_HOME` or `APPDATA` and the file, and `Config::parse` checks what it hands over.
//! It also looks for the shell program on the disk and on `PATH`.

use std::ffi::OsStr;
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

/// Reads the config file and looks for the shell program it names. A missing file gives the
/// defaults.
///
/// # Errors
///
/// Returns the problems that `Config::parse` finds, one problem when the file exists but
/// can't be read, or the problem that the shell program doesn't exist.
pub(crate) fn load(path: &Path, platform: Platform) -> Result<Config, ConfigError> {
    let text = read(path).map_err(|error| ConfigError {
        problems: vec![format!("{error:#}")],
    })?;
    text.map_or_else(
        || Ok(Config::defaults(platform)),
        |text| {
            let path = std::env::var_os("PATH").unwrap_or_default();
            Config::parse(&text, platform)?.with_shell_found(|program| is_program(program, &path))
        },
    )
}

/// Whether `program` names a file: as a path when it has a folder in it, and else in one of
/// the folders of `path`, the value of PATH, where a shell is looked up when it starts.
fn is_program(program: &str, path: &OsStr) -> bool {
    let program = Path::new(program);
    if program.components().count() > 1 {
        return is_file(program);
    }
    std::env::split_paths(path).any(|folder| is_file(&folder.join(program)))
}

/// Whether `path` is a file. Windows starts a program named without an ending from its `.exe`
/// file, so that counts there too.
fn is_file(path: &Path) -> bool {
    path.is_file()
        || (cfg!(windows) && path.extension().is_none() && path.with_extension("exe").is_file())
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
