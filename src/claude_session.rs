//! Claude Code's session file, `sessions/<pid>.json` in its config folder, which names the
//! session that a Claude Code process runs, which terminals' sessions the shell host must
//! hear of, and the line that resumes a session in a new shell after a restart
//! (`docs/design.md`, Windows and quitting). This module is in the pure
//! core, and its child `file` reads the file.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::claude_settings;
use crate::command::Platform;
use crate::grid::TerminalId;

pub(crate) mod file;

/// The Claude Code session of each of a window's terminals, or `None` for a terminal whose
/// foreground runs no Claude Code with a session file.
pub(crate) type TerminalSessions = Vec<(TerminalId, Option<SessionId>)>;

/// The key of a session file that holds the session's id.
const SESSION_ID: &str = "sessionId";

/// The folder of Claude Code's session files in its config folder, which `CLAUDE_CONFIG_DIR`
/// moves (`docs/facts.md`, Claude Code in Ruta and in tests).
pub(crate) fn sessions_folder(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    claude_settings::config_folder(config_dir, home).join("sessions")
}

/// The id of a Claude Code session: letters, digits and dashes, as in a UUID. Ruta types the
/// id into a shell, which would read any other character as more than a word, so no other id
/// can be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionId(String);

impl SessionId {
    /// `id` as a session's id, or `None` when it is empty or has another character than a
    /// letter, a digit or a dash.
    pub(crate) fn new(id: &str) -> Option<SessionId> {
        let is_word = !id.is_empty()
            && id
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-');
        is_word.then(|| SessionId(id.to_owned()))
    }

    /// The id as it is typed into a shell.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The id of the session in the text of a session file, or `None` when the text isn't a JSON
/// object with a `sessionId` that `SessionId::new` takes.
// Any JSON value but a string holds no id.
#[allow(clippy::wildcard_enum_match_arm)]
pub(crate) fn session_id(text: &str) -> Option<SessionId> {
    match serde_json::from_str::<Value>(text).ok()?.get(SESSION_ID)? {
        Value::String(id) => SessionId::new(id),
        _ => None,
    }
}

/// The terminals of `sessions` whose Claude Code session differs from the one the shell host
/// was told last in `told`, with the new session. A terminal missing from `told` was never
/// told.
pub(crate) fn changed_sessions<'a>(
    told: &HashMap<TerminalId, Option<SessionId>>,
    sessions: &'a [(TerminalId, Option<SessionId>)],
) -> Vec<(TerminalId, Option<&'a SessionId>)> {
    sessions
        .iter()
        .filter(|(id, session)| told.get(id) != Some(session))
        .map(|(id, session)| (*id, session.as_ref()))
        .collect()
}

/// The line that resumes the Claude Code session `id`, with the platform's Enter key.
pub(crate) fn resume_line(id: &SessionId, platform: Platform) -> String {
    format!("claude --resume {}{}", id.as_str(), platform.enter())
}

#[cfg(test)]
mod tests;
