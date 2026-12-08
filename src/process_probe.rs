//! The process probe: what the system says of a batch of shells, with the same answer on every
//! platform. macOS and Linux ask each shell's terminal for its foreground process group, and
//! Windows takes one snapshot of the system's processes for all the shells. This module is in
//! the edge layer, and its children `unix` and `windows` hold the rules over what the system
//! told, in the pure core.

use std::path::PathBuf;

#[cfg(any(unix, test))]
mod unix;
#[cfg(any(windows, test))]
mod windows;

/// A shell that the probe asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProbedShell {
    /// The shell's process id.
    pub(crate) pid: u32,
    /// The folder the shell reported last through shell integration, else the folder it
    /// started in. Only Windows answers with it, because PowerShell's `Set-Location` doesn't
    /// change the working directory of its process (ADR 0005). `None` when no terminal shows
    /// the shell.
    pub(crate) told_folder: Option<PathBuf>,
}

/// What the probe found of one shell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answer {
    /// The command in the shell's foreground, or `None` while the shell is idle.
    pub(crate) foreground: Option<Foreground>,
    /// The working directory of the command in the foreground, else of the shell, on macOS and
    /// Linux. The shell's told folder on Windows.
    pub(crate) folder: Option<PathBuf>,
}

impl Answer {
    /// Whether the shell has a command in the foreground (`GLOSSARY.md`, Running terminal).
    /// macOS and Linux ask `unix::is_running`, which counts a command whose name is unknown.
    #[cfg(any(windows, test))]
    pub(crate) fn is_running(&self) -> bool {
        self.foreground.is_some()
    }
}

/// The command in a shell's foreground.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Foreground {
    /// The name of the command, as a title shows it.
    pub(crate) name: String,
    /// The process that leads the command's process group on macOS and Linux, and the
    /// shell's newest child on Windows. Its number names Claude Code's session file.
    pub(crate) pid: u32,
    /// The program file of the command with its links resolved, which macOS and Linux tell.
    /// Claude Code's process on macOS is named after its version, and its program file says
    /// what it is (`docs/facts.md`, Claude Code in Ruta and in tests). On Windows the name is
    /// the program file's name, so the probe gives `None`.
    pub(crate) program: Option<PathBuf>,
}

/// The answer for each of `shells`, in their order. On macOS and Linux each shell costs a few
/// system calls. On Windows one snapshot lists every process on the system and answers for all
/// the shells, so a caller with many shells asks once, off the main thread
/// (`docs/rust-standards.md`, Ownership and speed).
#[cfg(unix)]
pub(crate) fn probe(shells: &[ProbedShell]) -> Vec<Answer> {
    shells
        .iter()
        .map(|shell| unix::answer(&System, shell))
        .collect()
}

/// The answer for each of `shells`, in their order, from one snapshot of the system's
/// processes, so a caller with many shells asks once, off the main thread
/// (`docs/rust-standards.md`, Ownership and speed).
#[cfg(windows)]
pub(crate) fn probe(shells: &[ProbedShell]) -> Vec<Answer> {
    let pids: Vec<u32> = shells.iter().map(|shell| shell.pid).collect();
    let processes = crate::process::children_of(&pids);
    windows::answers(shells, processes.as_deref(), crate::process::started)
}

/// How many of `shells` have a command in the foreground (`GLOSSARY.md`, Running terminal),
/// with one question to the system for each shell.
#[cfg(unix)]
pub(crate) fn running_commands(shells: &[ProbedShell]) -> usize {
    shells
        .iter()
        .filter(|shell| unix::is_running(&System, shell))
        .count()
}

/// How many of `shells` have a command in the foreground (`GLOSSARY.md`, Running terminal),
/// from one snapshot of the system's processes.
#[cfg(windows)]
pub(crate) fn running_commands(shells: &[ProbedShell]) -> usize {
    probe(shells)
        .iter()
        .filter(|answer| answer.is_running())
        .count()
}

/// The name of the command in `shell`'s foreground, without the questions that the rest of
/// the answer needs, so the main thread can ask it.
#[cfg(unix)]
pub(crate) fn command_name(shell: &ProbedShell) -> Option<String> {
    unix::command_name(&System, shell)
}

/// The name of the command in `shell`'s foreground, from one snapshot of the system's
/// processes.
#[cfg(windows)]
pub(crate) fn command_name(shell: &ProbedShell) -> Option<String> {
    probe(std::slice::from_ref(shell))
        .pop()?
        .foreground
        .map(|foreground| foreground.name)
}

/// The folder of `shell`'s answer, without the questions that the rest of the answer needs.
/// The sidebar asks it often.
#[cfg(unix)]
pub(crate) fn folder(shell: &ProbedShell) -> Option<PathBuf> {
    unix::folder(&System, shell)
}

/// The folder of `shell`'s answer, its told folder, which needs no snapshot.
#[cfg(windows)]
pub(crate) fn folder(shell: &ProbedShell) -> Option<PathBuf> {
    shell.told_folder.clone()
}

/// The system of macOS and Linux, which `process` asks.
#[cfg(unix)]
struct System;

#[cfg(unix)]
impl unix::Processes for System {
    fn foreground_group(&self, pid: u32) -> Option<u32> {
        crate::process::foreground_group(pid).map(|group| group as u32)
    }

    fn group_command_name(&self, group: u32) -> Option<String> {
        crate::process::group_command_name(group as i32)
    }

    fn program_path(&self, pid: u32) -> Option<PathBuf> {
        crate::process::program_path(pid)
    }

    fn working_directory(&self, pid: u32) -> Option<PathBuf> {
        crate::process::working_directory(pid)
    }
}
