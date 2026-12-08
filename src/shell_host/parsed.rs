//! The parsed terminal that the shell host keeps of each shell: an alacritty `Term` of the
//! shell's size that every byte of its output goes into, and whether a bell rang or a
//! notification sequence arrived in output that no window received (ADR 0009). This module is
//! in the pure core, and its terminal changes in place, as `docs/rust-standards.md` allows on
//! a hot path.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::screens::{self, Alternate, Screens};
use crate::images::{self, Forwarding, Images};
use crate::locking::lock;
use crate::notification_sequence::{AnyText, NotificationScanner};
use crate::pty::term_config;
use crate::terminal_size::Size;

/// Whether a window received the bytes of an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// The shell host sent them to the connected window.
    Sent,
    /// No window was connected, so only the parsed terminal has them.
    Kept,
}

/// What a window that attaches a shell gets of it, which the protocol's replay message carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Replay {
    /// The state: the escape sequences that rebuild the terminal in a new one.
    pub(crate) state: Vec<u8>,
    /// Whether a bell rang in output that no window received.
    pub(crate) bell: bool,
}

/// The events of the `Term` that the shell host keeps.
#[derive(Default)]
struct Heard {
    /// The title that a program set, which the `Term` keeps where no one can read it.
    title: Option<String>,
    /// Whether a bell rang since the shell host last looked.
    bell: bool,
}

/// Keeps the title and the bells of the shell host's `Term`, and drops its replies to the
/// terminal queries: the window's terminal answers them while a window is connected, and a
/// query that no window saw gets no answer (`docs/design.md`, Windows and quitting).
#[derive(Clone, Default)]
pub(crate) struct Listener(Arc<Mutex<Heard>>);

impl Listener {
    /// Keeps a bell, or a notification sequence, which counts as one for the attention mark
    /// (`docs/design.md`, Notifications).
    fn ring(&self) {
        lock(&self.0).bell = true;
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(title) => lock(&self.0).title = Some(title),
            Event::ResetTitle => lock(&self.0).title = None,
            Event::Bell => self.ring(),
            // The replies and the requests that need a window go nowhere, and the rest tell
            // a view to draw, which the shell host has none of.
            _ => {}
        }
    }
}

/// What the parsed terminal made of a read of the shell's output.
pub(crate) struct Parsed<'a> {
    /// When the synchronized update in progress times out, which `end_sync` then acts on.
    pub(crate) deadline: Option<Instant>,
    /// The output for the window, with the data of each image file that a program named in
    /// place of the file's name (`Images::advance`).
    pub(crate) forward: Cow<'a, [u8]>,
}

/// The parsed terminal of one shell.
pub(crate) struct ParsedTerminal {
    term: Term<Listener>,
    parser: Processor<StdSyncHandler>,
    listener: Listener,
    /// Finds the notification sequences, which count as a bell for the attention mark
    /// (`docs/design.md`, Notifications) and which alacritty's parser ignores. The window's
    /// `Feed` scans the bytes it receives too, in its own process, because only it posts the
    /// notification's text. This scan sees the bytes that no window receives, and the replay
    /// carries only whether a notification arrived, so this one keeps no text.
    notifications: NotificationScanner<AnyText>,
    images: Images,
    /// Whether a bell rang in output that no window received since the last connect.
    unreceived_bell: bool,
}

impl ParsedTerminal {
    /// A parsed terminal of `size` with nothing in it, which keeps `scrollback` lines above its
    /// screen.
    pub(crate) fn new(size: Size, scrollback: usize) -> ParsedTerminal {
        let listener = Listener::default();
        ParsedTerminal {
            term: Term::new(term_config(scrollback), &size, listener.clone()),
            parser: Processor::new(),
            listener,
            notifications: NotificationScanner::default(),
            images: Images::new(size, images::file::read),
            unreceived_bell: false,
        }
    }

