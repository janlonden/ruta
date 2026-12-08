//! The Claude Code session of each terminal, which the shell host writes to the terminal's file
//! so that a launch after a restart resumes it (`docs/design.md`, Windows and quitting). At each
//! round of the status poll the window reads the session file of every Claude Code in a
//! terminal's foreground off the main thread. This module is in the shell.

use std::path::{Path, PathBuf};

use gpui::{App, Global};

use crate::claude_session::{self, SessionId, file};
use crate::grid::TerminalId;
use crate::process_probe::Answer;
use crate::status_poll;

/// The folder of Claude Code's session files. Without it the window reads no session, as in
/// most tests.
struct SessionsFolder(PathBuf);

impl Global for SessionsFolder {}

/// Finds the folder of Claude Code's session files from `CLAUDE_CONFIG_DIR` or the home folder.
pub(crate) fn find_claude_sessions(cx: &mut App) {
    let config_dir = std::env::var_os(crate::claude_settings::CONFIG_DIR);
    let folder = claude_session::sessions_folder(config_dir.as_deref(), &super::home_folder());
    set_claude_sessions_folder(folder, cx);
}

/// Reads the sessions from the files in `folder`. The window tests call it with a scratch
/// folder.
pub(crate) fn set_claude_sessions_folder(folder: PathBuf, cx: &mut App) {
    cx.set_global(SessionsFolder(folder));
}

/// The folder of Claude Code's session files, or `None` when the window reads none.
pub(super) fn sessions_folder(cx: &App) -> Option<PathBuf> {
    Some(cx.try_global::<SessionsFolder>()?.0.clone())
}

/// The session of the Claude Code in the foreground of each terminal of `found`, from its
/// file in `folder`, or `None` for a terminal that runs something else or nothing.
pub(super) fn read(
    folder: &Path,
    found: &[(TerminalId, Answer)],
) -> Vec<(TerminalId, Option<SessionId>)> {
    found
        .iter()
        .map(|(id, answer)| {
            let session = status_poll::claude_code(answer).and_then(|pid| file::read(folder, pid));
            (*id, session)
        })
        .collect()
}
