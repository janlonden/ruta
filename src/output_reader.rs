//! The output reader: one pass over each read of a shell's output, which parses it into an
//! alacritty `Term` and its images and finds the sequences that alacritty's parser ignores. A
//! window and the shell host each keep a terminal of every shell (ADR 0009), and each reads
//! the output in its own role. This module is in the pure core, and the terminal and its
//! images change in place, as `docs/rust-standards.md` allows on a hot path.
//!
//! The split between the roles follows one rule: the shell host reads what must survive a
//! reconnect, and the window reads what only the live view needs. `WindowRead` and
//! `ShellHostRead` hold what each made of a read.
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
use std::ops::DerefMut;
use std::path::PathBuf;
use std::time::Instant;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{ClearMode, Handler, Processor, StdSyncHandler};

use crate::character_cells;
use crate::cursor;
use crate::images::{Forwarding, Images};
use crate::notification_sequence::{
    AnyText, NOTIFICATION_NUMBERS, NotificationText, Notifications,
};
use crate::osc::{Sequence, Sequences};
use crate::shell_integration::{COMMAND_MARK_NUMBERS, CommandMark, CommandReport, command_mark};
use crate::shell_integration::{FOLDER_NUMBERS, folder};
use crate::terminal_size::Size;

/// The parser of one shell's output and the OSC sequences that the role looks for, which keep
/// their state from read to read, because a sequence can end in a later read. `R` is the role,
/// and `read` gives each role a result of its own.
pub(crate) struct OutputReader<R> {
    parser: Processor<StdSyncHandler>,
    /// Frames the OSC sequences of every kind that the role finds, so each byte steps through
    /// one framing besides vte's and the images'.
    sequences: Sequences,
    role: R,
}

/// The role of a window, which shows the shell's terminal while it is connected.
pub(crate) struct WindowRole {
    /// The notifications whose parts wait, with their text, which the window posts.
    notifications: Notifications<NotificationText>,
    /// What the marks reported so far.
    report: CommandReport,
}

/// The role of the shell host, which keeps the shell's terminal for the next window (ADR 0009).
pub(crate) struct ShellHostRole {
    /// The notifications whose parts wait, with only whether they have text.
    notifications: Notifications<AnyText>,
}

/// What a window made of one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowRead {
    /// Whether the terminal changed what it shows, which it doesn't while every byte of the
    /// read waits in a synchronized update.
    pub(crate) shown: bool,
    /// The replies to the image commands, in order.
    pub(crate) replies: Vec<String>,
    /// What the OSC 133 marks of the read tell, or `None` when it ended no mark.
    pub(crate) commands: Option<MarkedCommands>,
    /// The first notification that the read finished. A terminal posts one notification per
    /// attention mark, so a later one in the same read would post nothing.
    pub(crate) notification: Option<NotificationText>,
}

/// What the OSC 133 marks of one read tell of the shell's commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MarkedCommands {
    /// The command report after the last of the marks.
    pub(crate) report: CommandReport,
    /// Whether a command started, which `report` doesn't tell of one that ended in the same
    /// read.
    pub(crate) started: bool,
}

/// What the shell host made of one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShellHostRead<'a> {
    /// The output for the window: the read, with the data of each image file that a program
    /// named in place of the file's name, and with an image command that a later read ends
    /// held back until then (`images::Advanced`).
    pub(crate) forward: Cow<'a, [u8]>,
    /// The last folder that the read reports.
    pub(crate) folder: Option<PathBuf>,
    /// Whether the program asked for attention: a bell rang, or a notification with text
    /// arrived, which counts as a bell for the attention mark (`docs/design.md`,
    /// Notifications).
    pub(crate) attention: bool,
    /// When the synchronized update in progress times out, which `end_sync` then acts on.
    pub(crate) deadline: Option<Instant>,
}

impl OutputReader<WindowRole> {
    /// A reader in the window's role that has read nothing.
    pub(crate) fn window() -> OutputReader<WindowRole> {
        OutputReader::finding(
            &[COMMAND_MARK_NUMBERS, NOTIFICATION_NUMBERS].concat(),
            WindowRole {
                notifications: Notifications::default(),
                report: CommandReport::default(),
            },
        )
    }

    /// Parses `bytes`, the next read of the shell's output, into the terminal and the images
    /// that `lock` locks. The marks of the read all arrived at `now`, which is asked after
    /// the locks end, and only for a read with a mark.
    // Every byte that a shell writes passes through here, so the terminal and its images
    // change in place.
    pub(crate) fn read<L: EventListener, T, I>(
        &mut self,
        bytes: &[u8],
        lock: impl FnOnce() -> (T, I),
        now: impl FnOnce() -> Instant,
    ) -> WindowRead
    where
        T: DerefMut<Target = Term<L>>,
        I: DerefMut<Target = Images>,
    {
        // The framing runs before the terminal's locks, which the view's paint waits for.
        let (marks, notification) = self.find(bytes);
        let (shown, replies) = {
            let (mut term, mut images) = lock();
            let advanced = images.advance(&mut self.parser, &mut *term, bytes, Forwarding::Off);
            (
                self.parser.sync_bytes_count() < bytes.len(),
                advanced.replies,
            )
        };
        WindowRead {
            shown,
            replies,
            commands: (!marks.is_empty()).then(|| self.take_marks(&marks, now())),
            notification,
        }
    }

