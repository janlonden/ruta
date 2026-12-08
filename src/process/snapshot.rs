//! The processes that a snapshot of the system's processes lists on Windows, which
//! `process.rs` takes and the process probe's rules read. This module is in the pure core.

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
