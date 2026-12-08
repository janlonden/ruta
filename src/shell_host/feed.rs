//! The terminal state of one shell as a window's connection feeds it: the shell's output, the
//! state that the shell host sends when the window attaches the shell, and the end of a
//! synchronized update that timed out. This module is in the edge layer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use futures::channel::mpsc::UnboundedReceiver;

use crate::images::Images;
use crate::locking::lock;
use crate::output_reader::{self, Notification, OutputReader, Pass, Role};
use crate::pty::{Event, FeedEvent, Listener, ReportedCommands, ReportedFolder};
use crate::terminal_size::Size;

/// The terminal state of one shell, its images, the window's output reader, the last folder
/// the shell reported and what its OSC 133 marks reported.
pub(crate) struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    images: Arc<Mutex<Images>>,
    listener: Listener,
    reader: OutputReader,
    folder: ReportedFolder,
    commands: ReportedCommands,
}

impl Feed {
    /// A new terminal state of `size` that keeps `scrollback` lines above its screen, and the
    /// receiver of its events.
    pub(crate) fn new(size: Size, scrollback: usize) -> (Feed, UnboundedReceiver<FeedEvent>) {
        let (listener, events) = Listener::new();
        let feed = Feed {
            term: Arc::new(FairMutex::new(output_reader::new_term(
                size,
                scrollback,
                listener.clone(),
            ))),
            images: Arc::new(Mutex::new(Role::Window.images(size))),
            listener,
            reader: OutputReader::new(Role::Window),
            folder: ReportedFolder::default(),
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
        let pass = self.read(bytes);
        if !pass.marks.is_empty() {
            self.commands.add(&pass.marks, Instant::now());
        }
        for reply in pass.replies {
            self.listener.send_event(Event::PtyWrite(reply));
        }
        match pass.notification {
            Some(Notification::Text(text)) => self.listener.notify(text),
            Some(Notification::AsBell) | None => {}
        }
        if pass.shown {
            self.listener.send_event(Event::Wakeup);
        }
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.reader.sync_deadline()
    }

    /// Parses the state of the shell host's terminal, the escape sequences that rebuild it,
    /// and rings the bell that rang, or that a notification sequence counts as, in output that
    /// no window received (`docs/design.md`, Windows and quitting). The state asks no query,
    /// so no reply goes to the program.
    pub(crate) fn replay(&mut self, state: &[u8], bell: bool) {
        // The state holds no sequence that the window's reader finds, and its replies go
        // nowhere.
        let _ = self.read(state);
        if bell {
            self.listener.send_event(Event::Bell);
        }
        self.listener.send_event(Event::Wakeup);
    }

    /// Reads `bytes` into the terminal state and its images, which it locks in that order.
    fn read<'a>(&mut self, bytes: &'a [u8]) -> Pass<'a> {
        let mut term = self.term.lock();
        self.reader.read(&mut term, &mut lock(&self.images), bytes)
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    pub(crate) fn end_sync(&mut self) {
        self.reader.end_sync(&mut *self.term.lock());
        self.listener.send_event(Event::Wakeup);
    }

    /// Tells the view that the shell exited after its last output, as alacritty's `EventLoop`
    /// does.
    pub(crate) fn exit(&self) {
        self.listener.send_event(Event::Exit);
    }
}
