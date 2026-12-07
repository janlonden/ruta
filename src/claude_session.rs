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

/// The key of a session file that holds the session's id.
const SESSION_ID: &str = "sessionId";

/// The folder of Claude Code's session files in its config folder, which `CLAUDE_CONFIG_DIR`
/// moves (`docs/facts.md`, Claude Code in Ruta and in tests).
pub(crate) fn sessions_folder(config_dir: Option<&OsStr>, home: &Path) -> PathBuf {
    claude_settings::config_folder(config_dir, home).join("sessions")
}

/// The id of the session in the text of a session file, or `None` when the text isn't a JSON
/// object with a `sessionId` that `is_session_id` takes.
pub(crate) fn session_id(text: &str) -> Option<String> {
    match serde_json::from_str::<Value>(text).ok()?.get(SESSION_ID)? {
        Value::String(id) if is_session_id(id) => Some(id.clone()),
        _ => None,
    }
}

/// Whether `id` can be a session's id: letters, digits and dashes, as in a UUID. Ruta types
/// the id into a shell, which would read any other character as more than a word.
pub(crate) fn is_session_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

/// The terminals of `sessions` whose Claude Code session differs from the one the shell host
/// was told last in `told`, with the new session. A terminal missing from `told` was never
/// told.
pub(crate) fn changed_sessions<'a>(
    told: &HashMap<TerminalId, Option<String>>,
    sessions: &'a [(TerminalId, Option<String>)],
) -> Vec<(TerminalId, Option<&'a str>)> {
    sessions
        .iter()
        .filter(|(id, session)| told.get(id) != Some(session))
        .map(|(id, session)| (*id, session.as_deref()))
        .collect()
}

/// The line that resumes the Claude Code session `id`, with the platform's Enter key.
pub(crate) fn resume_line(id: &str, platform: Platform) -> String {
    format!("claude --resume {id}{}", platform.enter())
}

#[cfg(test)]
mod tests;
