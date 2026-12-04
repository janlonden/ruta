//! The terminal state of one shell as a window's connection feeds it: the shell's output, the
//! replay of its kept output, and the end of a synchronized update that timed out. This module
//! is in the edge layer.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use futures::channel::mpsc::UnboundedReceiver;

use crate::pty::{Event, Listener, Replaying, ReportedFolder, Size, new_term};

/// The terminal state of one shell, the parser that writes its output into it, and the last
/// folder the shell reported.
pub(crate) struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
    folder: ReportedFolder,
}

impl Feed {
    /// A new terminal state of `size`, and the receiver of its events.
    pub(crate) fn new(size: Size) -> (Feed, UnboundedReceiver<Event>) {
        let (listener, events) = Listener::new();
        let feed = Feed {
            term: Arc::new(FairMutex::new(new_term(size, listener.clone()))),
            listener,
            parser: Processor::new(),
            folder: ReportedFolder::default(),
        };
        (feed, events)
    }

    /// The terminal state, which the view draws while the feed writes into it.
    pub(crate) fn term(&self) -> Arc<FairMutex<Term<Listener>>> {
        Arc::clone(&self.term)
    }

    /// The last folder that the shell reported, which the view reads while the feed sets it.
    /// macOS and Linux ask the system for the folder, so only Windows reads it outside the
    /// tests.
    #[cfg(any(windows, test))]
    pub(crate) fn reported_folder(&self) -> ReportedFolder {
        self.folder.clone()
    }

    /// Keeps `folder`, which the shell reported through shell integration.
    pub(crate) fn set_folder(&self, folder: PathBuf) {
        self.folder.set(folder);
    }

    /// Parses `bytes` into the terminal state and asks the view to draw it, unless every byte
    /// waits in a synchronized update.
    pub(crate) fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut *self.term.lock(), bytes);
        if self.parser.sync_bytes_count() < bytes.len() {
            self.listener.send_event(Event::Wakeup);
        }
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Parses the kept output of a shell, of which the bytes from `unreceived` on reached no
    /// window, with the replies to queries and the bells that a window saw dropped.
    pub(crate) fn replay(&mut self, bytes: &[u8], unreceived: usize) {
        let (received, unreceived) = bytes.split_at(unreceived.min(bytes.len()));
        {
            let mut term = self.term.lock();
            self.listener.set_replaying(Replaying::Received);
            self.parser.advance(&mut *term, received);
            self.listener.set_replaying(Replaying::Unreceived);
            self.parser.advance(&mut *term, unreceived);
            // A replay that ends inside a synchronized update shows what it held, with its
            // replies dropped too.
            if self.sync_deadline().is_some() {
                self.parser.stop_sync(&mut *term);
            }
            self.listener.set_replaying(Replaying::No);
        }
        self.listener.send_event(Event::Wakeup);
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    pub(crate) fn end_sync(&mut self) {
        self.parser.stop_sync(&mut *self.term.lock());
        self.listener.send_event(Event::Wakeup);
    }

    /// Tells the view that the shell exited after its last output, as alacritty's `EventLoop`
    /// does.
    pub(crate) fn exit(&self) {
        self.listener.send_event(Event::Exit);
    }
}
