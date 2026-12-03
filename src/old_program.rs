//! Deletes the `ruta.exe.old` that `install.ps1` leaves beside `ruta.exe` when it updates a
//! running Ruta on Windows (`docs/design.md`, Updates). This file is in the edge.

use std::path::Path;

/// The name that `install.ps1` gives the `ruta.exe` it renames.
const NAME: &str = "ruta.exe.old";

/// Deletes the `ruta.exe.old` beside the running program, when there is one.
pub fn remove_beside_program() {
    // Without the program's path there is no folder to clean, and the file only takes space.
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    if let Some(folder) = program.parent() {
        remove(folder);
    }
}

/// Deletes the `ruta.exe.old` in `folder`, when there is one.
fn remove(folder: &Path) {
    // A missing file needs nothing. A file that an older Ruta still runs from stays until a
    // later launch deletes it.
    let _ = std::fs::remove_file(folder.join(NAME));
}

#[cfg(test)]
mod tests;
