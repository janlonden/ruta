//! The reading of the running Ruta's program file, which an install replaces. This file is in
//! the edge.

use std::path::Path;

use anyhow::Context;

use super::ProgramFile;

/// The modification time and size of the program file at `path`.
///
/// # Errors
///
/// When the file is missing or the system has no modification time for it.
pub(crate) fn read_program_file(path: &Path) -> anyhow::Result<ProgramFile> {
    let metadata = std::fs::metadata(path).context("reading the program file")?;
    Ok(ProgramFile {
        modified: metadata
            .modified()
            .context("reading the program file's time")?,
        size: metadata.len(),
    })
}
