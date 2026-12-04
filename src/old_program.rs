//! Deletes the `ruta.exe.old` and `ruta.exe.old-<n>` files that `install.ps1` leaves beside
//! `ruta.exe` when it updates a running Ruta on Windows (`docs/design.md`, Updates). This file
//! is in the edge.

use std::ffi::OsStr;
use std::path::Path;

/// The name that `install.ps1` gives the `ruta.exe` it renames. When a file of that name is
/// still running, the script adds `-` and a number.
const NAME: &str = "ruta.exe.old";

/// Deletes the old programs beside the running program, when there are any.
pub fn remove_beside_program() {
    // Without the program's path there is no folder to clean, and the files only take space.
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    if let Some(folder) = program.parent() {
        remove(folder);
    }
}

/// Deletes the old programs in `folder`, when there are any.
fn remove(folder: &Path) {
    // A folder that can't be read has nothing this launch can delete.
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if is_old_program(&entry.file_name()) {
            // A file that an older Ruta still runs from stays until a later launch deletes it.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether `name` is `ruta.exe.old`, or `ruta.exe.old-` and a number.
fn is_old_program(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    match name.strip_prefix(NAME) {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix('-')
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())),
        None => false,
    }
}

#[cfg(test)]
mod tests;
