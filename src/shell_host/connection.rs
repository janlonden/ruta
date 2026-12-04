//! A window's connection to the shell host: it starts the shell host when none listens, asks
//! it to open, resize and end shells, and feeds each shell's output into the terminal state
//! of its terminal. This module is in the edge layer.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use anyhow::{Context, bail};

use super::protocol::{ShellId, ToHost, ToWindow, VERSION};
use super::{FLAG, Frames};
use crate::pty::{Event, Listener, Size};
use crate::shell_program::Shell;

/// How long a window waits for the shell host to start, and for an answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// How often a window tries to connect while the shell host starts.
const CONNECT_INTERVAL: Duration = Duration::from_millis(10);

/// A connection to the shell host. Dropping the last handle closes it.
pub(crate) struct Connection {
    writer: Mutex<UnixStream>,
    /// The answers to requests, held for the whole of a request so that answers can't cross.
    answers: Mutex<Receiver<ToWindow>>,
    feeds: Arc<Feeds>,
}

/// The terminal states that the reader thread feeds.
#[derive(Default)]
struct Feeds {
    by_shell: Mutex<HashMap<ShellId, Feed>>,
    /// The feed of the shell that a request opens or attaches, until its answer names it.
    waiting: Mutex<Option<Feed>>,
}

/// The terminal state of one shell, and the parser that writes its output into it.
struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
}

/// Locks `mutex`. A thread that panicked while it held the lock left whole maps behind.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Connection {
    /// Connects to the shell host at `socket`, and starts `program` as the shell host first
    /// when none listens.
    ///
    /// # Errors
    ///
    /// Returns why the last try to connect failed when no shell host answers within
    /// `PATIENCE`, or the error of starting `program`.
    pub(crate) fn connect_or_start(
        socket: &Path,
        program: &Path,
    ) -> anyhow::Result<Arc<Connection>> {
        if let Ok(connection) = Connection::connect(socket) {
            return Ok(connection);
        }
        let mut child = Command::new(program)
            .arg(FLAG)
            .arg(socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting the shell host {}", program.display()))?;
        // The shell host outlives a quit, and when it exits while Ruta runs, the thread takes
        // its exit status so it leaves no zombie. A failed wait leaves only the zombie.
        let _ = std::thread::Builder::new()
            .name("shell host waiter".into())
            .spawn(move || child.wait());
        let start = Instant::now();
        loop {
            match Connection::connect(socket) {
                Ok(connection) => return Ok(connection),
                Err(error) if start.elapsed() >= PATIENCE => {
                    return Err(error.context("the shell host didn't answer"));
                }
                Err(_) => std::thread::sleep(CONNECT_INTERVAL),
            }
        }
    }

    /// Connects to the shell host at `socket` and checks that it speaks this version.
    ///
    /// # Errors
    ///
    /// Returns the error of the socket, or says that the shell host speaks another version.
    pub(crate) fn connect(socket: &Path) -> anyhow::Result<Arc<Connection>> {
        let mut stream = UnixStream::connect(socket)
            .with_context(|| format!("connecting to the shell host at {}", socket.display()))?;
        stream.write_all(&ToHost::Hello { version: VERSION }.encode())?;
        stream.set_read_timeout(Some(PATIENCE))?;
        let mut frames = Frames::default();
        let mut hello = None;
        while hello.is_none() {
            let open = frames
                .read(&mut stream, |body| hello = ToWindow::decode(body))
                .context("waiting for the shell host's hello")?;
            if !open {
                bail!("the shell host closed the connection");
            }
        }
        match hello {
            Some(ToWindow::Hello { version }) if version == VERSION => {}
            Some(ToWindow::Hello { version }) => {
                bail!("the shell host speaks version {version}, and this Ruta version {VERSION}")
            }
            _ => bail!("the shell host answered the hello with something else"),
        }
        stream.set_read_timeout(None)?;
        let reader = stream.try_clone()?;
        let feeds = Arc::new(Feeds::default());
        let (answers, answer) = mpsc::channel();
        let reading = Arc::clone(&feeds);
        std::thread::Builder::new()
            .name("shell host connection".into())
            .spawn(move || read(reader, frames, &reading, &answers))
            .context("starting the reader of the shell host's connection")?;
        Ok(Arc::new(Connection {
            writer: Mutex::new(stream),
            answers: Mutex::new(answer),
            feeds,
        }))
    }

    /// Opens `shell` in `folder` on a PTY of `size`, and feeds its output into `term`. Returns
    /// the shell's number and process id.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    pub(crate) fn open(
        &self,
        shell: &Shell,
        folder: &Path,
        size: Size,
        term: Arc<FairMutex<Term<Listener>>>,
        listener: Listener,
    ) -> anyhow::Result<(ShellId, u32)> {
        let message = ToHost::Open {
            program: shell.program.clone(),
            args: shell.args.clone(),
            folder: folder.to_path_buf(),
            size,
        };
        match self.request(&message, Some(Feed::new(term, listener)))? {
            ToWindow::Opened { shell, pid } => Ok((shell, pid)),
            ToWindow::NotOpened { problem } => bail!(problem),
            other => bail!("the shell host answered the open with {other:?}"),
        }
    }

    /// Sends `bytes` to the shell as if they were typed.
    pub(crate) fn input(&self, shell: ShellId, bytes: &[u8]) {
        self.send(&ToHost::Input {
            shell,
            bytes: bytes.to_vec(),
        });
    }

    /// Gives the shell's PTY a new size.
    pub(crate) fn resize(&self, shell: ShellId, size: Size) {
        self.send(&ToHost::Resize { shell, size });
    }

    /// Hangs up the shell. Its later output is lost.
    pub(crate) fn end(&self, shell: ShellId) {
        lock(&self.feeds.by_shell).remove(&shell);
        self.send(&ToHost::End { shell });
    }

    /// Hangs up every shell of the shell host.
    pub(crate) fn end_all(&self) {
        lock(&self.feeds.by_shell).clear();
        self.send(&ToHost::EndAll);
    }

    /// Every shell of the shell host.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "ticket 04 lists the shells at a launch")
    )]
    pub(crate) fn list(&self) -> anyhow::Result<Vec<super::protocol::ListedShell>> {
        match self.request(&ToHost::List, None)? {
            ToWindow::Shells(shells) => Ok(shells),
            other => bail!("the shell host answered the list with {other:?}"),
        }
    }

    /// The kept output of `shell` and where its unreceived bytes start, or `None` when the
    /// shell is gone. Its later output goes into `term`.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "ticket 04 replays the shells at a launch")
    )]
    pub(crate) fn attach(
        &self,
        shell: ShellId,
        term: Arc<FairMutex<Term<Listener>>>,
        listener: Listener,
    ) -> anyhow::Result<Option<(Vec<u8>, usize)>> {
        let message = ToHost::Attach { shell };
        match self.request(&message, Some(Feed::new(term, listener)))? {
            ToWindow::Replay {
                bytes, unreceived, ..
            } => Ok(Some((bytes, unreceived))),
            ToWindow::Ended { .. } => Ok(None),
            other => bail!("the shell host answered the attach with {other:?}"),
        }
    }

    /// Sends `message` and waits for its answer. `feed` is the terminal state of the shell
    /// that the answer names.
    fn request(&self, message: &ToHost, feed: Option<Feed>) -> anyhow::Result<ToWindow> {
        let answers = lock(&self.answers);
        *lock(&self.feeds.waiting) = feed;
        lock(&self.writer)
            .write_all(&message.encode())
            .context("writing to the shell host")?;
        answers
            .recv_timeout(PATIENCE)
            .context("waiting for the shell host's answer")
    }

    /// Sends a message that has no answer.
    fn send(&self, message: &ToHost) {
        // A write fails only once the shell host is gone. The reader then ends every terminal,
        // so the message has nothing left to reach.
        let _ = lock(&self.writer).write_all(&message.encode());
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // The reader thread ends when the socket closes. A socket that is already closed has
        // nothing to shut down.
        let _ = lock(&self.writer).shutdown(Shutdown::Both);
    }
}

