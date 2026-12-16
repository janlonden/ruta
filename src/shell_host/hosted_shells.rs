//! The shells that the shell host owns and the windows that are connected to it, with every
//! decision about them: which window gets a shell's output, whether a reported folder is new,
//! when a terminal file is due and when it goes, and when the shell host is done. It takes
//! what happened and returns what `serve` then does, and holds no thread, lock, socket, file
//! or PTY. This module is in the pure core, and its shells change in place, as
//! `docs/rust-standards.md` allows on a hot path.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use super::parsed::{Delivery, ParsedTerminal};
use super::protocol::{
    self, HostId, ListedShell, RequestId, RunningShells, ShellId, ShellStart, ToHost, ToWindow,
    VERSION,
};
use super::terminal_file::{self, Occasion, TerminalFile};
use crate::claude_session::SessionId;
use crate::shell_program::Shell;
use crate::terminal_size::Size;

/// The number the shell host gives a window's connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct WindowId(u64);

/// A frame for a connected window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WindowFrame {
    pub(crate) window: WindowId,
    pub(crate) frame: Vec<u8>,
}

impl WindowFrame {
    fn of(window: WindowId, message: &ToWindow) -> WindowFrame {
        WindowFrame {
            window,
            frame: message.encode(),
        }
    }
}

/// What the shell host does after a window's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AfterMessage {
    Nothing,
    /// Sends the frames, in their order.
    Send(Vec<WindowFrame>),
    /// Starts a shell as `start` says, and then tells `HostedShells::started` of it, or the
    /// window why it couldn't start.
    Start {
        request: RequestId,
        start: ShellStart,
    },
    /// Writes `bytes` to the PTY of `shell`, as if they were typed.
    Input {
        shell: ShellId,
        bytes: Vec<u8>,
    },
    /// Gives the PTY of `shell` the size `size`.
    Resize {
        shell: ShellId,
        size: Size,
    },
    /// Hangs up `shells`, which a window ended, and removes the terminal files named `files`.
    /// The names are decided with the end of the shells, so the signal of a logout that
    /// comes before the removal keeps no file of a terminal that the user closed. They are
    /// none when the session had ended before the shells did.
    End {
        shells: Vec<ShellId>,
        files: Vec<String>,
    },
    /// Wakes the thread that writes the terminal files, because a file is due that wasn't.
    WakeWriter,
}

/// What the shell host does after a read of a shell's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AfterOutput {
    /// When the synchronized update in progress times out, which `HostedShells::end_sync`
    /// then acts on.
    pub(crate) deadline: Option<Instant>,
    /// The output for the shell's window, which goes before the shell host resolves
    /// `reported`.
    pub(crate) output: Option<WindowFrame>,
    /// The folder that the read reports, as the shell wrote it, when the shell wrote its last
    /// report differently. The shell host resolves its links, which reads the disk and can
    /// take as long as a network mount takes to answer, without the lock that `HostedShells`
    /// is under, and then tells `HostedShells::folder_resolved`.
    pub(crate) reported: Option<PathBuf>,
    /// Whether the thread that writes the terminal files must wake, because the shell's file
    /// had all its output until this read.
    pub(crate) wakes_writer: bool,
}

/// A shell that exited by itself. Whether its terminal file goes is asked late, with
/// `HostedShells::file_to_remove`, and not decided at the exit as for a shell that a window
/// ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExitedShell(ShellId);

/// What the shell host does after a shell exited by itself.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AfterExit {
    /// The message that the shell ended, for its window.
    pub(crate) ended: Option<WindowFrame>,
    /// The shell, for `HostedShells::file_to_remove`.
    pub(crate) exited: ExitedShell,
}

/// When the thread that writes the terminal files writes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NextWrite {
    /// A terminal's file is due.
    Now,
    /// The first file is due after this long, unless output arrives before.
    After(Duration),
    /// Every file has all the output of its terminal, so the thread waits until an output or
    /// a change to a file wakes it.
    WhenWoken,
    /// The shell host is done.
    Never,
}

