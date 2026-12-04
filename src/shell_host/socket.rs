//! Where the socket of a shell host is. This module is in the pure core.

use std::path::{Path, PathBuf};

/// The folder of the sockets inside the folder of the saved windows. Only its owner can open
/// it, because a connection can type into every shell (ADR 0008).
const FOLDER: &str = "shell-hosts";

/// The socket of the shell host of `program`, the path of the running program, in
/// `saved_folder`, the folder of the saved windows. Each program path has its own shell host,
/// so a build in `target/release` and the installed Ruta don't share shells. The name is a
/// hash that no Rust release changes, so an updated Ruta finds the shell host of the one
/// before it.
pub(crate) fn path(saved_folder: &Path, program: &Path) -> PathBuf {
    let hash = program
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    saved_folder.join(FOLDER).join(format!("{hash:016x}"))
}

#[cfg(test)]
mod tests;
