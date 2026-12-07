//! The Claude Code session of each terminal, which the shell host writes to the terminal's file
//! so that a launch after a restart resumes it (`docs/design.md`, Windows and quitting). At each
//! poll the window reads the session file of every Claude Code in a terminal's foreground off
//! the main thread, and tells the shell host when a terminal's session changed. This module is
//! in the shell.

use std::path::PathBuf;

use gpui::{App, AsyncWindowContext, Global, WeakEntity};

use super::RutaWindow;
use crate::claude_bell::offer;
use crate::claude_session::{self, file};
use crate::grid::TerminalId;
use crate::pty::Foreground;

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

/// The process of the Claude Code in each terminal's foreground, or `None` for a terminal
/// that runs something else or nothing.
pub(super) type ClaudeCodes = Vec<(TerminalId, Option<u32>)>;

impl RutaWindow {
    /// The process of the Claude Code in the foreground of each terminal of `foregrounds`.
    pub(super) fn claude_codes(
        &self,
        foregrounds: &[(TerminalId, Option<Foreground>)],
        cx: &App,
    ) -> ClaudeCodes {
        foregrounds
            .iter()
            .map(|(id, foreground)| {
                let pid = foreground
                    .as_ref()
                    .filter(|foreground| self.runs_claude_code(*id, &foreground.name, cx))
                    .map(|foreground| foreground.pid);
                (*id, pid)
            })
            .collect()
    }

    /// Whether terminal `id`, with `command` in the foreground, runs Claude Code.
    pub(super) fn runs_claude_code(&self, id: TerminalId, command: &str, cx: &App) -> bool {
        let program = self
            .terminal(id)
            .and_then(|view| view.read(cx).pty().foreground_program());
        offer::is_claude_code(command, program.as_deref())
    }

    /// Tells the shell host the session of each terminal in `sessions` that differs from the
    /// one it was told last, and forgets the terminals that closed.
    fn record_claude_sessions(&mut self, sessions: Vec<(TerminalId, Option<String>)>, cx: &App) {
        for (id, session) in &sessions {
            if self.claude_sessions.get(id) == Some(session) {
                continue;
            }
            if let Some(view) = self.terminal(*id) {
                view.read(cx)
                    .pty()
                    .record_claude_session(session.as_deref());
            }
        }
        self.claude_sessions = sessions.into_iter().collect();
    }
}

/// Reads the session of each Claude Code in `claude_codes` off the main thread, and tells the
/// shell host what changed. Claude Code writes its file a moment after it starts, so each
/// poll reads the file again, which also catches an id that changes while the process runs.
/// Fails once the window has closed.
pub(super) async fn record_claude_sessions(
    this: &WeakEntity<RutaWindow>,
    claude_codes: ClaudeCodes,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    let Some(folder) = cx.update(|_, cx| Some(cx.try_global::<SessionsFolder>()?.0.clone()))?
    else {
        return Ok(());
    };
    let sessions = if claude_codes.iter().any(|(_, pid)| pid.is_some()) {
        cx.background_executor()
            .spawn(async move {
                claude_codes
                    .into_iter()
                    .map(|(id, pid)| (id, pid.and_then(|pid| file::read(&folder, pid))))
                    .collect()
            })
            .await
    } else {
        claude_codes.into_iter().map(|(id, _)| (id, None)).collect()
    };
    this.update(cx, |this, cx| this.record_claude_sessions(sessions, cx))
}