/// A shell that the shell host owns.
pub(crate) struct HostedShell {
    pid: u32,
    size: Size,
    /// The lines of scrollback that `parsed` keeps, which a window that attaches the shell
    /// keeps too.
    scrollback: usize,
    /// The program that the shell's start named.
    program: Shell,
    parsed: ParsedTerminal,
    /// The window that receives the shell's output.
    window: Option<WindowId>,
    /// The last folder the shell reported through shell integration (ADR 0005), with its
    /// links resolved, which the terminal doesn't keep.
    folder: Option<PathBuf>,
    /// The last folder the shell reported, as the shell wrote it.
    written_folder: Option<PathBuf>,
    /// When the latest output that the shell's file lacks arrived, or `None` when the file
    /// has all of it.
    last_unwritten_output: Option<Instant>,
    /// The Claude Code session that the window last named for the shell's foreground.
    claude_session: Option<SessionId>,
}

impl HostedShell {
    /// The shell with the process `pid` that started as `start` says, which no window
    /// receives yet. Its terminal parses the restored text, which can be 4 MiB, so the caller
    /// makes the shell before it takes the lock that `HostedShells` is under.
    pub(crate) fn started(start: &ShellStart, pid: u32) -> HostedShell {
        let mut parsed = ParsedTerminal::new(start.size, start.scrollback);
        // The window shows the text too, and the shell's first output starts the write of the
        // terminal's file with it.
        parsed.advance(&start.restored_text, Delivery::Sent);
        HostedShell {
            pid,
            size: start.size,
            scrollback: start.scrollback,
            program: start.shell.clone(),
            parsed,
            window: None,
            folder: None,
            written_folder: None,
            last_unwritten_output: None,
            claude_session: None,
        }
    }

    /// The folder that the shell reported as `written` in a read, when the shell wrote its
    /// last report differently, which it then keeps as the last one. A shell with integration
    /// reports its folder at each prompt, and resolving a folder's links reads the disk on the
    /// output thread and takes the shell host's lock again, so only such a report is resolved.
    fn changed_report(&mut self, written: Option<PathBuf>) -> Option<PathBuf> {
        let written = written.filter(|written| self.written_folder.as_ref() != Some(written))?;
        self.written_folder = Some(written.clone());
        Some(written)
    }

    /// Makes the shell's file due for a write at `now`, as new output does, and returns
    /// whether it wasn't due before. A write that the shell's output had made due keeps its
    /// time.
    fn make_due(&mut self, now: Instant) -> bool {
        let was_written = self.last_unwritten_output.is_none();
        self.last_unwritten_output.get_or_insert(now);
        was_written
    }
}

/// Whether output that goes to `window` reaches one.
fn delivery_to(window: Option<WindowId>) -> Delivery {
    match window {
        Some(_) => Delivery::Sent,
        None => Delivery::Kept,
    }
}

/// `AfterMessage::WakeWriter` when a file `became_due`.
fn wake_writer_when(became_due: bool) -> AfterMessage {
    if became_due {
        AfterMessage::WakeWriter
    } else {
        AfterMessage::Nothing
    }
}

/// The shells of a shell host and the windows that are connected to it.
pub(crate) struct HostedShells {
    /// The shell host's number, which the names of its terminal files hold.
    host: HostId,
    shells: BTreeMap<ShellId, HostedShell>,
    windows: BTreeSet<WindowId>,
    next_shell: u64,
    next_window: u64,
    /// Set once the last shell has ended with no window connected.
    done: bool,
    /// Set at the signal of a logout or a shutdown, after which no terminal file is removed.
    session_ended: bool,
}

impl HostedShells {
    /// The shell host with the number `host`, before its first window and shell.
    pub(crate) fn new(host: HostId) -> HostedShells {
        HostedShells {
            host,
            shells: BTreeMap::new(),
            windows: BTreeSet::new(),
            next_shell: 0,
            next_window: 0,
            done: false,
            session_ended: false,
        }
    }

    /// A window connected. Returns the number that names it from now on.
    pub(crate) fn connect(&mut self) -> WindowId {
        let window = WindowId(self.next_window);
        self.next_window += 1;
        self.windows.insert(window);
        window
    }

