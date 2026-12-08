//! The folders that a shell's prompt prints in OSC 7 and OSC 9;9 sequences. Only Windows reads
//! a shell's folder from its output, and the tests of the reports run on every platform. This
//! module is in the pure core.

use std::path::PathBuf;

use crate::osc::{Sequence, Sequences};
use crate::percent_decoding::percent_decoded;

/// Finds the folders that shell integration prints in a terminal's output, which arrives in
/// reads of any length.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FolderScanner {
    sequences: Sequences,
}

impl Default for FolderScanner {
    fn default() -> FolderScanner {
        FolderScanner {
            sequences: Sequences::keeping(&[b"7", b"9"]),
        }
    }
}

impl FolderScanner {
    /// The last folder that `output` reports, or `None` when it reports none.
    // Every byte of a terminal's output passes through here, so the scanner keeps its buffer
    // from read to read instead of returning a new scanner.
    pub(crate) fn scan(&mut self, output: &[u8]) -> Option<PathBuf> {
        output.iter().fold(None, |last, &byte| {
            self.sequences.step(byte).and_then(folder).or(last)
        })
    }
}

/// The folder of a complete OSC sequence. A cut sequence reports none, because its path is
/// cut too.
fn folder(sequence: Sequence) -> Option<PathBuf> {
    let sequence = match sequence {
        Sequence::Whole(sequence) => sequence,
        Sequence::Cut(_) => return None,
    };
    let path = match sequence {
        [b'7', b';', url @ ..] => file_url_path(url)?,
        [b'9', b';', b'9', b';', path @ ..] => windows_path(path)?,
        _ => return None,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The percent-decoded path of a `file://host/path` URL. A Windows path comes as
/// `/C:/Users`, and the drive goes first.
fn file_url_path(url: &[u8]) -> Option<String> {
    let after_scheme = url.strip_prefix(b"file://")?;
    let path_start = after_scheme.iter().position(|&byte| byte == b'/')?;
    let path = &after_scheme[path_start..];
    let path = match path {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &path[1..],
        _ => path,
    };
    String::from_utf8(percent_decoded(path)).ok()
}

/// The path of an OSC 9;9 sequence, which Windows Terminal's documentation writes in quotes.
fn windows_path(path: &[u8]) -> Option<String> {
    let unquoted = path
        .strip_prefix(b"\"")
        .and_then(|path| path.strip_suffix(b"\""))
        .unwrap_or(path);
    String::from_utf8(unquoted.to_vec()).ok()
}
