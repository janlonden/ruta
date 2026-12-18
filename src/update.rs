//! The reading of GitHub's latest Release and the comparison of its version with the running
//! Ruta's, which decide whether there is an Update, and the comparison of the program file that
//! offers a restart after an install (`docs/design.md`, Updates). This module is in the pure
//! core.

use std::path::Path;
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use crate::APP_NAME;
use crate::command::Platform;
use crate::palette::Target;

/// A Release newer than the running Ruta.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Update {
    /// The Release's version, such as `0.4.0`.
    pub(crate) version: String,
    /// The Release's page on GitHub.
    pub(crate) url: String,
}

impl Update {
    /// The Update button's label, such as "Update 0.4.0".
    pub(crate) fn button_label(&self) -> String {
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

    /// The Update to 0.4.0 that the tests find.
    #[cfg(test)]
    pub(crate) fn example() -> Update {
        Update {
            version: "0.4.0".into(),
            url: "https://github.com/janlonden/ruta/releases/tag/v0.4.0".into(),
        }
    }
}

/// What the Update button and the palette offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Offer<'a> {
    /// The install of this Update.
    Install(&'a Update),
    /// Restart Ruta, because an install changed the program file, with the Update that a check
    /// found, if any.
    Restart(Option<&'a Update>),
}

impl<'a> Offer<'a> {
    /// The Update button's label, such as "Update 0.4.0" or "Restart Ruta".
    pub(crate) fn button_label(&self) -> String {
        match self {
            Offer::Install(update) => update.button_label(),
            Offer::Restart(_) => restart_label(),
        }
    }

    /// The palette's entry of this offer, such as "Install Ruta 0.4.0" or "Restart Ruta".
    pub(crate) fn entry_label(&self) -> String {
        match self {
            Offer::Install(update) => update.install_label(),
            Offer::Restart(_) => restart_label(),
        }
    }

    /// What a click on the Update button or the palette's entry of this offer runs.
    pub(crate) fn target(&self) -> Target {
        match self {
            Offer::Install(_) => Target::InstallUpdate,
            Offer::Restart(_) => Target::Restart,
        }
    }

    /// The Update that a check found, whose release notes the palette lists.
    pub(crate) fn update(&self) -> Option<&'a Update> {
        match *self {
            Offer::Install(update) => Some(update),
            Offer::Restart(found) => found,
        }
    }
}

/// What the app offers for `update` while the program file `program_changed` or not. Once an
/// install changed the program file, however the install ran, a restart replaces the install.
/// With the checks off the app offers nothing, the restart included (`docs/design.md`,
/// Updates).
pub(crate) fn offer(
    update: Option<&Update>,
    program_changed: bool,
    checks: Checks,
) -> Option<Offer<'_>> {
    match (checks, program_changed) {
        (Checks::Off, _) => None,
        (Checks::On | Checks::FromSource, true) => Some(Offer::Restart(update)),
        (Checks::On | Checks::FromSource, false) => update.map(Offer::Install),
    }
}

/// The Update button's label and the palette's entry once the program file changed.
pub(crate) fn restart_label() -> String {
    format!("Restart {APP_NAME}")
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

/// The rename of the terminal that runs the install command, "Update Ruta".
pub(crate) fn install_terminal_rename() -> String {
    format!("Update {APP_NAME}")
}

/// Whether the terminal "Update Ruta" on `platform` runs PowerShell, whatever the config
/// file's `shell` names, because `cmd` and Git Bash can't run the install command. Elsewhere it
/// runs the shell of a new terminal.
pub(crate) fn install_runs_powershell(platform: Platform) -> bool {
    match platform {
        Platform::Windows => true,
        Platform::MacOs | Platform::Linux => false,
    }
}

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

    /// The checks of this build while the config file's `check-for-updates` is
    /// `check_for_updates`.
    pub(crate) fn checks(self, check_for_updates: bool) -> Checks {
        match (self, check_for_updates) {
            (_, false) => Checks::Off,
            (Build::Installed, true) => Checks::On,
            (Build::FromSource, true) => Checks::FromSource,
        }
    }

    /// Whether this build compares its program file with the one it started from, to offer a
    /// restart after an install.
    pub(crate) fn watches_program_file(self) -> bool {
        match self {
            Build::Installed => true,
            Build::FromSource => false,
        }
    }
}

/// Whether the app asks GitHub for the latest Release, from the build and the config file's
/// `check-for-updates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checks {
    /// An Installed Ruta with the key `true` checks at launch and then every day.
    On,
    /// The key `false` turns the checks off, and the app offers nothing, not even "Restart
    /// Ruta".
    Off,
    /// A build from source with the key `true` makes no request. It offers only what the
    /// window tests set.
    FromSource,
}

/// What a reload of the config file does to the checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reload {
    /// Start the checks, whose first check runs at once.
    StartChecks,
    /// Leave the checks and the Update as they are.
    Keep,
    /// Stop the checks and take away the Update.
    TurnOff,
}

impl Checks {
    /// What a reload that reads these checks does, while the checks are `running` or not. A
    /// reload that turns the checks on checks at once (`docs/design.md`, Updates).
    pub(crate) fn reload(self, running: bool) -> Reload {
        match (self, running) {
            (Checks::On, false) => Reload::StartChecks,
            (Checks::On, true) | (Checks::FromSource, _) => Reload::Keep,
            (Checks::Off, _) => Reload::TurnOff,
        }
    }
}

/// How much wall-clock time passes between two checks.
const CHECK_INTERVAL: Duration = Duration::from_hours(24);

/// Whether the next check is due at `now`, after the last check at `checked`. Both are
/// wall-clock times, because the clock of GPUI's timers stops while the computer sleeps. A
/// clock set back to before `checked` makes the check due, so a clock that jumps never stops
/// the checks.
pub(crate) fn is_check_due(checked: SystemTime, now: SystemTime) -> bool {
    now.duration_since(checked)
        .ok()
        .is_none_or(|passed| passed >= CHECK_INTERVAL)
}

/// The modification time and size of the running Ruta's program file, which an install
/// changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProgramFile {
    pub(crate) modified: SystemTime,
    pub(crate) size: u64,
}

impl ProgramFile {
    /// Whether the program file `now`, as the app reads it while it runs, differs from this
    /// one, read at launch. A missing file is no change, because an install may be between
    /// removing the old file and putting the new one in place.
    pub(crate) fn has_changed(&self, now: Option<&ProgramFile>) -> bool {
        now.is_some_and(|now| now != self)
    }
}

/// What a restart starts for the program file `program`: on macOS the app bundle around it,
/// such as `Ruta.app` for `Ruta.app/Contents/MacOS/ruta`, so the new process posts
/// notifications as a bundle does, and else the program file itself.
pub(crate) fn restart_path(program: &Path) -> &Path {
    program
        .parent()
        .filter(|folder| folder.ends_with("Contents/MacOS"))
        .and_then(Path::parent)
        .and_then(Path::parent)
        .filter(|bundle| {
            bundle
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .unwrap_or(program)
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

mod program_file;
mod release;
pub(crate) use program_file::read_program_file;
pub(crate) use release::latest_release;

#[cfg(test)]
mod tests;
