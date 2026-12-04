//! A window's connection to the shell host: it starts the shell host when none listens, asks
//! it to open, resize and end shells, and feeds each shell's output into the terminal state
//! of its terminal. This module is in the edge layer.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::net::Shutdown;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alacritty_terminal::event::EventListener;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use anyhow::{Context, bail};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::protocol::{self, RequestId, ShellId, ToHost, ToWindow, VERSION};
use super::{FLAG, Frames, Stream};
use crate::locking::lock;
use crate::pty::{Event, Listener, Replaying, ReportedFolder, Size};
use crate::shell_program::Shell;

/// How long a window waits for the shell host to start, and for an answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// How often a window tries to connect while the shell host starts.
const CONNECT_INTERVAL: Duration = Duration::from_millis(10);

/// A connection to the shell host. Dropping the last handle closes it.
pub(crate) struct Connection {
    /// `None` once `close` closed the connection. The reader holds the other handle of the
    /// stream, and the shell host sees the window go once both are gone. The reader writes
    /// through it too, to let go of a shell that an answer brought too late.
    writer: Arc<Mutex<Option<Stream>>>,
    /// The frame of the last input, whose room the next input reuses.
    input: Mutex<Vec<u8>>,
    /// The answers to requests, held for the whole of a request so that requests can't cross.
    requests: Mutex<Requests>,
    feeds: Arc<Feeds>,
    /// The asks of a second launch to open a new window, until the app takes them.
    window_requests: Mutex<Option<UnboundedReceiver<()>>>,
}

/// The answers to requests, and the number of the next request.
struct Requests {
    answers: Receiver<ToWindow>,
    next: RequestId,
}

/// The terminal states that the reader thread feeds.
#[derive(Default)]
struct Feeds {
    by_shell: Mutex<HashMap<ShellId, Feed>>,
    /// The feed of the shell that a request opens or attaches, until its answer comes.
    waiting: Mutex<Option<(RequestId, Feed)>>,
}

/// The terminal state of one shell, the parser that writes its output into it, and the last
/// folder the shell reported.
struct Feed {
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    parser: Processor<StdSyncHandler>,
    folder: ReportedFolder,
}