    /// Parses `bytes` that the shell wrote, with the images that they hold. The replies to
    /// the image commands go nowhere, as the other replies do.
    // Every byte that a shell writes passes through here, so the terminal changes in place.
    pub(crate) fn advance<'a>(&mut self, bytes: &'a [u8], delivery: Delivery) -> Parsed<'a> {
        let advanced = self
            .images
            .advance(&mut self.parser, &mut self.term, bytes, Forwarding::On);
        if self.notifications.scan(bytes).is_some() {
            self.listener.ring();
        }
        self.note_bell(delivery);
        Parsed {
            deadline: self.sync_deadline(),
            forward: advanced.forward.unwrap_or(Cow::Borrowed(bytes)),
        }
    }

    /// When the synchronized update in progress times out.
    fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does. Returns when
    /// the next one times out.
    pub(crate) fn end_sync(&mut self, delivery: Delivery) -> Option<Instant> {
        self.parser.stop_sync(&mut self.term);
        self.note_bell(delivery);
        self.sync_deadline()
    }

    /// Reflows the terminal to the shell's new size, as the window's terminal does.
    pub(crate) fn resize(&mut self, size: Size) {
        self.term.resize(size);
        self.images.resize(size);
    }

    /// Keeps a bell that rang in output that no window received.
    fn note_bell(&mut self, delivery: Delivery) {
        let rang = std::mem::take(&mut lock(&self.listener.0).bell);
        self.unreceived_bell |= rang && delivery == Delivery::Kept;
    }

    /// What a window that attaches the shell gets: the state, with the images first, and
    /// whether a bell rang that no window received, which counts as received from then on. A
    /// synchronized update in progress ends first, so its bytes are part of the state.
    pub(crate) fn take_replay(&mut self) -> Replay {
        if self.sync_deadline().is_some() {
            // The update has ended, so no deadline follows.
            let _ = self.end_sync(Delivery::Kept);
        }
        let title = lock(&self.listener.0).title.clone();
        // `Screens::rebuild` names one lifetime of the screens, and `build` makes its own.
        #[allow(clippy::redundant_closure_for_method_calls)]
        let screens = build(&mut self.term, title.as_deref(), |screens| {
            screens.rebuild()
        });
        self.images.drop_unshown(&self.term);
        let mut state = self.images.state();
        state.extend_from_slice(&screens);
        let bell = std::mem::take(&mut self.unreceived_bell);
        Replay { state, bell }
    }

    /// The text that the shell host writes to the shell's file: the scrollback and the screens
    /// without the modes (`Screens::text`).
    pub(crate) fn text(&mut self) -> Vec<u8> {
        text_of(&mut self.term)
    }

    /// The title that a program set.
    #[cfg(test)]
    pub(crate) fn title(&self) -> Option<String> {
        lock(&self.listener.0).title.clone()
    }

    /// How many images the terminal holds.
    #[cfg(test)]
    pub(crate) fn image_count(&self) -> usize {
        self.images.count()
    }

    #[cfg(test)]
    pub(crate) fn term_mut(&mut self) -> &mut Term<Listener> {
        &mut self.term
    }
}

/// The scrollback and the screens of `term` without the modes, as `Screens::text` gives them,
/// which the shell host writes to a shell's file and a window keeps of a closed terminal.
pub(crate) fn text_of<L: EventListener>(term: &mut Term<L>) -> Vec<u8> {
    // `Screens::text` names one lifetime of the screens, and `build` makes its own.
    #[allow(clippy::redundant_closure_for_method_calls)]
    build(term, None, |screens| screens.text())
}

/// What `make` makes of the screens of `term`, with `title`.
fn build<L: EventListener>(
    term: &mut Term<L>,
    title: Option<&str>,
    make: impl Fn(&Screens) -> Vec<u8>,
) -> Vec<u8> {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        on_the_alternate_screen(term, title, make)
    } else {
        make(&screens_of(term, None, *term.mode(), title))
    }
}

/// The screens of `term` under `alternate`, in `mode`, with `title`.
fn screens_of<'a, L>(
    term: &'a Term<L>,
    alternate: Option<Alternate<'a>>,
    mode: TermMode,
    title: Option<&'a str>,
) -> Screens<'a> {
    Screens {
        primary: term.grid(),
        alternate,
        mode,
        colors: screens::colors_of(term.colors()),
        cursor_style: term.cursor_style(),
        title,
    }
}

/// What `make` makes of the screens of `term` while a program shows the alternate screen.
/// alacritty's `Term` shows the normal screen under it only after `swap_alt`, and the swap
/// back clears the alternate screen, so a copy of it goes back in place.
fn on_the_alternate_screen<L: EventListener>(
    term: &mut Term<L>,
    title: Option<&str>,
    make: impl Fn(&Screens) -> Vec<u8>,
) -> Vec<u8> {
    let mode = *term.mode();
    let alternate = term.grid().clone();
    term.swap_alt();
    let shown = Alternate {
        grid: &alternate,
        primary_keyboard: *term.mode(),
    };
    let state = make(&screens_of(term, Some(shown), mode, title));
    term.swap_alt();
    *term.grid_mut() = alternate;
    // The swaps set the Kitty keyboard flags from the top of their stack, which a program
    // may have replaced without a push.
    let flags = mode & TermMode::KITTY_KEYBOARD_PROTOCOL;
    if *term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL != flags {
        let replace = format!("\x1b[={};1u", screens::keyboard_flags(flags));
        Processor::<StdSyncHandler>::new().advance(term, replace.as_bytes());
    }
    state
}

#[cfg(test)]
mod tests;
