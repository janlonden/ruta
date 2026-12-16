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
//!   of the names, because the window may run where the file isn't. It finds the folders that
//!   the shell reports, which a window that connects later needs (ADR 0005).

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{ClearMode, Handler, Processor, StdSyncHandler};

use crate::character_cells;
use crate::cursor;
use crate::images::{Forwarding, Images};
use crate::notification_sequence::{
    AnyText, NOTIFICATION_NUMBERS, NotificationText, Notifications,
};
use crate::osc::Sequences;
use crate::shell_integration::{COMMAND_MARK_NUMBERS, CommandMark, command_mark};
use crate::shell_integration::{FOLDER_NUMBERS, folder};
use crate::terminal_size::Size;

/// The parser of one shell's output and the OSC sequences that the role looks for, which keep
/// their state from read to read, because a sequence can end in a later read.
pub(crate) struct OutputReader {
    parser: Processor<StdSyncHandler>,
    /// Frames the OSC sequences of every kind that the role finds, so each byte steps through
    /// one framing besides vte's and the images'.
    sequences: Sequences,
    role: Role,
}

/// Which process reads the output, with the notifications whose parts wait, as that process
/// keeps their text.
enum Role {
    /// A window, which shows the shell's terminal while it is connected, and keeps a
    /// notification's text to post it.
    Window(Notifications<NotificationText>),
    /// The shell host, which keeps the shell's terminal for the next window (ADR 0009), and
    /// keeps only that a notification arrived.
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
    pub(crate) parsed: ParsedRead<'a>,
    pub(crate) framed: FramedRead,
}

/// What the parse of one read into the terminal and its images made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedRead<'a> {
    /// Whether the terminal changed what it shows, which it doesn't while every byte of the
    /// read waits in a synchronized update.
    pub(crate) shown: bool,
    /// The window's replies to the image commands, in order.
    pub(crate) replies: Vec<String>,
    /// The shell host's output for its window: the read, with the data of each image file
    /// that a program named in place of the file's name, and with an image command that a
    /// later read ends held back until then (`images::Advanced`).
    pub(crate) forward: Option<Cow<'a, [u8]>>,
}

/// The sequences that alacritty's parser ignores, which the framing of one read found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FramedRead {
    /// The window's OSC 133 marks, in order.
    pub(crate) marks: Vec<CommandMark>,
    /// The first notification that the read finished. A terminal posts one notification per
    /// attention mark, so a later one in the same read would post nothing.
    pub(crate) notification: Option<Notification>,
    /// The last folder that the read reports, which only the shell host finds.
    pub(crate) folder: Option<PathBuf>,
}

impl OutputReader {
    /// A reader in the window's role that has read nothing.
    pub(crate) fn window() -> OutputReader {
        OutputReader {
            parser: Processor::new(),
            sequences: Sequences::keeping(&[COMMAND_MARK_NUMBERS, NOTIFICATION_NUMBERS].concat()),
            role: Role::Window(Notifications::default()),
        }
    }

    /// A reader in the shell host's role that has read nothing.
    pub(crate) fn shell_host() -> OutputReader {
        OutputReader {
            parser: Processor::new(),
            sequences: Sequences::keeping(&shell_host_numbers()),
            role: Role::ShellHost(Notifications::default()),
        }
    }

