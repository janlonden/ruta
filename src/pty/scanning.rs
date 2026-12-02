//! A PTY whose output passes through a `FolderScanner` on its way to the terminal state.
//! vte 0.15 parses neither OSC 7 nor OSC 9;9, and alacritty's `EventLoop` owns the parser, so
//! the scan happens in the reader that the event loop reads from (ADR 0005). This module is in
//! the edge layer.

use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use polling::{Event, PollMode, Poller};

use crate::shell_integration::FolderScanner;

/// The last folder that a shell reported through shell integration, shared between the
/// reader thread and the `Pty`.
#[derive(Clone, Default)]
pub(super) struct ReportedFolder(Arc<Mutex<Option<PathBuf>>>);

impl ReportedFolder {
    /// The last folder reported, or `None` before the first report.
    #[cfg(any(windows, test))]
    pub(super) fn get(&self) -> Option<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, folder: PathBuf) {
        // A thread that panicked while it held the lock left a whole `Option` behind, so the
        // value is still good.
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(folder);
    }
}

/// alacritty's PTY with a reader that scans the output for the folder.
pub(super) struct ScanningPty {
    pty: tty::Pty,
    scanner: FolderScanner,
    folder: ReportedFolder,
}

impl ScanningPty {
    /// `pty` with a reader that writes each folder its output reports into `folder`.
    pub(super) fn new(pty: tty::Pty, folder: ReportedFolder) -> ScanningPty {
        ScanningPty {
            pty,
            scanner: FolderScanner::default(),
            folder,
        }
    }
}

impl Read for ScanningPty {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.pty.reader().read(buffer)?;
        if let Some(folder) = self.scanner.scan(&buffer[..read]) {
            self.folder.set(folder);
        }
        Ok(read)
    }
}

impl EventedReadWrite for ScanningPty {
    type Reader = ScanningPty;
    type Writer = <tty::Pty as EventedReadWrite>::Writer;

    unsafe fn register(
        &mut self,
        poller: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: the sources are the inner PTY's, which lives as long as this wrapper, and
        // the event loop's promise that this wrapper outlives the registration passes on.
        unsafe { self.pty.register(poller, interest, mode) }
    }

    fn reregister(
        &mut self,
        poller: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.reregister(poller, interest, mode)
    }

    fn deregister(&mut self, poller: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poller)
    }

    fn reader(&mut self) -> &mut ScanningPty {
        self
    }

    fn writer(&mut self) -> &mut Self::Writer {
        self.pty.writer()
    }
}

impl EventedPty for ScanningPty {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for ScanningPty {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}
