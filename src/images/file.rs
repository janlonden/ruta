//! Reads the file of a transmission by file or by temporary file of Kitty's graphics protocol,
//! for the shell host, and deletes a temporary file afterwards. This module is in the edge
//! layer.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::kitty::FileRequest;
use super::store::LIMIT;

/// The folders whose files a program may not hand the terminal, because reading them can
/// block or has effects.
const REFUSED: [&str; 3] = ["/proc", "/sys", "/dev"];

/// The text that a temporary file's path must hold before the terminal deletes it, as the
/// protocol asks.
const TEMPORARY_MARK: &str = "tty-graphics-protocol";

/// The bytes that `request` names, or `None` when the file isn't a regular file, lies in a
/// refused folder, or can't be read. A temporary file in a temporary folder whose path holds
/// the protocol's mark is deleted after the read.
pub(crate) fn read(request: &FileRequest) -> Option<Vec<u8>> {
    let path = &request.path;
    if REFUSED.iter().any(|folder| path.starts_with(folder)) {
        return None;
    }
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(request.offset)).ok()?;
    let most = match request.size {
        0 => LIMIT as u64,
        size => size.min(LIMIT as u64),
    };
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes).ok()?;
    if request.temporary && is_deletable(path) {
        // A file that stays behind takes some space in a temporary folder, which the system
        // empties, and the image shows either way.
        let _ = std::fs::remove_file(path);
    }
    Some(bytes)
}

/// Whether the terminal may delete the temporary file at `path`.
fn is_deletable(path: &Path) -> bool {
    let in_temporary_folder = [std::env::temp_dir(), "/tmp".into(), "/dev/shm".into()]
        .iter()
        .flat_map(|folder| [folder.clone(), folder.canonicalize().unwrap_or_default()])
        .any(|folder| !folder.as_os_str().is_empty() && path.starts_with(folder));
    in_temporary_folder && path.to_string_lossy().contains(TEMPORARY_MARK)
}