    /// The window went away. Its shells keep running, and their output goes into their parsed
    /// terminals only.
    pub(crate) fn disconnect(&mut self, window: WindowId) {
        self.windows.remove(&window);
        self.shells
            .values_mut()
            .filter(|shell| shell.window == Some(window))
            .for_each(|shell| shell.window = None);
    }

    /// The connected window that receives the output of the shell `id`.
    fn window_of(&self, id: ShellId) -> Option<WindowId> {
        self.shells
            .get(&id)
            .and_then(|shell| shell.window)
            .filter(|window| self.windows.contains(window))
    }

    /// The names of the terminal files that go with the shells `ended`, which a window ends
    /// now: none once the session has ended, after which the system ends the shells and their
    /// files are for the next launch.
    fn files_of(&self, ended: &[ShellId]) -> Vec<String> {
        if self.session_ended {
            return Vec::new();
        }
        ended
            .iter()
            .map(|&id| terminal_file::file_name(self.host, id))
            .collect()
    }

    /// The name of the terminal file that goes with the shell `exited`, or `None` once the
    /// session has ended. The shell host asks once it holds the lock of the disk, and not at
    /// the exit: the write at the end of the session skips a shell that is gone, so a removal
    /// that was decided before the signal and came after that write would take the last text
    /// of a shell that the user didn't close.
    #[must_use]
    pub(crate) fn file_to_remove(&self, exited: &ExitedShell) -> Option<String> {
        (!self.session_ended).then(|| terminal_file::file_name(self.host, exited.0))
    }

    /// What the shell host does after `message` from `window`, which arrived at `now`.
    #[must_use]
    pub(crate) fn message(
        &mut self,
        window: WindowId,
        message: ToHost,
        now: Instant,
    ) -> AfterMessage {
        match message {
            ToHost::Hello { .. } => {
                let shells = self.shells.len() as u32;
                let hello = ToWindow::Hello {
                    version: VERSION,
                    shells,
                };
                AfterMessage::Send(vec![WindowFrame::of(window, &hello)])
            }
            ToHost::Open { request, start } => AfterMessage::Start { request, start },
            ToHost::Input { shell, bytes } => {
                if self.shells.contains_key(&shell) {
                    AfterMessage::Input { shell, bytes }
                } else {
                    AfterMessage::Nothing
                }
            }
            ToHost::Resize { shell, size } => self.resize(shell, size),
            ToHost::End { shell } => {
                self.shells.remove(&shell);
                let files = self.files_of(&[shell]);
                let shells = vec![shell];
                AfterMessage::End { shells, files }
            }
            ToHost::EndAll => {
                let shells: Vec<ShellId> = std::mem::take(&mut self.shells).into_keys().collect();
                let files = self.files_of(&shells);
                AfterMessage::End { shells, files }
            }
            ToHost::List { request } => {
                let running = self.running();
                let shells = ToWindow::Shells { request, running };
                AfterMessage::Send(vec![WindowFrame::of(window, &shells)])
            }
            ToHost::Attach { request, shell } => self.attach(window, request, shell),
            ToHost::Detach { shell } => {
                if let Some(shell) = self.shells.get_mut(&shell)
                    && shell.window == Some(window)
                {
                    shell.window = None;
                }
                AfterMessage::Nothing
            }
            ToHost::ClaudeSession { shell, session } => {
                self.record_claude_session(shell, session, now)
            }
            ToHost::ClearScrollback { shell } => self.clear_scrollback(shell, now),
            ToHost::HandOver { request } => self.hand_over(window, request),
        }
    }

    /// Reflows the terminal of the shell `id` to `size`, which its PTY gets too.
    fn resize(&mut self, id: ShellId, size: Size) -> AfterMessage {
        let Some(shell) = self.shells.get_mut(&id) else {
            return AfterMessage::Nothing;
        };
        shell.size = size;
        shell.parsed.resize(size);
        AfterMessage::Resize { shell: id, size }
    }

    /// Every shell, in the order of their numbers.
    fn running(&self) -> RunningShells {
        let shells = self
            .shells
            .iter()
            .map(|(&id, shell)| ListedShell {
                shell: id,
                pid: shell.pid,
                size: shell.size,
                scrollback: shell.scrollback,
                program: shell.program.clone(),
            })
            .collect();
        RunningShells {
            host: self.host,
            shells,
        }
    }

