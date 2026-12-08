//! The terminal state of one shell as a window's connection feeds it: the shell's output, the
//! state that the shell host sends when the window attaches the shell, and the end of a
//! synchronized update that timed out. This module is in the edge layer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use futures::channel::mpsc::UnboundedReceiver;

use crate::images::{self, Forwarding, Images};
use crate::locking::lock;
use crate::notification_sequence::NotificationScanner;
use crate::pty::{Event, FeedEvent, Listener, ReportedCommands, ReportedFolder, new_term};
use crate::shell_integration::CommandMarkScanner;
use crate::terminal_size::Size;

/// The terminal state of one shell, its images, the parsers that read its output, the last
/// folder the shell reported and what its OSC 133 marks reported.
pub(crate) struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    images: Arc<Mutex<Images>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
    /// Finds the notification sequences, which alacritty's parser ignores. The shell host's
    /// `ParsedTerminal` scans the same bytes in its own process, for the ones that no window
    /// receives, and sends no text, so this scan finds the text that the window posts.
    notifications: NotificationScanner,
    folder: ReportedFolder,
    command_marks: CommandMarkScanner,
    commands: ReportedCommands,
}

impl Feed {
    /// A new terminal state of `size` that keeps `scrollback` lines above its screen, and the
    /// receiver of its events.
    pub(crate) fn new(size: Size, scrollback: usize) -> (Feed, UnboundedReceiver<FeedEvent>) {
        let (listener, events) = Listener::new();
        let feed = Feed {
            term: Arc::new(FairMutex::new(new_term(size, scrollback, listener.clone()))),
            // The shell host reads the files that programs name, and sends their data.
            images: Arc::new(Mutex::new(Images::new(size, images::no_files))),
            listener,
            parser: Processor::new(),
            notifications: NotificationScanner::default(),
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

    /// The images of the terminal, which the view draws while the feed writes into them.
    pub(crate) fn images(&self) -> Arc<Mutex<Images>> {
        Arc::clone(&self.images)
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

    /// Parses `bytes` into the terminal state and its images, keeps what their OSC 133 marks
    /// report, writes the replies to the image commands to the shell, and asks the view to
    /// draw, unless every byte waits in a synchronized update. A notification sequence in them
    /// counts as a bell (`docs/design.md`, Notifications).
    pub(crate) fn advance(&mut self, bytes: &[u8]) {
        // The image scanner hands OSC 133 to vte unchanged, so the marks are scanned in the
        // whole output (`docs/facts.md`, alacritty_terminal).
        let marks = self.command_marks.scan(bytes);
        if !marks.is_empty() {
            self.commands.add(&marks, Instant::now());
        }
        let replies = self.parse(bytes);
        for reply in replies {
            self.listener.send_event(Event::PtyWrite(reply));
        }
        if let Some(text) = self.notifications.scan(bytes) {
            self.listener.notify(text);
        }
        if self.parser.sync_bytes_count() < bytes.len() {
            self.listener.send_event(Event::Wakeup);
        }
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Parses the state of the shell host's terminal, the escape sequences that rebuild it,
    /// and rings the bell that rang, or that a notification sequence counts as, in output that
    /// no window received (`docs/design.md`, Windows and quitting). The state asks no query,
    /// so no reply goes to the program.
    pub(crate) fn replay(&mut self, state: &[u8], bell: bool) {
        self.parse(state);
        if bell {
            self.listener.send_event(Event::Bell);
        }
        self.listener.send_event(Event::Wakeup);
    }

    /// Parses `bytes` into the terminal state and its images, and returns the replies to the
    /// image commands.
    fn parse(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut term = self.term.lock();
        lock(&self.images)
            .advance(&mut self.parser, &mut term, bytes, Forwarding::Off)
            .replies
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
