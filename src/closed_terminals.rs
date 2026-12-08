//! The terminals that the close command ended in a window, which "Reopen closed terminal"
//! brings back, newest first (`docs/design.md`, Grid and terminals). A window keeps them in
//! memory only. This module is in the pure core.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::claude_session::SessionId;
use crate::grid::{GridSize, Rect};
use crate::shell_host::{above_new_shell, dim_line, local_day_and_minute};

/// How many closed terminals a window keeps.
const KEPT: usize = 10;

/// What a window keeps of a terminal that the close command ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClosedTerminal {
    /// The rectangle it covered on the grid, or before it was minimized.
    pub(crate) rect: Rect,
    /// The size of the grid that `rect` lay on.
    pub(crate) grid: GridSize,
    /// The rename.
    pub(crate) name: Option<String>,
    pub(crate) folder: PathBuf,
    /// The scrollback and the screen with their colors and styles, as `Screens::text` gives
    /// them.
    pub(crate) text: Vec<u8>,
    /// The Claude Code session that ran in it, which the new shell resumes.
    pub(crate) claude_session: Option<SessionId>,
    pub(crate) closed: SystemTime,
}

impl ClosedTerminal {
    /// What the terminal shows above its new shell: its old text, then the dim line
    /// "Reopened, closed at 10:31" with the local time of the close, which `utc_offset` gives
    /// in seconds east of UTC.
    #[must_use]
    pub(crate) fn reopened_text(&self, utc_offset: i64) -> Vec<u8> {
        let (_, minute) = local_day_and_minute(self.closed_seconds(), utc_offset);
        let line = dim_line(&format!(
            "Reopened, closed at {:02}:{:02}",
            minute / 60,
            minute % 60
        ));
        above_new_shell(&self.text, &line)
    }

    /// When the terminal closed, in seconds since the Unix epoch, or 0 for a clock set before
    /// it.
    #[must_use]
    pub(crate) fn closed_seconds(&self) -> u64 {
        self.closed
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }
}

/// The last closed terminals of a window, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClosedTerminals(Vec<ClosedTerminal>);

impl ClosedTerminals {
    /// These with `closed` as the newest, without the oldest when that makes more than
    /// `KEPT`.
    #[must_use]
    pub(crate) fn with(self, closed: ClosedTerminal) -> ClosedTerminals {
        let skipped = (self.0.len() + 1).saturating_sub(KEPT);
        ClosedTerminals(
            self.0
                .into_iter()
                .chain(std::iter::once(closed))
                .skip(skipped)
                .collect(),
        )
    }

    /// The terminal that a reopen brings back, or `None` when the window has none.
    pub(crate) fn newest(&self) -> Option<&ClosedTerminal> {
        self.0.last()
    }

    /// The newest closed terminal and the ones left without it, or `None` when the window
    /// has none.
    #[must_use]
    pub(crate) fn take_newest(mut self) -> Option<(ClosedTerminal, ClosedTerminals)> {
        let newest = self.0.pop()?;
        Some((newest, self))
    }
}

#[cfg(test)]
mod tests;
