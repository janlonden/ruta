//! The process probe's rules on Windows, over one snapshot of the system's processes: a
//! shell's command is its newest live child. This module is in the pure core, and `process.rs`
//! in the edge takes the snapshot.

use super::{Answer, Foreground, ProbedShell};
use crate::shell_program::program_name;

/// A child process of a shell, as a snapshot of the system's processes lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Child {
    /// The number of threads. It is zero once the process has exited and an open handle
    /// keeps it in the snapshot.
    pub(crate) threads: u32,
    /// When the process started, in the system's ticks of 100 nanoseconds, or `None` when the
    /// system won't say.
    pub(crate) started: Option<u64>,
    /// The file name of its program, such as `PING.EXE`.
    pub(crate) name: String,
}

/// A process in a snapshot of the system's processes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Process {
    /// The process id.
    pub(crate) pid: u32,
    /// The process id of its parent.
    pub(crate) parent: u32,
    /// What the choice of a shell's command reads of the process.
    pub(crate) child: Child,
}

impl AsRef<Child> for Child {
    fn as_ref(&self) -> &Child {
        self
    }
}

impl AsRef<Child> for Process {
    fn as_ref(&self) -> &Child {
        &self.child
    }
}

/// The answer for each of `shells` from `processes`, one snapshot of the system's processes,
/// in their order. `started` tells when a shell started. Without a snapshot every shell is
/// idle. Windows has no foreground process group, so a child in the background, such as one
/// that `Start-Process` started, counts too (`docs/design.md`, Titles and marks).
pub(super) fn answers(
    shells: &[ProbedShell],
    processes: Option<&[Process]>,
    started: impl Fn(u32) -> Option<u64>,
) -> Vec<Answer> {
    let newest = match processes {
        Some(processes) => {
            let shell_processes: Vec<ShellProcess> = shells
                .iter()
                .map(|shell| ShellProcess {
                    pid: shell.pid,
                    started: started(shell.pid),
                })
                .collect();
            newest_live_children(&shell_processes, processes)
        }
        None => vec![None; shells.len()],
    };
    shells
        .iter()
        .zip(newest)
        .map(|(shell, child)| Answer {
            foreground: child.map(|child| Foreground {
                name: program_name(&child.child.name).to_owned(),
                pid: child.pid,
                program: None,
            }),
            folder: shell.told_folder.clone(),
        })
        .collect()
}

/// A shell that Ruta started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShellProcess {
    /// The process id.
    pid: u32,
    /// When the shell started, in the system's ticks of 100 nanoseconds, or `None` when the
    /// system won't say.
    started: Option<u64>,
}

/// The newest live child of each of `shells`, in their order, from one snapshot of the
/// system's processes. Each terminal's own snapshot would list every process on the system
/// once per terminal and status tick.
#[must_use]
fn newest_live_children<'a>(
    shells: &[ShellProcess],
    processes: &'a [Process],
) -> Vec<Option<&'a Process>> {
    shells
        .iter()
        .map(|shell| {
            // The System Idle Process has the id 0 and calls 0 its parent.
            let children = processes
                .iter()
                .filter(|process| process.parent == shell.pid && process.pid != shell.pid);
            newest_live_child(shell.started, children)
        })
        .collect()
}

/// The newest of `children`, the children of a shell that started at `shell_started`, each a
/// `Child` or a `Process` that holds one, or `None` while the shell runs nothing. A child that
/// has exited doesn't count. Windows reuses process ids, so a process that started before the
/// shell is the child of an earlier process with the shell's id, and doesn't count either.
#[must_use]
fn newest_live_child<'a, T: AsRef<Child> + 'a>(
    shell_started: Option<u64>,
    children: impl IntoIterator<Item = &'a T>,
) -> Option<&'a T> {
    children
        .into_iter()
        .filter(|child| child.as_ref().threads > 0)
        .filter(|child| match (shell_started, child.as_ref().started) {
            (Some(shell), Some(child)) => child >= shell,
            _ => true,
        })
        .max_by_key(|child| child.as_ref().started)
}

#[cfg(test)]
mod tests;