    /// Parses `bytes`, the next read of the shell's output, into `term` and its `images`, and
    /// reports what the role finds in them.
    pub(crate) fn read<'a, L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        images: &mut Images,
        bytes: &'a [u8],
    ) -> Pass<'a> {
        Pass {
            framed: self.frame(bytes),
            parsed: self.parse(term, images, bytes),
        }
    }

    /// Parses `bytes` into `term` and its `images`. A caller whose terminal another thread
    /// draws holds the terminal's locks for this step only, and frames the read with `frame`.
    // Every byte that a shell writes passes through here, so the terminal and its images
    // change in place.
    pub(crate) fn parse<'a, L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        images: &mut Images,
        bytes: &'a [u8],
    ) -> ParsedRead<'a> {
        let (forwarding, answers) = match self.role {
            Role::Window(_) => (Forwarding::Off, true),
            // The shell host's terminal answers no query (ADR 0009).
            Role::ShellHost(_) => (Forwarding::On, false),
        };
        let advanced = images.advance(&mut self.parser, term, bytes, forwarding);
        ParsedRead {
            shown: self.parser.sync_bytes_count() < bytes.len(),
            replies: if answers {
                advanced.replies
            } else {
                Vec::new()
            },
            forward: advanced.forward,
        }
    }

    /// Finds in `bytes` the sequences that the role looks for, without the terminal.
    // Every byte that a shell writes passes through here, so the framing changes in place, and
    // the report fills as the sequences end.
    pub(crate) fn frame(&mut self, bytes: &[u8]) -> FramedRead {
        let mut framed = FramedRead::default();
        // The image scanner hands the OSC sequences that it doesn't take to vte unchanged, so
        // they are framed in the whole read (`docs/facts.md`, alacritty_terminal).
        for &byte in bytes {
            let Some(sequence) = self.sequences.step(byte) else {
                continue;
            };
            let finished = match &mut self.role {
                Role::Window(notifications) => {
                    framed.marks.extend(command_mark(sequence));
                    notifications.take(sequence).map(Notification::Text)
                }
                Role::ShellHost(notifications) => {
                    if let Some(folder) = folder(sequence) {
                        framed.folder = Some(folder);
                    }
                    notifications.take(sequence).map(|_| Notification::AsBell)
                }
            };
            framed.notification = framed.notification.or(finished);
        }
        framed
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

/// The numbers of the OSC sequences that the shell host's role finds: the notifications and
/// the folders.
fn shell_host_numbers() -> Vec<&'static [u8]> {
    [NOTIFICATION_NUMBERS, FOLDER_NUMBERS].concat()
}

/// Reflows `term` to the shell's new `size`, whose character cells size the later placements
/// of `images`. A screen with empty rows at its bottom keeps its top row (`docs/design.md`,
/// Terminal features).
pub(crate) fn resize<L: EventListener>(term: &mut Term<L>, images: &mut Images, size: Size) {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        // `Term::resize` then finds the primary screen at its new size and leaves it alone.
        with_primary_screen(term, |term, _| {
            let grid = term.grid_mut();
            let kept = top_row::before(grid);
            grid.resize(true, size.screen_lines(), size.columns());
            if let Some(kept) = kept {
                top_row::keep(grid, kept);
            }
        });
        term.resize(size);
    } else {
        let kept = top_row::before(term.grid());
        term.resize(size);
        if let Some(kept) = kept {
            let up = top_row::keep(term.grid_mut(), kept);
            let screen = Line(0)..Line(term.screen_lines() as i32);
            let selection = term.selection.take();
            term.selection = selection.and_then(|selection| selection.rotate(term, &screen, up));
        }
    }
    images.resize(size);
}

/// Drops the scrollback of `term` and the lines above its cursor, so that the cursor's line
/// moves to the top, as "Clear scrollback" does in the window's terminal and the shell host's
/// (`docs/design.md`, Terminal features). The alternate screen has no scrollback, and a
/// program such as vim owns its lines, so there it changes nothing.
pub(crate) fn clear_scrollback<L: EventListener>(term: &mut Term<L>) {
    let cursor = term.grid().cursor.point;
    let lift = character_cells::lines_above_cursor(cursor.line, *term.mode());
    if lift > 0 {
        term.scroll_up(lift);
        term.goto(0, cursor.column.0);
    }
    term.clear_screen(ClearMode::Saved);
}

mod primary_screen;
mod top_row;

pub(crate) use primary_screen::{keyboard_flags, with_primary_screen};

#[cfg(test)]
mod tests;
