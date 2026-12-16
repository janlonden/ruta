//! What each restored terminal needs at its start, from the list of the running shells and the
//! terminal files that a launch read. This module is in the pure core.

use std::collections::HashMap;

use super::{RestoredWindow, TerminalStart};
use crate::shell_host::{ListedShell, RestoredShell, RunningShells, ShellId};

/// What a restored terminal starts with, as its window needs it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReadyStart {
    /// A shell that the shell host listed as running.
    Running(ListedShell),
    /// A new shell, below the restored text and with the Claude Code session of the terminal
    /// file, if the terminal has one.
    New(RestoredShell),
}

/// The names of the terminal files that a launch reads for the terminals of `windows`.
pub(crate) fn files_to_read(windows: &[RestoredWindow]) -> Vec<String> {
    windows
        .iter()
        .flat_map(|window| &window.restored.terminals)
        .filter_map(|terminal| match &terminal.start {
            TerminalStart::Running(_) => None,
            TerminalStart::New { terminal_file } => terminal_file.clone(),
        })
        .collect()
}

/// `windows` with what each terminal needs at its start: its row of `running`, the list that
/// the windows were restored with, or what `files` holds of its terminal file. A terminal
/// without a file in `files` starts empty.
pub(crate) fn ready(
    windows: Vec<RestoredWindow>,
    running: Option<&RunningShells>,
    mut files: HashMap<String, RestoredShell>,
) -> Vec<RestoredWindow<ReadyStart>> {
    let listed = |shell: ShellId| {
        running?
            .shells
            .iter()
            .find(|listed| listed.shell == shell)
            .cloned()
    };
    windows
        .into_iter()
        .map(|window| RestoredWindow {
            restored: window.restored.with_starts(|start| match start {
                TerminalStart::Running(shell) => listed(shell).map(ReadyStart::Running),
                TerminalStart::New { terminal_file } => Some(ReadyStart::New(
                    terminal_file
                        .and_then(|name| files.remove(&name))
                        .unwrap_or_default(),
                )),
            }),
            bounds: window.bounds,
            sidebar: window.sidebar,
        })
        .collect()
}

#[cfg(test)]
mod tests;