impl Feed {
    fn new(term: Arc<FairMutex<Term<Listener>>>, listener: Listener) -> Feed {
        Feed {
            term,
            listener,
            parser: Processor::new(),
        }
    }

    /// Parses `bytes` into the terminal state and asks the view to draw it, unless every byte
    /// waits in a synchronized update.
    fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut *self.term.lock(), bytes);
        if self.parser.sync_bytes_count() < bytes.len() {
            self.listener.send_event(Event::Wakeup);
        }
    }

    /// When the synchronized update in progress times out.
    fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    fn end_sync(&mut self) {
        self.parser.stop_sync(&mut *self.term.lock());
        self.listener.send_event(Event::Wakeup);
    }
}

/// Reads the shell host's messages until the connection closes, and then ends every terminal.
fn read(mut stream: UnixStream, mut frames: Frames, feeds: &Feeds, answers: &Sender<ToWindow>) {
    loop {
        // A synchronized update that times out shows what it held, so the read waits no
        // longer than the first one's deadline.
        let deadline = lock(&feeds.by_shell)
            .values()
            .filter_map(Feed::sync_deadline)
            .min();
        let wait = deadline.map(|deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1))
        });
        if stream.set_read_timeout(wait).is_err() {
            break;
        }
        let mut valid = true;
        let read = frames.read(&mut stream, |body| match ToWindow::decode(body) {
            Some(message) => handle(message, feeds, answers),
            None => valid = false,
        });
        match read {
            Ok(true) if valid => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                let now = Instant::now();
                lock(&feeds.by_shell)
                    .values_mut()
                    .filter(|feed| feed.sync_deadline().is_some_and(|deadline| deadline <= now))
                    .for_each(Feed::end_sync);
            }
            _ => break,
        }
    }
    for (_, feed) in lock(&feeds.by_shell).drain() {
        feed.listener.send_event(Event::Exit);
    }
}

/// Feeds output to its terminal, closes the terminal of a shell that ended, and hands answers
/// to the request that waits.
fn handle(message: ToWindow, feeds: &Feeds, answers: &Sender<ToWindow>) {
    match message {
        ToWindow::Output { shell, bytes } => {
            if let Some(feed) = lock(&feeds.by_shell).get_mut(&shell) {
                feed.advance(&bytes);
            }
        }
        ToWindow::Ended { shell } => match lock(&feeds.by_shell).remove(&shell) {
            // alacritty's `EventLoop` sends `Exit` after the last output, and so does this.
            Some(feed) => feed.listener.send_event(Event::Exit),
            // Only an attach to a shell that is gone gets an end for a shell without a feed.
            None => answer(message, answers),
        },
        ToWindow::Opened { shell, .. } | ToWindow::Replay { shell, .. } => {
            if let Some(feed) = lock(&feeds.waiting).take() {
                lock(&feeds.by_shell).insert(shell, feed);
            }
            answer(message, answers);
        }
        ToWindow::Hello { .. } | ToWindow::NotOpened { .. } | ToWindow::Shells(_) => {
            answer(message, answers);
        }
    }
}

fn answer(message: ToWindow, answers: &Sender<ToWindow>) {
    // The send fails only once the connection is dropped, and then no request waits.
    let _ = answers.send(message);
}
