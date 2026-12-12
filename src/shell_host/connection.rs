//! A window's connection to the shell host: it starts the shell host when none listens, asks
//! it to open, resize and end shells, and writes each shell's output into its output state. This module is in the edge layer.

use std::collections::HashMap;
use std::io::Write;
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::other_version::OtherVersion;
use super::output_state::{OutputState, StateWriter};
use super::protocol::{
    self, RequestId, RunningShells, ShellId, ShellStart, ToHost, ToWindow, VERSION,
};
use super::{CONNECT_INTERVAL, FLAG, Frames, PATIENCE, Stream};
use crate::claude_session::SessionId;
use crate::locking::lock;
use crate::terminal_size::Size;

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
    state_writers: Arc<StateWriters>,
    /// The asks of a second launch to open a new window, until the app takes them.
    window_requests: Mutex<Option<UnboundedReceiver<()>>>,
    /// How long a request waits for its answer.
    pub(super) patience: Duration,
}

/// The answers to requests, and the number of the next request.
struct Requests {
    answers: Receiver<ToWindow>,
    next: RequestId,
}

/// The output states that the reader thread writes.
#[derive(Default)]
struct StateWriters {
    by_shell: Mutex<HashMap<ShellId, StateWriter>>,
    /// The state writer of the shell that a request opens or attaches, until its answer comes.
    waiting: Mutex<Option<(RequestId, StateWriter)>>,
}

impl StateWriters {
    /// Writes `bytes` that `shell` wrote into its output state.
    fn write(&self, shell: ShellId, bytes: &[u8]) {
        if let Some(state_writer) = lock(&self.by_shell).get_mut(&shell) {
            state_writer.write(bytes);
        }
    }

    /// Writes the later output of `shell` through `state_writer`.
    fn insert(&self, shell: ShellId, state_writer: StateWriter) {
        lock(&self.by_shell).insert(shell, state_writer);
    }

    /// Stops writing the output of `shell`, and gives back its state writer.
    fn remove(&self, shell: ShellId) -> Option<StateWriter> {
        lock(&self.by_shell).remove(&shell)
    }

    /// Stops writing the output of every shell, and gives back their state writers.
    fn remove_all(&self) -> Vec<StateWriter> {
        lock(&self.by_shell)
            .drain()
            .map(|(_, state_writer)| state_writer)
            .collect()
    }

    /// Keeps `folder`, which `shell` reported.
    fn set_folder(&self, shell: ShellId, folder: PathBuf) {
        if let Some(state_writer) = lock(&self.by_shell).get(&shell) {
            state_writer.set_folder(folder);
        }
    }

    /// When the first synchronized update in progress times out.
    fn sync_deadline(&self) -> Option<Instant> {
        lock(&self.by_shell)
            .values()
            .filter_map(StateWriter::sync_deadline)
            .min()
    }

    /// Ends the synchronized updates that timed out by `now`.
    fn end_syncs_due(&self, now: Instant) {
        lock(&self.by_shell)
            .values_mut()
            .filter(|state_writer| {
                state_writer
                    .sync_deadline()
                    .is_some_and(|deadline| deadline <= now)
            })
            .for_each(StateWriter::end_sync);
    }

    /// Keeps `state_writer` for the answer to `request`, or nothing.
    fn wait(&self, request: RequestId, state_writer: Option<StateWriter>) {
        *lock(&self.waiting) = state_writer.map(|state_writer| (request, state_writer));
    }

    /// Drops the state writer that no answer took.
    fn stop_waiting(&self) {
        lock(&self.waiting).take();
    }

