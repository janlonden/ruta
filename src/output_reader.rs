//! The output reader: one pass over each read of a shell's output, which parses it into an
//! alacritty `Term` and its images and finds the sequences that alacritty's parser ignores. A
//! window and the shell host each keep a terminal of every shell (ADR 0009), and each reads
//! the output in its own role. This module is in the pure core, and the terminal and its
//! images change in place, as `docs/rust-standards.md` allows on a hot path.
//!
//! The split between the roles follows one rule: the shell host reads what must survive a
//! reconnect, and the window reads what only the live view needs.
//!
//! - Both parse the output into their terminal and its images, hold a synchronized update
//!   until it ends or times out, and find the notification sequences. The window keeps a
//!   notification's text, which it posts. The shell host keeps only that one arrived, which
//!   sets the attention mark at the next connect when no window received it.
//! - The window finds the OSC 133 marks, whose report only the live view shows, so an exit
//!   status that arrives while no window is connected is lost. It answers the image commands,
//!   as its terminal answers the other queries.
//! - The shell host reads the image files that programs name and sends their data on in place
//!   of the names, because the window may run where the file isn't. On Windows it finds the
//!   folders that the shell reports, which a window that connects later needs (ADR 0005).

use std::borrow::Cow;
#[cfg(any(windows, test))]
use std::path::PathBuf;
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

use crate::cursor;
use crate::images::{self, Forwarding, Images};
use crate::notification_sequence::{
    AnyText, NOTIFICATION_NUMBERS, NotificationText, Notifications,
};
use crate::osc::Sequences;
use crate::shell_integration::{COMMAND_MARK_NUMBERS, CommandMark, command_mark};
#[cfg(any(windows, test))]
use crate::shell_integration::{FOLDER_NUMBERS, folder};
use crate::terminal_size::Size;

/// Which process reads the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// A window, which shows the shell's terminal while it is connected.
    Window,
    /// The shell host, which keeps the shell's terminal for the next window (ADR 0009).
    ShellHost,
}

impl Role {
    /// No images yet, for a terminal of `size` that this role keeps. Only the shell host reads
    /// the files that programs name.
    pub(crate) fn images(self, size: Size) -> Images {
        match self {
            Role::Window => Images::new(size, images::no_files),
            Role::ShellHost => Images::new(size, images::file::read),
        }
    }
}

/// The parser of one shell's output and the OSC sequences that the role looks for, which keep
/// their state from read to read, because a sequence can end in a later read.
pub(crate) struct OutputReader {
    parser: Processor<StdSyncHandler>,
    /// Frames the OSC sequences of every kind that the role finds, so each byte steps through
    /// one framing besides vte's and the images'.
    sequences: Sequences,
    notifications: KeptNotifications,
}

/// The notifications whose parts wait, with what the role keeps of their text.
enum KeptNotifications {
    Window(Notifications<NotificationText>),
    ShellHost(Notifications<AnyText>),
}

/// A notification sequence that a read finished.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notification {
    /// The window's: the title and the body, which the window posts.
    Text(NotificationText),
    /// The shell host's: a notification with text arrived, which counts as a bell for the
    /// attention mark (`docs/design.md`, Notifications).
    AsBell,
}

/// What a pass over one read reported. A part that the role doesn't read is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pass<'a> {
    /// Whether the terminal changed what it shows, which it doesn't while every byte of the
    /// read waits in a synchronized update.
    pub(crate) shown: bool,
    /// The window's replies to the image commands, in order.
    pub(crate) replies: Vec<String>,
    /// The window's OSC 133 marks, in order.
    pub(crate) marks: Vec<CommandMark>,
    /// The first notification that the read finished. A terminal posts one notification per
    /// attention mark, so a later one in the same read would post nothing.
    pub(crate) notification: Option<Notification>,
    /// The last folder that the read reports, which only the shell host finds.
    #[cfg(any(windows, test))]
    pub(crate) folder: Option<PathBuf>,
    /// The shell host's output for its window: the read, with the data of each image file
    /// that a program named in place of the file's name, and with an image command that a
    /// later read ends held back until then (`images::Advanced`).
    pub(crate) forward: Option<Cow<'a, [u8]>>,
}

