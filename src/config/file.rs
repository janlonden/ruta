//! Reading the config file from disk. This module is in the edge layer: it reads `HOME`,
//! `XDG_CONFIG_HOME` or `APPDATA`, the file and the theme files, and
//! `Config::parse_with_themes` checks what it hands over. It also looks for the shell program
//! on the disk and on the `PATH` of Ruta's shells.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{Config, ConfigError, Problem, THEMES_FOLDER, edit, file_path, windows_file_path};
use crate::command::Platform;
use crate::shell_program::program_files;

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

/// The folder of the user's theme files, next to the config file at `path`.
fn themes_folder(path: &Path) -> PathBuf {
    path.parent().unwrap_or(Path::new("/")).join(THEMES_FOLDER)
}

/// Reads the config file and the theme files, and looks for the shell program that the
/// config file names. A missing file gives the defaults.
///
/// # Errors
///
/// Returns the problems that `Config::parse_with_themes` finds, one problem when a file exists
/// but can't be read, or the problem that the shell program doesn't exist.
pub(crate) fn load(path: &Path, platform: Platform) -> Result<Config, ConfigError> {
    load_with(
        path,
        platform,
        &std::env::var_os("PATH").unwrap_or_default(),
        std::env::var_os("HOME").as_deref(),
    )
}

/// `load` with the app's PATH `app_path` and its home folder `home`. The shell program is
/// looked for on the PATH that Ruta's shells get from them and the `[env]` table.
fn load_with(
    path: &Path,
    platform: Platform,
    app_path: &OsStr,
    home: Option<&OsStr>,
) -> Result<Config, ConfigError> {
    let can_not_read = |error: anyhow::Error| ConfigError {
        problems: vec![Problem::of_file(format!("{error:#}"))],
    };
    let text = read(path).map_err(can_not_read)?.unwrap_or_default();
    let theme_files = read_theme_files(&themes_folder(path)).map_err(can_not_read)?;
    let config = Config::parse_with_themes(&text, &theme_files, platform)?;
    let path_variable = crate::pty::hosted::shells_path(app_path, home, &config.env);
    config.with_shell_found(|program| is_program(program, &path_variable, platform))
}

/// The text of each `.toml` file in `folder` by its name without `.toml`. A missing folder has
/// none.
fn read_theme_files(folder: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => {
            return Err(error).with_context(|| format!("{} can't be read", folder.display()));
        }
    };
    // An entry that can't be read, like a file that is deleted while the folder is listed,
    // holds no theme, and the watcher reads the folder again after the change.
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            read(&path)
                .transpose()
                .map(|text| text.map(|text| (name, text)))
        })
        .collect()
}

/// Whether one of the files that `program` may be on `platform` exists and can run, with
/// `path` the value of PATH (`program_files`).
pub(crate) fn is_program(program: &str, path: &OsStr, platform: Platform) -> bool {
    program_files(program, path, platform)
        .iter()
        .any(|file| can_run(file))
}

/// Whether `file` is a file with an execute bit, which Unix needs to start it.
#[cfg(unix)]
fn can_run(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// Whether `file` is a file. Windows starts a file by its ending and has no execute bit.
#[cfg(not(unix))]
fn can_run(file: &Path) -> bool {
    file.is_file()
}

/// Makes the folder of the config file at `path` when it is missing, so that the watcher can
/// watch it and an editor or `write` can save the file there. Returns the folder.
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

/// Writes the dotted `key`, such as `font.size`, with `value` into the config file at `path`,
/// and leaves the rest of the file as it is (`config::edit`). A missing file and its folder are
/// made.
///
/// # Errors
///
/// Fails when the file can't be read or written, or can't take the setting. The file then
/// stays as it is.
pub(crate) fn write(path: &Path, key: &str, value: toml_edit::Value) -> anyhow::Result<()> {
    let text = read(path)?;
    let new = edit::set(text.as_deref(), key, value)?;
    make_folder(path)?;
    // A write in place keeps a link: some users link the file into a folder of dotfiles.
    std::fs::write(path, new).with_context(|| format!("{} can't be written", path.display()))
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
