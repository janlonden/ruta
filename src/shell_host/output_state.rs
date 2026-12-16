//! The output state of a shell that runs in the shell host (`GLOSSARY.md`): the terminal
//! state and the images that the view draws, the folder and the OSC 133 report that the shell
//! sent, the events to the view, and the state writer through which the connection's reader
//! thread parses the shell's output into them in the window's role of the output reader. This
//! module is in the edge layer.

use std::ops::DerefMut;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::parsed::text_of;
use crate::images::{self, Images};
use crate::locking::lock;
use crate::notification_sequence::NotificationText;
use crate::output_reader::{self, Notification, OutputReader, ParsedRead};
use crate::shell_integration::{CommandMark, CommandReport};
use crate::terminal_size::Size;

/// What the connection's reader thread tells the view of a shell's terminal.
pub(crate) enum FeedEvent {
    /// An event of alacritty's terminal state.
    Terminal(Event),
    /// A program sent a notification sequence, which alacritty's parser ignores.
    Notification(NotificationText),
    /// The shell reported a folder or the start of a command through shell integration,
    /// which may end the rest of the window's folder poll.
    Reported,
}

impl FeedEvent {
    /// Whether the event tells of output that the shell printed. alacritty's terminal state
    /// also sends events for what the view does to it, such as `MouseCursorDirty` after a
    /// scroll, so only the reader's own wakeup counts among its events.
    pub(crate) fn tells_of_output(&self) -> bool {
        match self {
            FeedEvent::Terminal(event) => matches!(event, Event::Wakeup),
            FeedEvent::Notification(_) | FeedEvent::Reported => true,
        }
    }
}

/// Forwards the events of the terminal state and the state writer to whoever holds the receiver.
#[derive(Clone)]
pub(crate) struct Listener {
    sender: UnboundedSender<FeedEvent>,
}

impl Listener {
    fn send(&self, event: FeedEvent) {
        // The send fails only once the view that holds the receiver is gone, and then no one
        // is left to tell.
        let _ = self.sender.unbounded_send(event);
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.send(FeedEvent::Terminal(event));
    }
}

/// What the shell reported in sequences that alacritty's parser ignores.
#[derive(Default)]
struct Reported {
    /// The last folder that the shell reported through shell integration (ADR 0005), which
    /// the shell host finds and sends.
    folder: Option<PathBuf>,
    /// What the shell reported last in OSC 133 marks.
    commands: CommandReport,
}

/// The output state of one shell, which the view reads while the connection's reader thread
/// writes it. Only `locked` locks the images, after the terminal state, so no two
/// threads wait on each other.
pub(crate) struct OutputState {
    term: Arc<FairMutex<Term<Listener>>>,
    images: Arc<Mutex<Images>>,
    reported: Arc<Mutex<Reported>>,
    listener: Listener,
}

impl OutputState {
    /// A new output state whose terminal state of `size` keeps `scrollback` lines above its
    /// screen, and the
    /// receiver of its events.
    pub(crate) fn new(
        size: Size,
        scrollback: usize,
    ) -> (OutputState, UnboundedReceiver<FeedEvent>) {
        let (sender, events) = unbounded();
        let listener = Listener { sender };
        let state = OutputState {
            term: Arc::new(FairMutex::new(output_reader::new_term(
                size,
                scrollback,
                listener.clone(),
            ))),
            // The shell host reads the files that programs name, and sends their data.
            images: Arc::new(Mutex::new(Images::new(size, images::no_files))),
            reported: Arc::default(),
            listener,
        };
        (state, events)
    }

    /// The terminal state, which the reader thread updates.
    pub(crate) fn term(&self) -> &Arc<FairMutex<Term<Listener>>> {
        &self.term
    }

    /// The terminal state and its images, locked in that order.
    pub(crate) fn locked(
        &self,
    ) -> (
        impl DerefMut<Target = Term<Listener>> + '_,
        MutexGuard<'_, Images>,
    ) {
        let term = self.term.lock();
        (term, lock(&self.images))
    }

    /// The last folder that the shell reported through shell integration, which the shell host
    /// finds and sends.
    pub(crate) fn reported_folder(&self) -> Option<PathBuf> {
        lock(&self.reported).folder.clone()
    }

