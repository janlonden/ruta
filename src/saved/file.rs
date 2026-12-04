//! Reading and writing the state file. This module is in the edge layer: it reads `HOME` and
//! `XDG_STATE_HOME`, or `LOCALAPPDATA` on Windows, and the file, and `Saved::from_json` checks
//! what it hands over.

use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{Saved, linux_path, macos_path, windows_path};

/// The file in the platform's state folder, or `None` when `HOME`, or `LOCALAPPDATA` on
/// Windows, is not set.
pub(crate) fn default_path() -> Option<PathBuf> {
    if cfg!(windows) {
        return windows_path(
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .as_deref(),
        );
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        macos_path(home.as_deref())
    } else {
        let state_home = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        linux_path(home.as_deref(), state_home.as_deref())
    }
}

/// The saved windows that have terminals, the font size change and the answer to the bell's
/// offer, or nothing when the file is missing or can't be read. No windows means a first
/// launch.
pub(crate) fn load(path: &Path) -> Saved {
    // A launch without the file opens one new window, which is all the app could do with
    // the error, so the error is dropped.
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| Saved::from_json(&text))
        .unwrap_or_default()
}

/// Writes the file next to `path` and renames it over `path`, so a crash while writing
/// leaves the earlier file whole.
///
/// # Errors
///
/// Returns the error when the folder can't be made, `saved` can't be written as JSON, or the
/// file can't be written or renamed.
pub(crate) fn save(path: &Path, saved: &Saved) -> anyhow::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("making the folder {}", folder.display()))?;
    }
    let partial = path.with_extension("partial");
    let text = serde_json::to_string_pretty(saved).context("writing the windows as JSON")?;
    std::fs::write(&partial, text).with_context(|| format!("writing {}", partial.display()))?;
    std::fs::rename(&partial, path)
        .with_context(|| format!("renaming {} to {}", partial.display(), path.display()))
}

#[cfg(test)]
mod tests;