    /// Sends the state of the terminal of the shell `id` to `window`, which receives the
    /// shell's output from now on.
    fn attach(&mut self, window: WindowId, request: RequestId, id: ShellId) -> AfterMessage {
        let Some(shell) = self.shells.get_mut(&id) else {
            let not_attached = ToWindow::NotAttached { request };
            return AfterMessage::Send(vec![WindowFrame::of(window, &not_attached)]);
        };
        shell.window = Some(window);
        let replay = shell.parsed.take_replay();
        let frames = protocol::replay_frames(
            request,
            id,
            &replay.state,
            replay.bell,
            shell.folder.as_deref(),
        );
        AfterMessage::Send(
            frames
                .into_iter()
                .map(|frame| WindowFrame { window, frame })
                .collect(),
        )
    }

    /// Keeps the Claude Code session of the shell `id` for its file.
    fn record_claude_session(
        &mut self,
        id: ShellId,
        session: Option<SessionId>,
        now: Instant,
    ) -> AfterMessage {
        let Some(shell) = self.shells.get_mut(&id) else {
            return AfterMessage::Nothing;
        };
        if shell.claude_session == session {
            return AfterMessage::Nothing;
        }
        shell.claude_session = session;
        wake_writer_when(shell.make_due(now))
    }

    /// Drops the scrollback and the lines above the cursor from the terminal of the shell `id`,
    /// and from its file, so that neither a window that attaches it nor a launch after a
    /// restart shows them (`docs/design.md`, Terminal features).
    fn clear_scrollback(&mut self, id: ShellId, now: Instant) -> AfterMessage {
        let Some(shell) = self.shells.get_mut(&id) else {
            return AfterMessage::Nothing;
        };
        shell.parsed.clear_scrollback();
        wake_writer_when(shell.make_due(now))
    }

    /// Asks another connected window to open a window, for a second launch of the same
    /// program, and tells `window` whether one was there (`docs/design.md`, Windows and
    /// quitting).
    fn hand_over(&self, window: WindowId, request: RequestId) -> AfterMessage {
        let other = self.windows.iter().copied().find(|&other| other != window);
        let handed = other.is_some();
        let handed_over = ToWindow::HandedOver { request, handed };
        AfterMessage::Send(
            other
                .map(|other| WindowFrame::of(other, &ToWindow::OpenWindow))
                .into_iter()
                .chain([WindowFrame::of(window, &handed_over)])
                .collect(),
        )
    }

    /// Keeps `shell`, which started for the open that `window` sent with `request`, and whose
    /// output goes to that window. Returns the shell's number and the answer for the window,
    /// which goes before the shell's first output.
    #[must_use]
    pub(crate) fn started(
        &mut self,
        window: WindowId,
        request: RequestId,
        shell: HostedShell,
    ) -> (ShellId, WindowFrame) {
        let id = ShellId(self.next_shell);
        self.next_shell += 1;
        let opened = ToWindow::Opened {
            request,
            shell: id,
            pid: shell.pid,
        };
        let shell = HostedShell {
            window: Some(window),
            ..shell
        };
        self.shells.insert(id, shell);
        (id, WindowFrame::of(window, &opened))
    }

    /// Parses `bytes`, which the shell `id` wrote and the shell host read at `now`, into the
    /// shell's terminal. Returns `None` for a shell that is gone.
    // Every byte that a shell writes passes through here, so the shell changes in place.
    #[must_use]
    pub(crate) fn output(
        &mut self,
        id: ShellId,
        bytes: &[u8],
        now: Instant,
    ) -> Option<AfterOutput> {
        let window = self.window_of(id);
        let shell = self.shells.get_mut(&id)?;
        let parsed = shell.parsed.advance(bytes, delivery_to(window));
        // The frame goes to the window's writer thread, which owns it until it is written, so
        // each read gets a frame of its own, with the one copy of its bytes.
        let output = window.map(|window| WindowFrame {
            window,
            frame: protocol::output_frame(id, &parsed.forward, Vec::new()),
        });
        let wakes_writer = shell.last_unwritten_output.replace(now).is_none();
        Some(AfterOutput {
            deadline: parsed.deadline,
            output,
            reported: shell.changed_report(parsed.folder),
            wakes_writer,
        })
    }

