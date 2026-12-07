//! The file of a terminal that the shell host writes to disk, so that a launch after a logout
//! or a reboot can show the text again (`docs/adr/0010-terminal-text-is-saved-for-a-restart.md`):
//! when it is due for a write, its name and its format. This module is in the pure core.

use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use super::protocol::{HostId, ShellId};

/// How long a terminal's output must stop before the shell host writes its file, so that a
/// power loss loses at most the last 5 seconds of a busy terminal (`docs/design.md`, Windows
/// and quitting).
pub(crate) const QUIET: Duration = Duration::from_secs(5);

/// When the shell host checks which terminals are due for a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Occasion {
    /// A moment of the clock.
    At(Instant),
    /// The signal of a logout or a shutdown.
    SessionEnds,
}

/// Whether a terminal is due for a write. `last_output` is when the last output that its file
/// lacks arrived, or `None` when the file has all of it.
#[must_use]
pub(crate) fn is_due(last_output: Option<Instant>, occasion: Occasion) -> bool {
    let Some(last_output) = last_output else {
        return false;
    };
    match occasion {
        Occasion::At(now) => now >= last_output + QUIET,
        Occasion::SessionEnds => true,
    }
}

/// When the first of the terminals whose files lack the output that arrived at `last_outputs`
/// is due for a write.
#[must_use]
pub(crate) fn next_due(last_outputs: impl IntoIterator<Item = Option<Instant>>) -> Option<Instant> {
    last_outputs
        .into_iter()
        .flatten()
        .min()
        .map(|oldest| oldest + QUIET)
}

/// The name of the file of the shell `shell` of the shell host `host` in the folder
/// `terminals`. Every shell host of a user writes to that folder, one for each program path,
/// so the name holds the shell host's number, which the saved windows record with the shell.
#[must_use]
pub(crate) fn file_name(host: HostId, shell: ShellId) -> String {
    format!("{:016x}-{}", host.0, shell.0)
}

/// What the file of a terminal holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TerminalFile {
    /// When the shell host wrote it, to the second.
    pub(crate) saved: SystemTime,
    /// The terminal's scrollback and screen, as `Screens::text` gives them.
    pub(crate) text: Vec<u8>,
}

/// The first line of a file: JSON, so that a field can be added that an older Ruta ignores.
#[derive(Serialize, Deserialize)]
struct Header {
    /// `TerminalFile::saved` in seconds since the Unix epoch.
    saved: u64,
}

impl TerminalFile {
    /// The bytes of the file: the header on its first line, and the text after it.
    #[must_use]
    pub(crate) fn encode(&self) -> Vec<u8> {
        let saved = self
            .saved
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let header = serde_json::to_vec(&Header { saved })
            .expect("a struct of one number is always written as JSON");
        let mut bytes = Vec::with_capacity(header.len() + 1 + self.text.len());
        bytes.extend(header);
        bytes.push(b'\n');
        bytes.extend_from_slice(&self.text);
        bytes
    }

    /// The file that `bytes` hold, or `None` when they don't start with a header.
    // Only the tests read a file until a launch after a restart shows the text.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn decode(bytes: &[u8]) -> Option<TerminalFile> {
        let end = bytes.iter().position(|&byte| byte == b'\n')?;
        let header: Header = serde_json::from_slice(&bytes[..end]).ok()?;
        Some(TerminalFile {
            saved: SystemTime::UNIX_EPOCH + Duration::from_secs(header.saved),
            text: bytes[end + 1..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests;