    /// Parses `state`, the escape sequences that rebuild the shell host's terminal, into
    /// `term` and its `images`. The state holds no sequence that this role finds, so it isn't
    /// framed, and its image commands get no reply, because no program waits for one.
    pub(crate) fn rebuild<L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        images: &mut Images,
        state: &[u8],
    ) {
        let _ = images.advance(&mut self.parser, term, state, Forwarding::Off);
    }

    /// The marks that end in `bytes`, in order, and the first notification that they finish.
    fn find(&mut self, bytes: &[u8]) -> (Vec<CommandMark>, Option<NotificationText>) {
        let mut marks = Vec::new();
        let mut notification = None;
        self.frame(bytes, |role, sequence| {
            marks.extend(command_mark(sequence));
            let finished = role.notifications.take(sequence);
            notification = notification.take().or(finished);
        });
        (marks, notification)
    }

    /// What `marks`, which arrived at `now`, tell after the marks of the reads before.
    fn take_marks(&mut self, marks: &[CommandMark], now: Instant) -> MarkedCommands {
        self.role.report = marks
            .iter()
            .fold(self.role.report, |report, &mark| report.after(mark, now));
        MarkedCommands {
            report: self.role.report,
            started: marks.contains(&CommandMark::CommandStart),
        }
    }
}

impl OutputReader<ShellHostRole> {
    /// A reader in the shell host's role that has read nothing.
    pub(crate) fn shell_host() -> OutputReader<ShellHostRole> {
        OutputReader::finding(
            &[NOTIFICATION_NUMBERS, FOLDER_NUMBERS].concat(),
            ShellHostRole {
                notifications: Notifications::default(),
            },
        )
    }

    /// Parses `bytes`, the next read of the shell's output, into `term` and its `images`.
    /// `take_bell` says whether the terminal's bell rang since it was last asked, and is
    /// asked once, after the parse. The terminal answers no query (ADR 0009), so the replies
    /// to the image commands go nowhere.
    // Every byte that a shell writes passes through here, so the terminal and its images
    // change in place.
    pub(crate) fn read<'a, L: EventListener>(
        &mut self,
        term: &mut Term<L>,
        images: &mut Images,
        bytes: &'a [u8],
        take_bell: impl FnOnce() -> bool,
    ) -> ShellHostRead<'a> {
        let (folder, notified) = self.find(bytes);
        let advanced = images.advance(&mut self.parser, term, bytes, Forwarding::On);
        // The bell is taken also when a notification arrived, or it would count for the next
        // read.
        let rang = take_bell();
        ShellHostRead {
            forward: advanced.forward.unwrap_or(Cow::Borrowed(bytes)),
            folder,
            attention: rang || notified,
            deadline: self.sync_deadline(),
        }
    }

    /// The last folder that `bytes` report, and whether they finish a notification with text.
    fn find(&mut self, bytes: &[u8]) -> (Option<PathBuf>, bool) {
        let mut last_folder = None;
        let mut notified = false;
        self.frame(bytes, |role, sequence| {
            if let Some(folder) = folder(sequence) {
                last_folder = Some(folder);
            }
            notified |= role.notifications.take(sequence).is_some();
        });
        (last_folder, notified)
    }
}

impl<R> OutputReader<R> {
    /// A reader in `role` that finds the OSC sequences of `numbers` and has read nothing.
    fn finding(numbers: &[&'static [u8]], role: R) -> OutputReader<R> {
        OutputReader {
            parser: Processor::new(),
            sequences: Sequences::keeping(numbers),
            role,
        }
    }

    /// Hands `found` each sequence that ends in `bytes` and that the role looks for.
    // Every byte that a shell writes passes through here, so the framing and the role change
    // in place.
    fn frame(&mut self, bytes: &[u8], mut found: impl FnMut(&mut R, Sequence)) {
        // The image scanner hands the OSC sequences that it doesn't take to vte unchanged, so
        // they are framed in the whole read (`docs/facts.md`, alacritty_terminal).
        for &byte in bytes {
            if let Some(sequence) = self.sequences.step(byte) {
                found(&mut self.role, sequence);
            }
        }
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

/// Reflows `term` to the shell's new `size`, whose character cells size the later placements
/// of `images`. A screen with empty rows at its bottom keeps its top row (`docs/design.md`,
/// Terminal features).
pub(crate) fn resize<L: EventListener>(term: &mut Term<L>, images: &mut Images, size: Size) {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        // `Term::resize` then finds the primary screen at its new size and leaves it alone.
        with_primary_screen(term, |term, _| {
            top_row::resize(term, size, |term, size| {
                term.grid_mut()
                    .resize(true, size.screen_lines(), size.columns());
            });
        });
        term.resize(size);
    } else {
        top_row::resize(term, size, Term::resize);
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
