//! The terminal state of one shell as a window's connection feeds it: the shell's output, the
//! state that the shell host sends when the window attaches the shell, and the end of a
//! synchronized update that timed out. This module is in the edge layer.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use futures::channel::mpsc::UnboundedReceiver;

use crate::pty::{Event, Listener, ReportedCommands, ReportedFolder, Size, new_term};
use crate::shell_integration::CommandMarkScanner;

/// The terminal state of one shell, the parser that writes its output into it, the last
/// folder the shell reported and what its OSC 133 marks reported.
pub(crate) struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
    folder: ReportedFolder,
    command_marks: CommandMarkScanner,
    commands: ReportedCommands,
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
            command_marks: CommandMarkScanner::default(),
            commands: ReportedCommands::default(),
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

    /// What the shell's OSC 133 marks reported, which the view reads while the feed sets it.
    pub(crate) fn reported_commands(&self) -> ReportedCommands {
        self.commands.clone()
    }

    /// Keeps `folder`, which the shell reported through shell integration.
    pub(crate) fn set_folder(&self, folder: PathBuf) {
        self.folder.set(folder);
    }

    /// Parses `bytes` into the terminal state, keeps what their OSC 133 marks report, and asks
    /// the view to draw it, unless every byte waits in a synchronized update.
    pub(crate) fn advance(&mut self, bytes: &[u8]) {
        let marks = self.command_marks.scan(bytes);
        if !marks.is_empty() {
            self.commands.add(&marks, Instant::now());
        }
        self.parser.advance(&mut *self.term.lock(), bytes);
        if self.parser.sync_bytes_count() < bytes.len() {
            self.listener.send_event(Event::Wakeup);
        }
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Parses the state of the shell host's terminal, the escape sequences that rebuild it,
    /// and rings the bell that rang in output that no window received (`docs/design.md`,
    /// Windows and quitting). The state asks no query, so no reply goes to the program.
    pub(crate) fn replay(&mut self, state: &[u8], bell: bool) {
        self.parser.advance(&mut *self.term.lock(), state);
        if bell {
            self.listener.send_event(Event::Bell);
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
