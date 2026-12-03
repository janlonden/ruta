//! The reading of GitHub's latest Release and the comparison of its version with the running
//! Ruta's, which decide whether there is an Update (`docs/design.md`, Updates). This module is
//! in the pure core.

use serde::Deserialize;

/// A Release newer than the running Ruta.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Update {
    /// The Release's version, such as `0.4.0`.
    pub(crate) version: String,
    /// The Release's page on GitHub.
    pub(crate) url: String,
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

#[cfg(test)]
mod tests;