    /// What the shell reported last in OSC 133 marks: its running command and the exit status
    /// of its last command.
    pub(crate) fn command_report(&self) -> CommandReport {
        lock(&self.reported).commands
    }

    /// Reflows the terminal state and its images to a new size.
    pub(crate) fn resize(&self, size: Size) {
        let (mut term, mut images) = self.locked();
        output_reader::resize(&mut term, &mut images, size);
    }

    /// Drops the scrollback and the lines above the cursor from the terminal state.
    pub(crate) fn clear_scrollback(&self) {
        output_reader::clear_scrollback(&mut self.term.lock());
    }

    /// The scrollback and the screen with their colors and styles, as the shell host writes
    /// them to the terminal's file, which a window keeps of a terminal that it closes.
    pub(crate) fn text(&self) -> Vec<u8> {
        text_of(&mut self.term.lock())
    }

    /// What the connection's reader thread parses the shell's output through. An output state
    /// has one state writer, because the reader keeps the state of a sequence that a later read ends.
    pub(super) fn state_writer(&self) -> StateWriter {
        StateWriter {
            state: OutputState {
                term: Arc::clone(&self.term),
                images: Arc::clone(&self.images),
                reported: Arc::clone(&self.reported),
                listener: self.listener.clone(),
            },
            reader: OutputReader::window(),
        }
    }
}

/// The output state of one shell as the connection's reader thread writes it.
pub(super) struct StateWriter {
    state: OutputState,
    reader: OutputReader,
}

impl StateWriter {
    /// Parses `bytes` into the terminal state and its images, keeps what their OSC 133 marks
    /// report, writes the replies to the image commands to the shell, posts a notification,
    /// and asks the view to draw, unless every byte waits in a synchronized update.
    pub(super) fn write(&mut self, bytes: &[u8]) {
        // The framing runs before the terminal's locks, which the view's paint waits for.
        let framed = self.reader.frame(bytes);
        let parsed = self.parse(bytes);
        let listener = &self.state.listener;
        if !framed.marks.is_empty() {
            let now = Instant::now();
            let mut reported = lock(&self.state.reported);
            reported.commands = framed
                .marks
                .iter()
                .fold(reported.commands, |report, &mark| report.after(mark, now));
        }
        if framed.marks.contains(&CommandMark::CommandStart) {
            listener.send(FeedEvent::Reported);
        }
        for reply in parsed.replies {
            listener.send_event(Event::PtyWrite(reply));
        }
        match framed.notification {
            Some(Notification::Text(text)) => listener.send(FeedEvent::Notification(text)),
            Some(Notification::AsBell) | None => {}
        }
        if parsed.shown {
            listener.send_event(Event::Wakeup);
        }
    }

    /// Keeps `folder`, which the shell reported through shell integration.
    pub(super) fn set_folder(&self, folder: PathBuf) {
        lock(&self.state.reported).folder = Some(folder);
        self.state.listener.send(FeedEvent::Reported);
    }

    /// When the synchronized update in progress times out.
    pub(super) fn sync_deadline(&self) -> Option<Instant> {
        self.reader.sync_deadline()
    }

    /// Parses the state of the shell host's terminal, the escape sequences that rebuild it,
    /// and rings the bell that rang, or that a notification sequence counts as, in output that
    /// no window received (`docs/design.md`, Windows and quitting). The state asks no query,
    /// so no reply goes to the program.
    pub(super) fn replay(&mut self, state: &[u8], bell: bool) {
        // The state holds no sequence that the window's reader finds, so it isn't framed, and
        // its replies go nowhere.
        let _ = self.parse(state);
        if bell {
            self.state.listener.send_event(Event::Bell);
        }
        self.state.listener.send_event(Event::Wakeup);
    }

    /// Parses `bytes` into the terminal state and its images.
    fn parse<'a>(&mut self, bytes: &'a [u8]) -> ParsedRead<'a> {
        let (mut term, mut images) = self.state.locked();
        self.reader.parse(&mut term, &mut images, bytes)
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    pub(super) fn end_sync(&mut self) {
        self.reader.end_sync(&mut *self.state.term.lock());
        self.state.listener.send_event(Event::Wakeup);
    }

    /// Tells the view that the shell exited after its last output, as alacritty's `EventLoop`
    /// does.
    pub(super) fn exit(&self) {
        self.state.listener.send_event(Event::Exit);
    }
}

#[cfg(test)]
mod tests;
