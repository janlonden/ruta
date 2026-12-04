//! A shell on a PTY in the shell host: its start, and the thread that reads its output, writes
//! its input and resizes it. The shell host keeps no terminal state, so the raw bytes go to
//! the caller instead of to alacritty's `EventLoop`, which parses them into a `Term`. This
//! module is in the edge layer.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use alacritty_terminal::event::OnResize;
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite};
use anyhow::Context;
use polling::{Event, Events, PollMode, Poller};

use super::{Size, tty_options};
use crate::shell_program::Shell;

/// The keys that alacritty's `register` gives the PTY's file and the pipe of its child's
/// signals. `alacritty_terminal` 0.26 keeps its names for them private on macOS and Linux, and
/// makes them public on Windows, where they differ.
#[cfg(unix)]
const PTY_READ_WRITE_TOKEN: usize = 0;
#[cfg(unix)]
const PTY_CHILD_EVENT_TOKEN: usize = 1;
#[cfg(windows)]
use tty::windows::{PTY_CHILD_EVENT_TOKEN, PTY_READ_WRITE_TOKEN};

/// The bytes of one read from the PTY.
const READ_SIZE: usize = 64 * 1024;

/// The reads of one wakeup, so that a program that writes without pause doesn't keep its
/// input and its resizes waiting.
const READS_PER_WAKEUP: usize = 16;

/// A shell that runs on a PTY, before the thread that serves it starts.
pub(crate) struct HostedPty {
    pty: tty::Pty,
    pid: u32,
    poller: Arc<Poller>,
    commands: Receiver<Command>,
}

/// What the shell host tells the thread of a shell. Dropping it ends the shell.
pub(crate) struct PtyControl {
    poller: Arc<Poller>,
    commands: Sender<Command>,
}

enum Command {
    Input(Vec<u8>),
    Resize(Size),
    End,
}

/// How the thread of a shell ends.
enum Finish {
    /// The shell exited after its last output.
    Exited,
    /// The shell host ended the shell.
    Ended,
}

/// Starts `shell` in `folder` on a new PTY of `size`.
///
/// # Errors
///
/// Returns the error of the system call that failed when the PTY, the shell or the poller
/// can't be made.
pub(crate) fn spawn(
    shell: &Shell,
    folder: &Path,
    size: Size,
) -> anyhow::Result<(HostedPty, PtyControl)> {
    // The shell host may have started in a new process group, whose processes ignore Ctrl+C.
    #[cfg(windows)]
    crate::process::pass_ctrl_c_to_children();
    let pty = tty::new(&tty_options(shell, folder), size.into(), 0)
        .context("opening a PTY for the shell")?;
    #[cfg(unix)]
    let pid = pty.child().id();
    #[cfg(windows)]
    let pid = pty
        .child_watcher()
        .pid()
        .context("reading the process id of the shell")?
        .get();
    let poller = Arc::new(Poller::new().context("making the poller of the PTY")?);
    let (sender, commands) = mpsc::channel();
    let hosted = HostedPty {
        pty,
        pid,
        poller: Arc::clone(&poller),
        commands,
    };
    let control = PtyControl {
        poller,
        commands: sender,
    };
    Ok((hosted, control))
}

impl HostedPty {
    /// The process id of the shell.
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    /// Starts the thread that hands each read of the shell's output to `output`, and calls
    /// `exited` after the last one once the shell exited by itself.
    ///
    /// # Errors
    ///
    /// Returns the system's error when the thread can't start. The shell then ends.
    pub(crate) fn run(
        self,
        output: impl FnMut(&[u8]) + Send + 'static,
        exited: impl FnOnce() + Send + 'static,
    ) -> anyhow::Result<()> {
        std::thread::Builder::new()
            .name("shell".into())
            .spawn(move || {
                if let Finish::Exited = self.serve(output) {
                    exited();
                }
            })
            .context("starting the thread of the shell")?;
        Ok(())
    }

