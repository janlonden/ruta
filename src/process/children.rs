//! The choice of a Windows shell's command among its child processes. This module is in the
//! pure core, and `process.rs` in the edge lists the processes.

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

/// A shell that Ruta started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellProcess {
    /// The process id.
    pub(crate) pid: u32,
    /// When the shell started, in the system's ticks of 100 nanoseconds, or `None` when the
    /// system won't say.
    pub(crate) started: Option<u64>,
}

/// The newest live child of each of `shells`, in their order, from one snapshot of the
/// system's processes. Each terminal's own snapshot would list every process on the system
/// once per terminal and status tick.
#[must_use]
pub(crate) fn newest_live_children<'a>(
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
            let newest = newest_live_child(
                shell.started,
                children.clone().map(|process| &process.child),
            )?;
            // The process whose child it is, and not one with an equal child.
            children
                .clone()
                .find(|process| std::ptr::eq(&raw const process.child, newest))
        })
        .collect()
}

/// The newest child of a shell that started at `shell_started`, or `None` while the shell
/// runs nothing. A child that has exited doesn't count. Windows reuses process ids, so a
/// process that started before the shell is the child of an earlier process with the
/// shell's id, and doesn't count either.
#[must_use]
pub(crate) fn newest_live_child<'a>(
    shell_started: Option<u64>,
    children: impl IntoIterator<Item = &'a Child>,
) -> Option<&'a Child> {
    children
        .into_iter()
        .filter(|child| child.threads > 0)
        .filter(|child| match (shell_started, child.started) {
            (Some(shell), Some(child)) => child >= shell,
            _ => true,
        })
        .max_by_key(|child| child.started)
}

#[cfg(test)]
mod tests;
