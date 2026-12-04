//! A window's connection to the shell host: it starts the shell host when none listens, asks
//! it to open, resize and end shells, and feeds each shell's output into the terminal state
//! of its terminal. This module is in the edge layer.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::net::Shutdown;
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
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::protocol::{ShellId, ToHost, ToWindow, VERSION};
use super::{FLAG, Frames, Stream};
use crate::pty::{Event, Listener, Replaying, ReportedFolder, Size};
use crate::shell_program::Shell;

/// How long a window waits for the shell host to start, and for an answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// How often a window tries to connect while the shell host starts.
const CONNECT_INTERVAL: Duration = Duration::from_millis(10);

/// A connection to the shell host. Dropping the last handle closes it.
pub(crate) struct Connection {
    /// `None` once `close` closed the connection. The reader holds the other handle of the
    /// stream, and the shell host sees the window go once both are gone.
    writer: Mutex<Option<Stream>>,
    /// The answers to requests, held for the whole of a request so that answers can't cross.
    answers: Mutex<Receiver<ToWindow>>,
    feeds: Arc<Feeds>,
    /// The asks of a second launch to open a new window, until the app takes them.
    window_requests: Mutex<Option<UnboundedReceiver<()>>>,
}

/// The terminal states that the reader thread feeds.
#[derive(Default)]
struct Feeds {
    by_shell: Mutex<HashMap<ShellId, Feed>>,
    /// The feed of the shell that a request opens or attaches, until its answer names it.
    waiting: Mutex<Option<Feed>>,
}

/// The terminal state of one shell, the parser that writes its output into it, and the last
/// folder the shell reported.
struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
    folder: ReportedFolder,
}

/// What the reader thread hands on besides the output: the answers to requests, and the asks
/// to open a window.
struct Answers {
    answers: Sender<ToWindow>,
    window_requests: UnboundedSender<()>,
}

/// A shell host that speaks another protocol version than this Ruta, and how many shells run
/// in it. A window can't talk to it, and can only end it (`docs/design.md`, Updates).
#[derive(Debug)]
pub(crate) struct OtherVersion {
    pub(crate) version: u32,
    pub(crate) shells: u32,
}

impl std::fmt::Display for OtherVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the shell host speaks version {}, and this Ruta version {VERSION}",
            self.version
        )
    }
}

impl std::error::Error for OtherVersion {}

