//! The request for GitHub's latest Release, which `curl` makes as a child process, so the app
//! needs no HTTP crate (ADR 0007). This file is in the edge.

use anyhow::{Context, ensure};

use crate::process::background_command;

/// GitHub's latest Release of Ruta, which leaves out drafts and prereleases.
const LATEST_RELEASE: &str = "https://api.github.com/repos/janlonden/ruta/releases/latest";

/// The seconds the request may take. A check that runs out of time tries again at the next
/// check.
const TIME_LIMIT: &str = "30";

/// The JSON of GitHub's latest Release, which `update` reads.
///
/// # Errors
///
/// When `curl` is missing, the request fails or GitHub answers with an error.
pub(crate) fn latest_release() -> anyhow::Result<String> {
    let output = background_command("curl")
        .args([
            "--fail",
            "--silent",
            "--location",
            "--max-time",
            TIME_LIMIT,
            "--header",
            "Accept: application/vnd.github+json",
            LATEST_RELEASE,
        ])
        .output()
        .context("running curl")?;
    ensure!(output.status.success(), "curl ended with {}", output.status);
    String::from_utf8(output.stdout).context("reading the latest Release")
}