    /// Reads, writes and resizes until the shell exits or the shell host ends it. Dropping
    /// the PTY at the end hangs up the shell.
    fn serve(mut self, mut output: impl FnMut(&[u8])) -> Finish {
        let mut interest = Event::readable(0);
        // SAFETY: the PTY's sources live in `self.pty`, which stays alive until after the
        // `deregister` at the end of this function.
        if unsafe { self.pty.register(&self.poller, interest, PollMode::Level) }.is_err() {
            return Finish::Exited;
        }
        let mut events = Events::new();
        let mut buffer = vec![0; READ_SIZE];
        let mut unwritten = VecDeque::new();
        let finish = loop {
            events.clear();
            match self.poller.wait(&mut events, None) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break Finish::Exited,
            }
            if let Some(finish) = self.take_commands(&mut unwritten) {
                break finish;
            }
            let mut exited = false;
            for event in events.iter() {
                match event.key {
                    PTY_CHILD_EVENT_TOKEN => {
                        exited = matches!(self.pty.next_child_event(), Some(ChildEvent::Exited(_)));
                    }
                    PTY_READ_WRITE_TOKEN
                        if event.readable && self.read(&mut buffer, &mut output).is_err() =>
                    {
                        exited = true;
                    }
                    _ => {}
                }
            }
            if exited {
                // The last output may still wait in the PTY after the shell exited, and a
                // read error leaves nothing to read.
                let _ = self.read(&mut buffer, &mut output);
                break Finish::Exited;
            }
            self.write(&mut unwritten);
            if interest.writable == unwritten.is_empty() {
                interest.writable = !unwritten.is_empty();
                if self
                    .pty
                    .reregister(&self.poller, interest, PollMode::Level)
                    .is_err()
                {
                    break Finish::Exited;
                }
            }
        };
        // The poller goes away with this thread, so a failure to deregister changes nothing.
        let _ = self.pty.deregister(&self.poller);
        finish
    }

    /// Handles the commands that arrived, or says how the thread ends.
    fn take_commands(&mut self, unwritten: &mut VecDeque<u8>) -> Option<Finish> {
        loop {
            match self.commands.try_recv() {
                Ok(Command::Input(bytes)) => unwritten.extend(bytes),
                Ok(Command::Resize(size)) => self.pty.on_resize(size.into()),
                Ok(Command::End) | Err(TryRecvError::Disconnected) => return Some(Finish::Ended),
                Err(TryRecvError::Empty) => return None,
            }
        }
    }

    /// Reads what the PTY has, up to `READS_PER_WAKEUP` reads.
    fn read(&mut self, buffer: &mut [u8], output: &mut impl FnMut(&[u8])) -> io::Result<()> {
        for _ in 0..READS_PER_WAKEUP {
            match self.pty.reader().read(buffer) {
                // macOS reads nothing once the shell's side is closed, and Windows reads
                // nothing while the pseudo console has no output.
                Ok(0) => return Ok(()),
                Ok(read) => output(&buffer[..read]),
                Err(error) => match error.kind() {
                    ErrorKind::WouldBlock => return Ok(()),
                    ErrorKind::Interrupted => {}
                    // On Linux a read fails with EIO once the shell's side is closed, and the
                    // child event follows.
                    #[cfg(unix)]
                    _ if error.raw_os_error() == Some(libc::EIO) => return Ok(()),
                    _ => return Err(error),
                },
            }
        }
        Ok(())
    }

    /// Writes as much of `unwritten` as the PTY takes without waiting.
    fn write(&mut self, unwritten: &mut VecDeque<u8>) {
        while !unwritten.is_empty() {
            let (front, _) = unwritten.as_slices();
            match self.pty.writer().write(front) {
                Ok(0) => return,
                Ok(written) => {
                    unwritten.drain(..written);
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                // The shell's side is closed, so nothing would read the input.
                Err(_) => {
                    unwritten.clear();
                    return;
                }
            }
        }
    }
}

impl PtyControl {
    /// Sends `bytes` to the shell as if they were typed.
    pub(crate) fn write(&self, bytes: Vec<u8>) {
        self.send(Command::Input(bytes));
    }

    /// Gives the PTY a new size, which tells the program with SIGWINCH.
    pub(crate) fn resize(&self, size: Size) {
        self.send(Command::Resize(size));
    }

    fn send(&self, command: Command) {
        // Both fail only once the thread of the shell has ended, and then nothing would read
        // the command.
        let _ = self.commands.send(command);
        let _ = self.poller.notify();
    }
}

impl Drop for PtyControl {
    fn drop(&mut self) {
        self.send(Command::End);
    }
}
