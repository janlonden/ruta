//! A window's connection to the shell host: it starts the shell host when none listens, asks
//! it to open, resize and end shells, and feeds each shell's output into the terminal state
//! of its terminal. This module is in the edge layer.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, bail};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::feed::Feed;
use super::other_version::OtherVersion;
use super::protocol::{self, RequestId, RunningShells, ShellId, ToHost, ToWindow, VERSION};
use super::{CONNECT_INTERVAL, FLAG, Frames, PATIENCE, Stream};
use crate::claude_session::SessionId;
use crate::locking::lock;
use crate::pty::Size;
use crate::shell_integration::ShellIntegration;
use crate::shell_program::Shell;

mod reader;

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

impl Feeds {
    /// Feeds `bytes` that `shell` wrote into its terminal.
    fn advance(&self, shell: ShellId, bytes: &[u8]) {
        if let Some(feed) = lock(&self.by_shell).get_mut(&shell) {
            feed.advance(bytes);
        }
    }

    /// Feeds the later output of `shell` into `feed`.
    fn insert(&self, shell: ShellId, feed: Feed) {
        lock(&self.by_shell).insert(shell, feed);
    }

    /// Stops feeding `shell`, and gives back its feed.
    fn remove(&self, shell: ShellId) -> Option<Feed> {
        lock(&self.by_shell).remove(&shell)
    }

    /// Stops feeding every shell, and gives back their feeds.
    fn remove_all(&self) -> Vec<Feed> {
        lock(&self.by_shell).drain().map(|(_, feed)| feed).collect()
    }

    /// Keeps `folder`, which `shell` reported.
    fn set_folder(&self, shell: ShellId, folder: PathBuf) {
        if let Some(feed) = lock(&self.by_shell).get(&shell) {
            feed.set_folder(folder);
        }
    }

    /// When the first synchronized update in progress times out.
    fn sync_deadline(&self) -> Option<Instant> {
        lock(&self.by_shell)
            .values()
            .filter_map(Feed::sync_deadline)
            .min()
    }

    /// Ends the synchronized updates that timed out by `now`.
    fn end_syncs_due(&self, now: Instant) {
        lock(&self.by_shell)
            .values_mut()
            .filter(|feed| feed.sync_deadline().is_some_and(|deadline| deadline <= now))
            .for_each(Feed::end_sync);
    }

    /// Keeps `feed` for the answer to `request`, or nothing.
    fn wait(&self, request: RequestId, feed: Option<Feed>) {
        *lock(&self.waiting) = feed.map(|feed| (request, feed));
    }

    /// Drops the feed that no answer took.
    fn stop_waiting(&self) {
        lock(&self.waiting).take();
    }

    /// The feed that waits for the answer to `request`, or `None` when the request stopped
    /// waiting before the answer came.
    fn waiting_for(&self, request: RequestId) -> Option<Feed> {
        let mut waiting = lock(&self.waiting);
        match waiting.take() {
            Some((waits, feed)) if waits == request => Some(feed),
            other => {
                *waiting = other;
                None
            }
        }
    }
}

/// Where the reader thread hands on what isn't output: the answers to requests, and the asks
/// to open a window. It writes to the shell host only to let go of a shell whose answer came
/// after its request stopped waiting.
struct Recipients {
    answers: Sender<ToWindow>,
    window_requests: UnboundedSender<()>,
    writer: Arc<Mutex<Option<Stream>>>,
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
            .spawn(move || reader::read(reader, frames, &reading, &handing))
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

    /// Opens `shell` with the variables of `env` and `shell_integration` in `folder` on a PTY of
    /// `size` below `restored_text`, which the shell host's terminal of `scrollback` lines parses first, and
    /// feeds the shell's output and the folders it reports into `feed`. Returns the shell's
    /// number and process id.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of `ToHost::Open` come on top of the feed of the shell's output"
    )]
    pub(crate) fn open(
        &self,
        shell: &Shell,
        folder: &Path,
        size: Size,
        scrollback: usize,
        env: &BTreeMap<String, String>,
        restored_text: &[u8],
        shell_integration: ShellIntegration,
        feed: Feed,
    ) -> anyhow::Result<(ShellId, u32)> {
        let message = |request| ToHost::Open {
            request,
            program: shell.program.clone(),
            args: shell.args.clone(),
            env: env.clone(),
            folder: folder.to_path_buf(),
            size,
            scrollback,
            restored_text: restored_text.to_vec(),
            shell_integration,
        };
        match self.request(message, Some(feed))? {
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
        self.feeds.remove(shell);
        self.send(&ToHost::End { shell });
    }

    /// Leaves the shell running in the shell host, which parses its later output for the next
    /// window that attaches it.
    pub(crate) fn detach(&self, shell: ShellId) {
        self.feeds.remove(shell);
        self.send(&ToHost::Detach { shell });
    }

    /// Tells the shell host which Claude Code session runs in the shell, or that none does, for
    /// the shell's terminal file.
    pub(crate) fn record_claude_session(&self, shell: ShellId, session: Option<&SessionId>) {
        self.send(&ToHost::ClaudeSession {
            shell,
            session: session.cloned(),
        });
    }

    /// Hangs up every shell of the shell host.
    pub(crate) fn end_all(&self) {
        self.feeds.remove_all();
        self.send(&ToHost::EndAll);
    }

    /// Closes the connection and leaves every shell running in the shell host, for a quit.
    /// The terminals get no exit, and later messages go nowhere.
    pub(crate) fn close(&self) {
        self.feeds.remove_all();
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
    pub(crate) fn list(&self) -> anyhow::Result<RunningShells> {
        match self.request(|request| ToHost::List { request }, None)? {
            ToWindow::Shells { running, .. } => Ok(running),
            other => bail!("the shell host answered the list with {other:?}"),
        }
    }

    /// Rebuilds the shell host's terminal of `shell` in `feed` and feeds its later output
    /// there too. A bell that rang in output that no window received rings in `feed`. The last
    /// folder the shell reported, and the later ones, go into `feed` too. Says whether the
    /// shell still runs.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn attach(&self, shell: ShellId, feed: Feed) -> anyhow::Result<bool> {
        let message = |request| ToHost::Attach { request, shell };
        match self.request(message, Some(feed))? {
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
    /// names. An answer to an earlier request that stopped waiting is dropped. The callers
    /// match the kinds of answer that their request gets and name the rest `other`, because
    /// listing every kind of message there would bury the two that can come.
    fn request(
        &self,
        message: impl FnOnce(RequestId) -> ToHost,
        feed: Option<Feed>,
    ) -> anyhow::Result<ToWindow> {
        let mut requests = lock(&self.requests);
        let request = requests.next;
        requests.next = RequestId(request.0.wrapping_add(1));
        self.feeds.wait(request, feed);
        let answer = self.write_and_wait(&requests.answers, &message(request), request);
        // The answer took the feed when it came, and a late one finds none to take.
        self.feeds.stop_waiting();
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
