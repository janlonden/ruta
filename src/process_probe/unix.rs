//! The process probe's rules on macOS and Linux, over what the system tells of a shell's
//! terminal and its processes. This module is in the pure core: `Processes` is the system,
//! which `process_probe` answers with system calls and the tests with a snapshot.

use std::path::PathBuf;

use super::{Answer, Foreground, ProbedShell};

/// What the probe asks the system about processes.
pub(super) trait Processes {
    /// The process group in the foreground of the terminal of process `pid`, or `None` once
    /// the process is gone or has no terminal.
    fn foreground_group(&self, pid: u32) -> Option<u32>;
    /// The name of a live process in process group `group`: its leader's, or another
    /// member's once the leader has exited.
    fn group_command_name(&self, group: u32) -> Option<String>;
    /// The program file of process `pid` with its links resolved.
    fn program_path(&self, pid: u32) -> Option<PathBuf>;
    /// The working directory of process `pid`.
    fn working_directory(&self, pid: u32) -> Option<PathBuf>;
}

/// What `processes` tell of `shell`.
pub(super) fn answer(processes: &impl Processes, shell: &ProbedShell) -> Answer {
    let group = processes.foreground_group(shell.pid);
    let foreground = command_group(group, shell).and_then(|group| {
        Some(Foreground {
            name: processes.group_command_name(group)?,
            pid: group,
            program: processes.program_path(group),
        })
    });
    Answer {
        foreground,
        folder: folder_with(processes, shell, group),
    }
}

/// Whether `shell` has a command in the foreground (`GLOSSARY.md`, Running terminal), with one
/// question to the system. A command whose name the system won't tell counts too.
pub(super) fn is_running(processes: &impl Processes, shell: &ProbedShell) -> bool {
    command_group(processes.foreground_group(shell.pid), shell).is_some()
}

/// The name of the command in `shell`'s foreground, without the questions that the rest of
/// the answer needs.
pub(super) fn command_name(processes: &impl Processes, shell: &ProbedShell) -> Option<String> {
    command_group(processes.foreground_group(shell.pid), shell)
        .and_then(|group| processes.group_command_name(group))
}

/// The process group of the command in `shell`'s foreground, where `group` is the group in the
/// foreground of its terminal. The shell's own process group in the foreground means the shell
/// waits at its prompt. A shell that replaced itself with `exec` counts as idle too.
fn command_group(group: Option<u32>, shell: &ProbedShell) -> Option<u32> {
    group.filter(|&group| group != shell.pid)
}

/// The folder of `answer`, with fewer questions to the system.
pub(super) fn folder(processes: &impl Processes, shell: &ProbedShell) -> Option<PathBuf> {
    folder_with(processes, shell, processes.foreground_group(shell.pid))
}

/// The working directory of `group`, the process group in the foreground of `shell`'s
/// terminal, else of the shell. A shell whose process is gone has none, and its callers show
/// the home folder.
fn folder_with(
    processes: &impl Processes,
    shell: &ProbedShell,
    group: Option<u32>,
) -> Option<PathBuf> {
    group
        .and_then(|group| processes.working_directory(group))
        .or_else(|| processes.working_directory(shell.pid))
}

#[cfg(test)]
mod tests;
