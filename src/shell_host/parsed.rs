//! The parsed terminal that the shell host keeps of each shell: an alacritty `Term` of the
//! shell's size that every byte of its output goes into, and whether a bell rang in output
//! that no window received (ADR 0009). This module is in the edge layer.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use super::state::{Alternate, Screens, colors_of};
use crate::locking::lock;
use crate::pty::{Size, term_config};

/// Whether a window received the bytes of an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// The shell host sent them to the connected window.
    Sent,
    /// No window was connected, so only the parsed terminal has them.
    Kept,
}

/// What a window that connects gets of a shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct State {
    /// The escape sequences that rebuild the terminal in a new one.
    pub(crate) bytes: Vec<u8>,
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

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mut heard = lock(&self.0);
        match event {
            Event::Title(title) => heard.title = Some(title),
            Event::ResetTitle => heard.title = None,
            Event::Bell => heard.bell = true,
            // The replies and the requests that need a window go nowhere, and the rest tell
            // a view to draw, which the shell host has none of.
            _ => {}
        }
    }
}

/// The parsed terminal of one shell.
pub(crate) struct ParsedTerminal {
    term: Term<Listener>,
    parser: Processor<StdSyncHandler>,
    listener: Listener,
    /// Whether a bell rang in output that no window received since the last connect.
    unreceived_bell: bool,
}

impl ParsedTerminal {
    /// A parsed terminal of `size` with nothing in it.
    pub(crate) fn new(size: Size) -> ParsedTerminal {
        let listener = Listener::default();
        ParsedTerminal {
            term: Term::new(term_config(), &size, listener.clone()),
            parser: Processor::new(),
            listener,
            unreceived_bell: false,
        }
    }

    /// Parses `bytes` that the shell wrote. Returns when the synchronized update in progress
    /// times out, which `end_sync` then acts on.
    // Every byte that a shell writes passes through here, so the terminal changes in place.
    pub(crate) fn advance(&mut self, bytes: &[u8], delivery: Delivery) -> Option<Instant> {
        self.parser.advance(&mut self.term, bytes);
        self.note_bell(delivery);
        self.sync_deadline()
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    pub(crate) fn end_sync(&mut self, delivery: Delivery) {
        self.parser.stop_sync(&mut self.term);
        self.note_bell(delivery);
    }

    /// Reflows the terminal to the shell's new size, as the window's terminal does.
    pub(crate) fn resize(&mut self, size: Size) {
        self.term.resize(size);
    }

    /// Keeps a bell that rang in output that no window received.
    fn note_bell(&mut self, delivery: Delivery) {
        let rang = std::mem::take(&mut lock(&self.listener.0).bell);
        self.unreceived_bell |= rang && delivery == Delivery::Kept;
    }

    /// What a window that connects gets: the escape sequences that rebuild the terminal, and
    /// whether a bell rang that no window received, which the window then counts as received.
    /// A synchronized update in progress ends first, so its bytes are part of the state.
    pub(crate) fn state(&mut self) -> State {
        if self.sync_deadline().is_some() {
            self.end_sync(Delivery::Kept);
        }
        let title = lock(&self.listener.0).title.clone();
        let bytes = if self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.state_on_the_alternate_screen(title.as_deref())
        } else {
            Screens {
                primary: self.term.grid(),
                alternate: None,
                mode: *self.term.mode(),
                colors: colors_of(self.term.colors()),
                cursor_style: self.term.cursor_style(),
                title: title.as_deref(),
            }
            .rebuild()
        };
        let bell = std::mem::take(&mut self.unreceived_bell);
        State { bytes, bell }
    }

    /// The state while a program shows the alternate screen. alacritty's `Term` shows the
    /// normal screen under it only after `swap_alt`, and the swap back clears the alternate
    /// screen, so a copy of it goes back in place.
    fn state_on_the_alternate_screen(&mut self, title: Option<&str>) -> Vec<u8> {
        let mode = *self.term.mode();
        let alternate = self.term.grid().clone();
        self.term.swap_alt();
        let bytes = Screens {
            primary: self.term.grid(),
            alternate: Some(Alternate {
                grid: &alternate,
                primary_keyboard: *self.term.mode(),
            }),
            mode,
            colors: colors_of(self.term.colors()),
            cursor_style: self.term.cursor_style(),
            title,
        }
        .rebuild();
        self.term.swap_alt();
        *self.term.grid_mut() = alternate;
        // The swaps set the Kitty keyboard flags from the top of their stack, which a program
        // may have replaced without a push.
        let flags = mode & TermMode::KITTY_KEYBOARD_PROTOCOL;
        if *self.term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL != flags {
            let replace = format!("\x1b[={};1u", super::state::keyboard_flags(flags));
            Processor::<StdSyncHandler>::new().advance(&mut self.term, replace.as_bytes());
        }
        bytes
    }

    /// The title that a program set.
    #[cfg(test)]
    pub(crate) fn title(&self) -> Option<String> {
        lock(&self.listener.0).title.clone()
    }

    #[cfg(test)]
    pub(crate) fn term_mut(&mut self) -> &mut Term<Listener> {
        &mut self.term
    }
}

#[cfg(test)]
mod tests;