    /// The state writer that waits for the answer to `request`, or `None` when the request stopped
    /// waiting before the answer came.
    fn waiting_for(&self, request: RequestId) -> Option<StateWriter> {
        let mut waiting = lock(&self.waiting);
        match waiting.take() {
            Some((waits, state_writer)) if waits == request => Some(state_writer),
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
        Connection::connect_with_patience(socket, PATIENCE)
    }

    /// `connect` with a connection that waits up to `patience` for the shell host's hello and
    /// for each answer, in place of `PATIENCE`.
    ///
    /// # Errors
    ///
    /// As `connect`.
    pub(crate) fn connect_with_patience(
        socket: &Path,
        patience: Duration,
    ) -> anyhow::Result<Arc<Connection>> {
        let mut stream = Stream::connect(socket)
            .with_context(|| format!("connecting to the shell host at {}", socket.display()))?;
        stream.write_all(&ToHost::Hello { version: VERSION }.encode())?;
        stream.set_read_timeout(Some(patience))?;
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
        let state_writers = Arc::new(StateWriters::default());
        let (answers, answer) = mpsc::channel();
        let (window_requests, window_requested) = unbounded();
        let reading = Arc::clone(&state_writers);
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
            state_writers,
            window_requests: Mutex::new(Some(window_requested)),
            patience,
        }))
    }

    /// Opens a new shell as `start` says, and writes the start's restored text, the shell's
    /// output and the folders it reports into `state`, a new output state of the start's size
    /// and scrollback. Returns the shell's number and process id.
    ///
    /// # Errors
    ///
    /// Returns the shell host's reason when the shell can't start, and the error of the
    /// connection when the shell host doesn't answer.
    pub(crate) fn open(
        &self,
        start: ShellStart,
        state: &OutputState,
    ) -> anyhow::Result<(ShellId, u32)> {
        let mut state_writer = state.state_writer();
        // The shell host's terminal shows the text above the shell's output too.
        state_writer.write(&start.restored_text);
        let message = |request| ToHost::Open { request, start };
        match self.request(message, Some(state_writer))? {
            ToWindow::Opened { shell, pid, .. } => Ok((shell, pid)),
            ToWindow::NotOpened { problem, .. } => bail!(problem),
            other @ (ToWindow::Hello { .. }
            | ToWindow::Shells { .. }
            | ToWindow::Output { .. }
            | ToWindow::Ended { .. }
            | ToWindow::NotAttached { .. }
            | ToWindow::Replay { .. }
            | ToWindow::Folder { .. }
            | ToWindow::HandedOver { .. }
            | ToWindow::OpenWindow) => {
                bail!("the shell host answered the open with {other:?}")
            }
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
        self.state_writers.remove(shell);
        self.send(&ToHost::End { shell });
    }

    /// Leaves the shell running in the shell host, which parses its later output for the next
    /// window that attaches it.
    pub(crate) fn detach(&self, shell: ShellId) {
        self.state_writers.remove(shell);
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

    /// Drops the scrollback and the lines above the cursor from the shell host's terminal of
    /// the shell, as "Clear scrollback" did in the window's.
    pub(crate) fn clear_scrollback(&self, shell: ShellId) {
        self.send(&ToHost::ClearScrollback { shell });
    }

    /// Hangs up every shell of the shell host.
    pub(crate) fn end_all(&self) {
        self.state_writers.remove_all();
        self.send(&ToHost::EndAll);
    }

    /// Closes the connection and leaves every shell running in the shell host, for a quit.
    /// The terminals get no exit, and later messages go nowhere.
    pub(crate) fn close(&self) {
        self.state_writers.remove_all();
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
        let answer = self.request(|request| ToHost::List { request }, None)?;
        let ToWindow::Shells { running, .. } = answer else {
            bail!("the shell host answered the list with {answer:?}")
        };
        Ok(running)
    }

    /// Rebuilds the shell host's terminal of `shell` in `state`, a new output state of the
    /// shell's size and scrollback, and writes its later output there too. A bell that rang in
    /// output that no window received rings in `state`. The last folder the shell reported,
    /// and the later ones, go into `state` too. Says whether the shell still runs.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn attach(&self, shell: ShellId, state: &OutputState) -> anyhow::Result<bool> {
        let message = |request| ToHost::Attach { request, shell };
        match self.request(message, Some(state.state_writer()))? {
            ToWindow::Replay { .. } => Ok(true),
            ToWindow::NotAttached { .. } => Ok(false),
            other @ (ToWindow::Hello { .. }
            | ToWindow::Opened { .. }
            | ToWindow::NotOpened { .. }
            | ToWindow::Shells { .. }
            | ToWindow::Output { .. }
            | ToWindow::Ended { .. }
            | ToWindow::Folder { .. }
            | ToWindow::HandedOver { .. }
            | ToWindow::OpenWindow) => {
                bail!("the shell host answered the attach with {other:?}")
            }
        }
    }

    /// Asks another window connected to the shell host to open a new window, and says
    /// whether one was connected to ask.
    ///
    /// # Errors
    ///
    /// Returns the error of the connection when the shell host doesn't answer.
    pub(crate) fn hand_over(&self) -> anyhow::Result<bool> {
        let answer = self.request(|request| ToHost::HandOver { request }, None)?;
        let ToWindow::HandedOver { handed, .. } = answer else {
            bail!("the shell host answered the hand-over with {answer:?}")
        };
        Ok(handed)
    }

    /// The asks of a later launch to open a new window. Only the first call gets them.
    pub(crate) fn take_window_requests(&self) -> Option<UnboundedReceiver<()>> {
        lock(&self.window_requests).take()
    }

    /// Sends the message that `message` makes with the request's number, and waits up to the
    /// connection's patience for its answer. `state_writer` writes the output state of the shell that the answer
    /// names. An answer to an earlier request that stopped waiting is dropped. The callers
    /// match the kinds of answer that their request gets and name the rest `other`, because
    /// listing every kind of message there would bury the two that can come.
    fn request(
        &self,
        message: impl FnOnce(RequestId) -> ToHost,
        state_writer: Option<StateWriter>,
    ) -> anyhow::Result<ToWindow> {
        let mut requests = lock(&self.requests);
        let request = requests.next;
        requests.next = RequestId(request.0.wrapping_add(1));
        self.state_writers.wait(request, state_writer);
        let answer = self.write_and_wait(&requests.answers, &message(request), request);
        // The answer took the state writer when it came, and a late one finds none to take.
        self.state_writers.stop_waiting();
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
        let deadline = Instant::now() + self.patience;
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