/// Ends every shell of the shell host at `socket`, which speaks another protocol version, and
/// waits up to `PATIENCE` until it is gone, so that a launch starts a shell host of its own.
/// It sends only the hello and `EndAll`, whose bytes are the same in every version. The shell
/// host exits once no window is connected.
///
/// # Errors
///
/// Returns the error of the socket, or says that the shell host is still there, such as when
/// another window still uses it.
pub(crate) fn end_shell_host(socket: &Path) -> anyhow::Result<()> {
    {
        let mut stream = Stream::connect(socket)
            .with_context(|| format!("connecting to the shell host at {}", socket.display()))?;
        stream.write_all(&ToHost::Hello { version: VERSION }.encode())?;
        stream.write_all(&ToHost::EndAll.encode())?;
    }
    let start = Instant::now();
    while Stream::connect(socket).is_ok() {
        if start.elapsed() >= PATIENCE {
            bail!("the shell host at {} didn't end", socket.display());
        }
        std::thread::sleep(CONNECT_INTERVAL);
    }
    Ok(())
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
    /// Returns `OtherVersion` when the shell host that listens speaks another version, why
    /// the last try to connect failed when no shell host answers within `PATIENCE`, or the
    /// error of starting `program`.
    pub(crate) fn connect_or_start(
        socket: &Path,
        program: &Path,
    ) -> anyhow::Result<Arc<Connection>> {
        match Connection::connect(socket) {
            Ok(connection) => return Ok(connection),
            // A shell host that program starts would leave the socket to that one.
            Err(error) if error.is::<OtherVersion>() => return Err(error),
            Err(_) => {}
        }
        let mut command = Command::new(program);
        command
            .arg(FLAG)
            .arg(socket)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = crate::process::start_detached(&mut command)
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
    /// Returns the error of the socket, or `OtherVersion` when the shell host speaks another
    /// version.
    pub(crate) fn connect(socket: &Path) -> anyhow::Result<Arc<Connection>> {
        let mut stream = Stream::connect(socket)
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
            Some(ToWindow::Hello { version, .. }) if version == VERSION => {}
            Some(ToWindow::Hello { version, shells }) => {
                return Err(OtherVersion { version, shells }.into());
            }
            _ => bail!("the shell host answered the hello with something else"),
        }
        stream.set_read_timeout(None)?;
        let reader = stream.try_clone()?;
        let feeds = Arc::new(Feeds::default());
        let (answers, answer) = mpsc::channel();
        let (window_requests, window_requested) = unbounded();
        let reading = Arc::clone(&feeds);
        let handing = Answers {
            answers,
            window_requests,
        };
        std::thread::Builder::new()
            .name("shell host connection".into())
            .spawn(move || read(reader, frames, &reading, &handing))
            .context("starting the reader of the shell host's connection")?;
        Ok(Arc::new(Connection {
            writer: Mutex::new(Some(stream)),
            answers: Mutex::new(answer),
            feeds,
            window_requests: Mutex::new(Some(window_requested)),
        }))
    }

    /// Opens `shell` in `folder` on a PTY of `size`, feeds its output into `term`, and keeps
    /// the folders it reports in `reported`. Returns the shell's number and process id.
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
        reported: ReportedFolder,
    ) -> anyhow::Result<(ShellId, u32)> {
        let message = ToHost::Open {
            program: shell.program.clone(),
            args: shell.args.clone(),
            folder: folder.to_path_buf(),
            size,
        };
        match self.request(&message, Some(Feed::new(term, listener, reported)))? {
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

    /// Leaves the shell running in the shell host, which keeps its later output for the next
    /// window that attaches it.
    pub(crate) fn detach(&self, shell: ShellId) {
        lock(&self.feeds.by_shell).remove(&shell);
        self.send(&ToHost::Detach { shell });
    }

    /// Hangs up every shell of the shell host.
    pub(crate) fn end_all(&self) {
        lock(&self.feeds.by_shell).clear();
        self.send(&ToHost::EndAll);
    }

    /// Closes the connection and leaves every shell running in the shell host, for a quit.
    /// The terminals get no exit, and later messages go nowhere.
    pub(crate) fn close(&self) {
        lock(&self.feeds.by_shell).clear();
        if let Some(writer) = lock(&self.writer).take() {
            // A socket that is already closed has nothing to shut down.
            let _ = writer.shutdown(Shutdown::Both);
        }
    }

    /// Every shell of the shell host.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn list(&self) -> anyhow::Result<Vec<super::protocol::ListedShell>> {
        match self.request(&ToHost::List, None)? {
            ToWindow::Shells(shells) => Ok(shells),
            other => bail!("the shell host answered the list with {other:?}"),
        }
    }

    /// Replays the kept output of `shell` into `term` and feeds its later output there too.
    /// The replay drops the replies to terminal queries, and the bells in the bytes that a
    /// window received before. The last folder the shell reported, and the later ones, go into
    /// `reported`. Says whether the shell still runs.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn attach(
        &self,
        shell: ShellId,
        term: Arc<FairMutex<Term<Listener>>>,
        listener: Listener,
        reported: ReportedFolder,
    ) -> anyhow::Result<bool> {
        let message = ToHost::Attach { shell };
        match self.request(&message, Some(Feed::new(term, listener, reported)))? {
            ToWindow::Replay { .. } => Ok(true),
            ToWindow::Ended { .. } => Ok(false),
            other => bail!("the shell host answered the attach with {other:?}"),
        }
    }

    /// Asks another window connected to the shell host to open a new window, and says
    /// whether one was connected to ask.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn hand_over(&self) -> anyhow::Result<bool> {
        match self.request(&ToHost::HandOver, None)? {
            ToWindow::HandedOver { handed } => Ok(handed),
            other => bail!("the shell host answered the hand-over with {other:?}"),
        }
    }

    /// The asks of a later launch to open a new window. Only the first call gets them.
    pub(crate) fn take_window_requests(&self) -> Option<UnboundedReceiver<()>> {
        lock(&self.window_requests).take()
    }

    /// Sends `message` and waits for its answer. `feed` is the terminal state of the shell
    /// that the answer names.
    fn request(&self, message: &ToHost, feed: Option<Feed>) -> anyhow::Result<ToWindow> {
        let answers = lock(&self.answers);
        *lock(&self.feeds.waiting) = feed;
        lock(&self.writer)
            .as_mut()
            .context("the connection to the shell host is closed")?
            .write_all(&message.encode())
            .context("writing to the shell host")?;
        answers
            .recv_timeout(PATIENCE)
            .context("waiting for the shell host's answer")
    }

    /// Sends a message that has no answer.
    fn send(&self, message: &ToHost) {
        // A write fails only once the shell host is gone. The reader then ends every terminal,
        // so the message has nothing left to reach. A closed connection has no shell to reach.
        if let Some(writer) = lock(&self.writer).as_mut() {
            let _ = writer.write_all(&message.encode());
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // The reader thread ends when the socket closes. A socket that is already closed has
        // nothing to shut down.
        if let Some(writer) = lock(&self.writer).as_ref() {
            let _ = writer.shutdown(Shutdown::Both);
        }
    }
}