impl OutputReader {
    /// A reader in `role` that has read nothing.
    pub(crate) fn new(role: Role) -> OutputReader {
        let (numbers, notifications) = match role {
            Role::Window => (
                [COMMAND_MARK_NUMBERS, NOTIFICATION_NUMBERS].concat(),
                KeptNotifications::Window(Notifications::default()),
            ),
            Role::ShellHost => (
                shell_host_numbers(),
                KeptNotifications::ShellHost(Notifications::default()),
            ),
        };
        OutputReader {
            parser: Processor::new(),
            sequences: Sequences::keeping(&numbers),
            notifications,
        }
    }

    /// Parses `bytes`, the next read of the shell's output, into `term` and its `images`, and
    /// reports what the role finds in them.
    // Every byte that a shell writes passes through here, so the terminal, its images and the
    // framing change in place, and the pass fills its report as the sequences end.
    pub(crate) fn read<'a, L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        images: &mut Images,
        bytes: &'a [u8],
    ) -> Pass<'a> {
        let (forwarding, answers) = match self.notifications {
            KeptNotifications::Window(_) => (Forwarding::Off, true),
            // The shell host's terminal answers no query (ADR 0009).
            KeptNotifications::ShellHost(_) => (Forwarding::On, false),
        };
        let advanced = images.advance(&mut self.parser, term, bytes, forwarding);
        let mut pass = Pass {
            shown: self.parser.sync_bytes_count() < bytes.len(),
            replies: if answers {
                advanced.replies
            } else {
                Vec::new()
            },
            marks: Vec::new(),
            notification: None,
            #[cfg(any(windows, test))]
            folder: None,
            forward: advanced.forward,
        };
        // The image scanner hands the OSC sequences that it doesn't take to vte unchanged, so
        // they are framed in the whole read (`docs/facts.md`, alacritty_terminal).
        for &byte in bytes {
            let Some(sequence) = self.sequences.step(byte) else {
                continue;
            };
            let finished = match &mut self.notifications {
                KeptNotifications::Window(notifications) => {
                    pass.marks.extend(command_mark(sequence));
                    notifications.take(sequence).map(Notification::Text)
                }
                KeptNotifications::ShellHost(notifications) => {
                    #[cfg(any(windows, test))]
                    if let Some(folder) = folder(sequence) {
                        pass.folder = Some(folder);
                    }
                    notifications.take(sequence).map(|_| Notification::AsBell)
                }
            };
            pass.notification = pass.notification.or(finished);
        }
        pass
    }

    /// When the synchronized update in progress times out.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    pub(crate) fn end_sync<L: EventListener>(&mut self, term: &mut Term<L>) {
        self.parser.stop_sync(term);
    }
}

/// The terminal state of a new shell of `size` that keeps `scrollback` lines above its screen,
/// with the same settings in the window and in the shell host, so that both parse a shell's
/// output the same way and keep the same lines.
pub(crate) fn new_term<L: EventListener>(size: Size, scrollback: usize, listener: L) -> Term<L> {
    // Programs such as Claude Code ask for the Kitty keyboard protocol to tell Shift+Enter
    // from Enter, and alacritty_terminal ignores the request unless this is on.
    let config = Config {
        kitty_keyboard: true,
        scrolling_history: scrollback,
        // The window draws the config file's cursor for this style, so a change of the file
        // reaches every terminal whose program set no cursor.
        default_cursor_style: cursor::UNSET,
        ..Config::default()
    };
    Term::new(config, &size, listener)
}

/// The numbers of the OSC sequences that the shell host's role finds: the notifications, and
/// on Windows the folders.
#[cfg(any(windows, test))]
fn shell_host_numbers() -> Vec<&'static [u8]> {
    [NOTIFICATION_NUMBERS, FOLDER_NUMBERS].concat()
}

/// The numbers of the OSC sequences that the shell host's role finds: the notifications. macOS
/// and Linux read a shell's folder from its process, and the shell host does no more than it
/// must (ADR 0008).
#[cfg(not(any(windows, test)))]
fn shell_host_numbers() -> Vec<&'static [u8]> {
    NOTIFICATION_NUMBERS.to_vec()
}

/// Reflows `term` to the shell's new `size`, whose character cells size the later placements
/// of `images`.
pub(crate) fn resize<L: EventListener>(term: &mut Term<L>, images: &mut Images, size: Size) {
    term.resize(size);
    images.resize(size);
}

#[cfg(test)]
mod tests;