/// Where the reader thread hands on what isn't output: the answers to requests, and the asks
/// to open a window. It writes to the shell host only to let go of a shell whose answer came
/// after its request stopped waiting.
struct Recipients {
    answers: Sender<ToWindow>,
    window_requests: UnboundedSender<()>,
    writer: Arc<Mutex<Option<Stream>>>,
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
        let writer = Arc::new(Mutex::new(Some(stream)));
        let handing = Recipients {
            answers,
            window_requests,
            writer: Arc::clone(&writer),
        };
        std::thread::Builder::new()
            .name("shell host connection".into())
            .spawn(move || read(reader, frames, &reading, &handing))
            .context("starting the reader of the shell host's connection")?;
        Ok(Arc::new(Connection {
            writer,
            input: Mutex::default(),
            requests: Mutex::new(Requests {
                answers: answer,
                next: RequestId(0),
            }),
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
        let message = |request| ToHost::Open {
            request,
            program: shell.program.clone(),
            args: shell.args.clone(),
            folder: folder.to_path_buf(),
            size,
        };
        match self.request(message, Some(Feed::new(term, listener, reported)))? {
            ToWindow::Opened { shell, pid, .. } => Ok((shell, pid)),
            ToWindow::NotOpened { problem, .. } => bail!(problem),
            other => bail!("the shell host answered the open with {other:?}"),
        }
    }

    /// Sends `bytes` to the shell as if they were typed.
    pub(crate) fn input(&self, shell: ShellId, bytes: &[u8]) {
        let mut frame = lock(&self.input);
        *frame = protocol::input_frame(shell, bytes, std::mem::take(&mut *frame));
        write(&self.writer, &frame);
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
        match self.request(|request| ToHost::List { request }, None)? {
            ToWindow::Shells { shells, .. } => Ok(shells),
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
        let message = |request| ToHost::Attach { request, shell };
        match self.request(message, Some(Feed::new(term, listener, reported)))? {
            ToWindow::Replay { .. } => Ok(true),
            ToWindow::NotAttached { .. } => Ok(false),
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
        match self.request(|request| ToHost::HandOver { request }, None)? {
            ToWindow::HandedOver { handed, .. } => Ok(handed),
            other => bail!("the shell host answered the hand-over with {other:?}"),
        }
    }

    /// The asks of a later launch to open a new window. Only the first call gets them.
    pub(crate) fn take_window_requests(&self) -> Option<UnboundedReceiver<()>> {
        lock(&self.window_requests).take()
    }

    /// Sends the message that `message` makes with the request's number, and waits up to
    /// `PATIENCE` for its answer. `feed` is the terminal state of the shell that the answer
    /// names. An answer to an earlier request that stopped waiting is dropped.
    fn request(
        &self,
        message: impl FnOnce(RequestId) -> ToHost,
        feed: Option<Feed>,
    ) -> anyhow::Result<ToWindow> {
        let mut requests = lock(&self.requests);
        let request = requests.next;
        requests.next = RequestId(request.0.wrapping_add(1));
        *lock(&self.feeds.waiting) = feed.map(|feed| (request, feed));
        let answer = self.write_and_wait(&requests.answers, &message(request), request);
        // The answer took the feed when it came, and a late one finds none to take.
        lock(&self.feeds.waiting).take();
        answer
    }

    fn write_and_wait(
        &self,
        answers: &Receiver<ToWindow>,
        message: &ToHost,
        request: RequestId,
    ) -> anyhow::Result<ToWindow> {
        lock(&self.writer)
            .as_mut()
            .context("the connection to the shell host is closed")?
            .write_all(&message.encode())
            .context("writing to the shell host")?;
        let deadline = Instant::now() + PATIENCE;
        loop {
            let answer = answers
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .context("waiting for the shell host's answer")?;
            if answer.request() == Some(request) {
                return Ok(answer);
            }
        }
    }

    /// Sends a message that has no answer.
    fn send(&self, message: &ToHost) {
        send(&self.writer, message);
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
fn read(mut stream: Stream, mut frames: Frames, feeds: &Feeds, recipients: &Recipients) {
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
            Some(message) => handle(message, feeds, recipients),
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
/// that a request attaches, and hands answers to the request that waits. A shell that an
/// answer opens or attaches after its request stopped waiting has no terminal, so the reader
/// ends a shell that opened and leaves an attached one running for a later window.
fn handle(message: ToWindow, feeds: &Feeds, recipients: &Recipients) {
    match message {
        ToWindow::Output { shell, bytes } => {
            if let Some(feed) = lock(&feeds.by_shell).get_mut(&shell) {
                feed.advance(&bytes);
            }
        }
        ToWindow::Ended { shell } => {
            // alacritty's `EventLoop` sends `Exit` after the last output, and so does this.
            if let Some(feed) = lock(&feeds.by_shell).remove(&shell) {
                feed.listener.send_event(Event::Exit);
            }
        }
        ToWindow::Opened { request, shell, .. } => {
            match waiting_for(request, feeds) {
                Some(feed) => {
                    lock(&feeds.by_shell).insert(shell, feed);
                }
                None => send(&recipients.writer, &ToHost::End { shell }),
            }
            answer(message, recipients);
        }
        ToWindow::Folder { shell, folder } => {
            if let Some(feed) = lock(&feeds.by_shell).get(&shell) {
                feed.folder.set(folder);
            }
        }
        // The replay goes into the terminal before the feed takes the shell's later output,
        // which the shell host sends after it.
        ToWindow::Replay {
            request,
            shell,
            ref bytes,
            unreceived,
            ref folder,
        } => {
            match waiting_for(request, feeds) {
                Some(mut feed) => {
                    feed.replay(bytes, unreceived);
                    if let Some(folder) = folder {
                        feed.folder.set(folder.clone());
                    }
                    lock(&feeds.by_shell).insert(shell, feed);
                }
                None => send(&recipients.writer, &ToHost::Detach { shell }),
            }
            answer(message, recipients);
        }
        // The send fails only once the connection is dropped, and then no app takes the ask.
        ToWindow::OpenWindow => {
            let _ = recipients.window_requests.unbounded_send(());
        }
        ToWindow::Hello { .. }
        | ToWindow::NotOpened { .. }
        | ToWindow::NotAttached { .. }
        | ToWindow::Shells { .. }
        | ToWindow::HandedOver { .. } => {
            answer(message, recipients);
        }
    }
}

/// Sends `message`, which has no answer, through `writer`.
fn send(writer: &Mutex<Option<Stream>>, message: &ToHost) {
    write(writer, &message.encode());
}

/// Writes `frame`, a message that has no answer, through `writer`.
fn write(writer: &Mutex<Option<Stream>>, frame: &[u8]) {
    // A write fails only once the shell host is gone. The reader then ends every terminal, so
    // the message has nothing left to reach. A closed connection has no shell to reach.
    if let Some(writer) = lock(writer).as_mut() {
        let _ = writer.write_all(frame);
    }
}

/// The feed that waits for the answer to `request`, or `None` when the request stopped
/// waiting before the answer came.
fn waiting_for(request: RequestId, feeds: &Feeds) -> Option<Feed> {
    let mut waiting = lock(&feeds.waiting);
    match waiting.take() {
        Some((waits, feed)) if waits == request => Some(feed),
        other => {
            *waiting = other;
            None
        }
    }
}

fn answer(message: ToWindow, recipients: &Recipients) {
    // The send fails only once the connection is dropped, and then no request waits.
    let _ = recipients.answers.send(message);
}