impl Feed {
    fn new(
        term: Arc<FairMutex<Term<Listener>>>,
        listener: Listener,
        folder: ReportedFolder,
    ) -> Feed {
        Feed {
            term,
            listener,
            parser: Processor::new(),
            folder,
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

    /// Parses the kept output of a shell, of which the bytes from `unreceived` on reached no
    /// window, with the replies to queries and the bells that a window saw dropped.
    fn replay(&mut self, bytes: &[u8], unreceived: usize) {
        let (received, unreceived) = bytes.split_at(unreceived.min(bytes.len()));
        {
            let mut term = self.term.lock();
            self.listener.set_replaying(Replaying::Received);
            self.parser.advance(&mut *term, received);
            self.listener.set_replaying(Replaying::Unreceived);
            self.parser.advance(&mut *term, unreceived);
            // A replay that ends inside a synchronized update shows what it held, with its
            // replies dropped too.
            if self.sync_deadline().is_some() {
                self.parser.stop_sync(&mut *term);
            }
            self.listener.set_replaying(Replaying::No);
        }
        self.listener.send_event(Event::Wakeup);
    }

    /// Ends a synchronized update that timed out, as alacritty's `EventLoop` does.
    fn end_sync(&mut self) {
        self.parser.stop_sync(&mut *self.term.lock());
        self.listener.send_event(Event::Wakeup);
    }
}

/// Reads the shell host's messages until the connection closes, and then ends every terminal.
fn read(mut stream: Stream, mut frames: Frames, feeds: &Feeds, answers: &Answers) {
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

/// Feeds output to its terminal, closes the terminal of a shell that ended, replays a shell
/// that a request attaches, and hands answers to the request that waits.
fn handle(message: ToWindow, feeds: &Feeds, answers: &Answers) {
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
        ToWindow::Opened { shell, .. } => {
            if let Some(feed) = lock(&feeds.waiting).take() {
                lock(&feeds.by_shell).insert(shell, feed);
            }
            answer(message, answers);
        }
        ToWindow::Folder { shell, folder } => {
            if let Some(feed) = lock(&feeds.by_shell).get(&shell) {
                feed.folder.set(folder);
            }
        }
        // The replay goes into the terminal before the feed takes the shell's later output,
        // which the shell host sends after it.
        ToWindow::Replay {
            shell,
            ref bytes,
            unreceived,
            ref folder,
        } => {
            if let Some(mut feed) = lock(&feeds.waiting).take() {
                feed.replay(bytes, unreceived);
                if let Some(folder) = folder {
                    feed.folder.set(folder.clone());
                }
                lock(&feeds.by_shell).insert(shell, feed);
            }
            answer(message, answers);
        }
        // The send fails only once the connection is dropped, and then no app takes the ask.
        ToWindow::OpenWindow => {
            let _ = answers.window_requests.unbounded_send(());
        }
        ToWindow::Hello { .. }
        | ToWindow::NotOpened { .. }
        | ToWindow::Shells(_)
        | ToWindow::HandedOver { .. } => {
            answer(message, answers);
        }
    }
}

fn answer(message: ToWindow, answers: &Answers) {
    // The send fails only once the connection is dropped, and then no request waits.
    let _ = answers.answers.send(message);
}
