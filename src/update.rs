//! The reading of GitHub's latest Release and the comparison of its version with the running
//! Ruta's, which decide whether there is an Update (`docs/design.md`, Updates). This module is
//! in the pure core.

use serde::Deserialize;

use crate::APP_NAME;
use crate::command::Platform;

/// A Release newer than the running Ruta.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Update {
    /// The Release's version, such as `0.4.0`.
    pub(crate) version: String,
    /// The Release's page on GitHub.
    pub(crate) url: String,
}

impl Update {
    /// The update pill's label, such as "Update 0.4.0".
    pub(crate) fn pill_label(&self) -> String {
        format!("Update {}", self.version)
    }

    /// The palette's entry that installs the Update, such as "Install Ruta 0.4.0".
    pub(crate) fn install_label(&self) -> String {
        format!("Install {APP_NAME} {}", self.version)
    }

    /// The palette's entry that opens the Release's page, such as "Open release notes for
    /// 0.4.0".
    pub(crate) fn release_notes_label(&self) -> String {
        format!("Open release notes for {}", self.version)
    }
}

/// The text of the About dialog for the running version `running`, with a line that names
/// `update` when there is one.
pub(crate) fn about(running: &str, update: Option<&Update>) -> String {
    let version = format!("Version {running}");
    match update {
        Some(update) => format!("{version}\n\n{APP_NAME} {} is available.", update.version),
        None => version,
    }
}

/// The title of the terminal that runs the install command.
pub(crate) const INSTALL_TERMINAL_TITLE: &str = "Update Ruta";

/// The README's install command for `platform`, which installs the latest Release over the
/// running Ruta.
pub(crate) fn install_command(platform: Platform) -> &'static str {
    match platform {
        Platform::MacOs | Platform::Linux => {
            "curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh"
        }
        Platform::Windows => {
            "irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex"
        }
    }
}

/// Where the running Ruta came from, which decides whether it looks for an Update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Build {
    /// An Installed Ruta: a build of the release workflow, which sets `RUTA_INSTALLED`.
    Installed,
    /// A build from source, such as `cargo run`, which makes no request.
    FromSource,
}

impl Build {
    /// The running Ruta's build. `.github/workflows/release.yml` sets `RUTA_INSTALLED` for
    /// the release builds, and the compiler reads it.
    pub(crate) const CURRENT: Build = if option_env!("RUTA_INSTALLED").is_some() {
        Build::Installed
    } else {
        Build::FromSource
    };

    /// Whether this build asks GitHub for the latest Release while the config file's
    /// `check-for-updates` is `check_for_updates`.
    pub(crate) fn checks(self, check_for_updates: bool) -> bool {
        match self {
            Build::Installed => check_for_updates,
            Build::FromSource => false,
        }
    }
}

/// The Update in `json`, the answer to `GET /repos/janlonden/ruta/releases/latest`, when its
/// tag names a version newer than `running`.
#[must_use]
pub(crate) fn update(json: &str, running: &str) -> Option<Update> {
    let release: LatestRelease = serde_json::from_str(json).ok()?;
    let tag = release.tag_name.as_str();
    let version = tag.strip_prefix('v').unwrap_or(tag);
    (parsed(version)? > parsed(running)?).then(|| Update {
        version: version.to_owned(),
        url: release.html_url,
    })
}

/// The three numbers of a version such as `0.4.0`, which compare part by part.
fn parsed(version: &str) -> Option<[u64; 3]> {
    // `u64::from_str` takes a leading `+`, so a part must be digits alone.
    let mut parts = version.split('.').map(|part| {
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    });
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

/// The fields of GitHub's latest Release that Ruta reads.
#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    html_url: String,
}

mod release;
pub(crate) use release::latest_release;

#[cfg(test)]
mod tests;
