//! The file of the frames that `RUTA_BENCH` names. This module is in the edge layer: it makes
//! the file and writes the lines of `bench/line.rs` to it.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::Context;

use super::line::{FirstFrame, Frame};

/// Room for the line of the first frame and the line of a frame, so the buffer never grows.
const LINES_CAPACITY: usize = 128;

/// The open file of the frames.
pub(super) struct FrameLog {
    file: File,
    /// The lines of one frame. It lives as long as the log, so a frame allocates nothing
    /// (`docs/rust-standards.md`, Ownership and speed).
    lines: Vec<u8>,
    first_frame_written: bool,
}

impl FrameLog {
    /// Makes or empties the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns the error of the file system when the file can't be made.
    pub(super) fn create(path: &Path) -> anyhow::Result<Self> {
        let file = File::create(path).with_context(|| format!("making {}", path.display()))?;
        Ok(Self {
            file,
            lines: Vec::with_capacity(LINES_CAPACITY),
            first_frame_written: false,
        })
    }

    /// Writes the time of a frame that took `took`, after the end of the first frame when it
    /// is the first.
    pub(super) fn write_frame(&mut self, took: Duration) {
        // A failed write leaves a gap that the bench's count of frames shows, and the app has
        // nothing better to do with it.
        let _ = self.write_lines(took);
    }

    fn write_lines(&mut self, took: Duration) -> io::Result<()> {
        self.lines.clear();
        if !self.first_frame_written {
            self.first_frame_written = true;
            // A clock before the epoch can't happen on a machine that runs the bench.
            let since_epoch = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            write!(self.lines, "{}", FirstFrame(since_epoch))?;
        }
        write!(self.lines, "{}", Frame(took))?;
        self.file.write_all(&self.lines)
    }
}
