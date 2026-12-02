//! The choice of a Windows shell's command among its child processes. This module is in the
//! pure core, and `process.rs` in the edge lists the children.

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

/// The newest child of a shell that started at `shell_started`, or `None` while the shell
/// runs nothing. A child that has exited doesn't count. Windows reuses process ids, so a
/// process that started before the shell is the child of an earlier process with the
/// shell's id, and doesn't count either.
#[must_use]
pub(crate) fn newest_live_child(shell_started: Option<u64>, children: &[Child]) -> Option<&Child> {
    children
        .iter()
        .filter(|child| child.threads > 0)
        .filter(|child| match (shell_started, child.started) {
            (Some(shell), Some(child)) => child >= shell,
            _ => true,
        })
        .max_by_key(|child| child.started)
}

#[cfg(test)]
mod tests;