    /// Keeps `folder` as the folder of the shell `id`: the one that `AfterOutput::reported`
    /// named, with its links resolved. Returns the message for the shell's window when the
    /// folder differs from the one the shell reported before, which follows the output that
    /// held the report. While the folder was resolved, the shell can have ended, and then
    /// nothing is kept or sent. Another window can have attached it too. That window got the
    /// folder before this one with the shell's state, and gets this one here.
    #[must_use]
    pub(crate) fn folder_resolved(&mut self, id: ShellId, folder: PathBuf) -> Option<WindowFrame> {
        let window = self.window_of(id);
        let shell = self.shells.get_mut(&id)?;
        if shell.folder.as_ref() == Some(&folder) {
            return None;
        }
        shell.folder = Some(folder.clone());
        window.map(|window| WindowFrame::of(window, &ToWindow::Folder { shell: id, folder }))
    }

    /// Ends the synchronized update of the shell `id` that timed out. Returns when the next
    /// one times out.
    pub(crate) fn end_sync(&mut self, id: ShellId) -> Option<Instant> {
        let delivery = delivery_to(self.window_of(id));
        self.shells.get_mut(&id)?.parsed.end_sync(delivery)
    }

    /// Forgets the shell `id`, which exited by itself.
    #[must_use]
    pub(crate) fn exited(&mut self, id: ShellId) -> AfterExit {
        let window = self.window_of(id);
        self.shells.remove(&id);
        AfterExit {
            ended: window.map(|window| WindowFrame::of(window, &ToWindow::Ended { shell: id })),
            exited: ExitedShell(id),
        }
    }

    /// Whether the shell host is done: it stays done once it had nothing left to do, with its
    /// last shell ended and no window connected (`docs/design.md`, Windows and quitting). The
    /// shell host asks after a shell exited and after a window went away.
    pub(crate) fn end_when_idle(&mut self) -> bool {
        self.done = self.done || (self.shells.is_empty() && self.windows.is_empty());
        self.done
    }

    /// Whether `end_when_idle` found the shell host done.
    pub(crate) fn is_done(&self) -> bool {
        self.done
    }

    /// The signal of a logout or a shutdown came. No terminal file is removed from now on.
    pub(crate) fn session_ends(&mut self) {
        self.session_ended = true;
    }

    /// Another program stopped the logout. The file of each shell that ends from now on is
    /// removed again.
    #[cfg(any(windows, test))]
    pub(crate) fn session_goes_on(&mut self) {
        self.session_ended = false;
    }

    /// When the thread that writes the terminal files writes next, at `now`, with files that
    /// are due once their terminal's output has stopped for `quiet`.
    pub(crate) fn next_write(&self, now: Instant, quiet: Duration) -> NextWrite {
        if self.done {
            return NextWrite::Never;
        }
        let last_outputs = self
            .shells
            .values()
            .map(|shell| shell.last_unwritten_output);
        match terminal_file::next_due(last_outputs, quiet) {
            Some(due) if due <= now => NextWrite::Now,
            Some(due) => NextWrite::After(due - now),
            None => NextWrite::WhenWoken,
        }
    }

    /// The name and the content of the file of each terminal that is due at `occasion`, which
    /// the shell host writes at `saved`. Each file then has all the output of its terminal.
    #[must_use]
    pub(crate) fn take_due_files(
        &mut self,
        occasion: Occasion,
        quiet: Duration,
        saved: SystemTime,
    ) -> Vec<(String, TerminalFile)> {
        let host = self.host;
        self.shells
            .iter_mut()
            .filter(|(_, shell)| {
                terminal_file::is_due(shell.last_unwritten_output, occasion, quiet)
            })
            .map(|(&id, shell)| {
                shell.last_unwritten_output = None;
                let file = TerminalFile {
                    saved,
                    text: shell.parsed.text(),
                    claude_session: shell.claude_session.clone(),
                };
                (terminal_file::file_name(host, id), file)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
