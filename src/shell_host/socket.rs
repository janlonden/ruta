//! Where the socket or the named pipe of a shell host is, and who may open the pipe. This
//! module is in the pure core.

use std::path::{Path, PathBuf};

/// The folder of the sockets inside the folder of the saved windows. Only its owner can open
/// it, because a connection can type into every shell (ADR 0008).
#[cfg(any(unix, test))]
const FOLDER: &str = "shell-hosts";

/// The socket of the shell host of `program`, the path of the running program, in
/// `saved_folder`, the folder of the saved windows. Each program path has its own shell host,
/// so a build in `target/release` and the installed Ruta don't share shells. The name is a
/// hash that no Rust release changes, so an updated Ruta finds the shell host of the one
/// before it.
#[cfg(any(unix, test))]
pub(crate) fn path(saved_folder: &Path, program: &Path) -> PathBuf {
    saved_folder
        .join(FOLDER)
        .join(format!("{:016x}", hash(program)))
}

/// The folder of the startup files that zsh, bash and fish read for shell integration (ADR
/// 0013), next to the shell host's socket `socket`, in the folder that only its owner can
/// open. Each program path has its own, so a build and the installed Ruta don't write over
/// each other's files.
#[cfg(unix)]
pub(crate) fn startup_files(socket: &Path) -> PathBuf {
    let mut folder = socket.as_os_str().to_owned();
    folder.push(".shell-integration");
    PathBuf::from(folder)
}

/// The named pipe of the shell host of `program`, the path of the running program, for the
/// user `sid` on Windows. Every user of the machine shares the namespace of pipes, so the name
/// has the user's SID as well as the hash that `path` gives the socket.
#[cfg(any(windows, test))]
pub(crate) fn pipe(program: &Path, sid: &str) -> PathBuf {
    PathBuf::from(format!(
        r"\\.\pipe\ruta-shell-host-{sid}-{:016x}",
        hash(program)
    ))
}

/// The security descriptor, in the system's SDDL, of a named pipe that only the user `sid`
/// can open: one entry that gives that user every right, and no rights inherited from
/// elsewhere (ADR 0008).
#[cfg(any(windows, test))]
pub(crate) fn pipe_security(sid: &str) -> String {
    format!("D:P(A;;GA;;;{sid})")
}

/// The security descriptor, in the system's SDDL, of a folder that only the user `sid` can
/// open: one entry that gives that user every right to the folder and to the folders and files
/// made in it, and no rights inherited from elsewhere.
#[cfg(any(windows, test))]
pub(crate) fn folder_security(sid: &str) -> String {
    format!("D:P(A;OICI;FA;;;{sid})")
}

/// The FNV-1a hash of the bytes of `program`.
fn hash(program: &Path) -> u64 {
    program
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[cfg(test)]
mod tests;
