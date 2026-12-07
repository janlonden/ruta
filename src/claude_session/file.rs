//! Reads Claude Code's session files. This module is in the edge layer.

use std::path::Path;

use super::SessionId;

/// The id of the session that the Claude Code process `pid` runs, from its file in the folder
/// `sessions`, or `None` when the file is missing or names no session.
pub(crate) fn read(sessions: &Path, pid: u32) -> Option<SessionId> {
    // A file that can't be read names no session, and the next poll reads it again.
    let text = std::fs::read_to_string(sessions.join(format!("{pid}.json"))).ok()?;
    super::session_id(&text)
}
