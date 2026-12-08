//! The messages between a window and the shell host, and their bytes on the socket. This
//! module is in the pure core.
//!
//! Each message is a frame: its length as a little-endian `u32`, then a byte for its kind,
//! then its fields. A number is little-endian, and a string, a path or bytes is its length as
//! a `u32` followed by its bytes. A path's bytes are the platform's: as they are on macOS and
//! Linux, and each UTF-16 unit as two little-endian bytes on Windows. An empty path stands for
//! no folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::claude_session::SessionId;
use crate::pty::Size;
use crate::shell_integration::ShellIntegration;

/// The version of these messages. A window and a shell host of different versions can't talk,
/// and the hello tells them so (`docs/design.md`, Updates). Change it with every change to the
/// messages, because a restart after an update keeps the shell host only when the version
/// stays.
pub(crate) const VERSION: u32 = 7;

/// Whether a program that printed `printed` for the flag `--protocol-version`, or failed to
/// (`None`), speaks `VERSION`, so that a restart into it keeps the shells (`docs/design.md`,
/// Updates). A program that prints no number, such as one from before the flag, doesn't.
pub(crate) fn speaks_this_version(printed: Option<&[u8]>) -> bool {
    printed
        .and_then(|printed| std::str::from_utf8(printed).ok())
        .and_then(|printed| printed.trim().parse::<u32>().ok())
        == Some(VERSION)
}

/// The longest frame either side accepts. A longer length means the bytes on the socket aren't
/// frames.
const MAX_FRAME: usize = 8 * 1024 * 1024;

/// The most bytes of a shell's state in one frame (`replay_frames`), or of the restored text
/// in `ToHost::Open`, which leaves room in `MAX_FRAME` for the other fields.
pub(crate) const STATE_PART: usize = 4 * 1024 * 1024;

/// The bytes of a frame's length.
const LENGTH_BYTES: usize = 4;

/// The number the shell host gives a shell when it opens it, which the saved windows record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ShellId(pub(crate) u64);

/// A number that a shell host picks at random when it starts. The saved windows record it with
/// the numbers of the shells, so that a launch tells the shell host that numbered them from a
/// new one, such as one that started after a logout or a reboot (`docs/design.md`, Windows and
/// quitting).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct HostId(pub(crate) u64);

/// The shells that run in a shell host, the answer to `ToHost::List`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunningShells {
    pub(crate) host: HostId,
    pub(crate) shells: Vec<ListedShell>,
}

/// The number a window gives a request that the shell host answers, which the answer carries,
/// so that an answer that comes after the window stopped waiting answers no later request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RequestId(pub(crate) u32);

/// A shell in the answer to `ToHost::List`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedShell {
    pub(crate) shell: ShellId,
    /// The shell's process, from which the window reads its folder and its command in the
    /// foreground.
    pub(crate) pid: u32,
    /// The size the shell's PTY has, which the output was written for.
    pub(crate) size: Size,
    /// The lines of scrollback that the shell host's terminal keeps, which the window's
    /// terminal keeps too.
    pub(crate) scrollback: usize,
}

/// A message from a window to the shell host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToHost {
    /// The first message on a connection. The shell host answers with its own version.
    Hello { version: u32 },
    /// Starts `program` with `args` and the variables of `env` on top of Ruta's own in
    /// `folder` on a new PTY of `size`. The answer is `ToWindow::Opened` or
    /// `ToWindow::NotOpened`, and the shell's output goes to this window. The shell host's
    /// terminal keeps `scrollback` lines, as the window's terminal does (`docs/design.md`,
    /// Terminal features). It parses `restored_text` before the shell's output: the text that a
    /// terminal shows above its new shell after a restart, which the window's terminal shows
    /// too. It is empty for every other new shell.
    Open {
        request: RequestId,
        program: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        folder: PathBuf,
        size: Size,
        scrollback: usize,
        restored_text: Vec<u8>,
        shell_integration: ShellIntegration,
    },
    /// Bytes for the shell, as if typed.
    Input { shell: ShellId, bytes: Vec<u8> },
    /// A new size for the shell's PTY.
    Resize { shell: ShellId, size: Size },
    /// Hangs up the shell. No `ToWindow::Ended` follows.
    End { shell: ShellId },
    /// Hangs up every shell of the shell host. A window of another version sends it too, so
    /// its bytes never change.
    EndAll,
    /// Asks for `ToWindow::Shells`.
    List { request: RequestId },
    /// Asks for the state of the shell's terminal as `ToWindow::Replay`, and for its later
    /// output. A shell that is gone gets `ToWindow::NotAttached` instead.
    Attach { request: RequestId, shell: ShellId },
    /// Asks another connected window to open a new window, for a second launch of the same
    /// program (`docs/design.md`, Windows and quitting). The answer is `ToWindow::HandedOver`.
    HandOver { request: RequestId },
    /// Parses the shell's later output only into the shell host's terminal and sends it to no
    /// window, until a window attaches it again. The window closed, and the shell runs on.
    Detach { shell: ShellId },
    /// The id of the Claude Code session that runs in the shell's foreground, or `None` when
    /// none runs, which the shell host writes to the shell's terminal file, so that a launch
    /// after a restart resumes it (`docs/design.md`, Windows and quitting).
    ClaudeSession {
        shell: ShellId,
        session: Option<SessionId>,
    },
}

/// A message from the shell host to a window. Each answer to a request names the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToWindow {
    /// The answer to the window's hello, with the number of shells that run, which a window
    /// of another version counts before it ends them.
    Hello { version: u32, shells: u32 },
    /// The shell of a `ToHost::Open` runs.
    Opened {
        request: RequestId,
        shell: ShellId,
        pid: u32,
    },
    /// The shell of a `ToHost::Open` couldn't start, and why.
    NotOpened { request: RequestId, problem: String },
    /// Every shell of the shell host, the answer to `ToHost::List`.
    Shells {
        request: RequestId,
        running: RunningShells,
    },
    /// Bytes that the shell wrote.
    Output { shell: ShellId, bytes: Vec<u8> },
    /// The shell exited, after its last output.
    Ended { shell: ShellId },
    /// The answer to `ToHost::Attach` for a shell that has ended.
    NotAttached { request: RequestId },
    /// The state of a shell's terminal, the answer to `ToHost::Attach`: the escape sequences
    /// that rebuild it in a new terminal (ADR 0009). A long state goes on in `ToWindow::Output`
    /// messages right after this one. `bell` says whether a bell rang in output that no window
    /// received. `folder` is the last folder that the shell reported through shell integration,
    /// which the state doesn't hold.
    Replay {
        request: RequestId,
        shell: ShellId,
        bytes: Vec<u8>,
        bell: bool,
        folder: Option<PathBuf>,
    },
    /// The shell reported a folder through shell integration (ADR 0005) that differs from the
    /// one it reported before. It follows the output that held the report.
    Folder { shell: ShellId, folder: PathBuf },
    /// The answer to `ToHost::HandOver`: whether another window was connected and got
    /// `ToWindow::OpenWindow`.
    HandedOver { request: RequestId, handed: bool },
    /// Another launch of the same program asks this window to open a new window.
    OpenWindow,
}

/// A frame whose length is over `MAX_FRAME`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameTooLong;

/// The body of the first frame in `bytes` and how many bytes the frame takes, or `None` while
/// `bytes` holds only part of it.
///
/// # Errors
///
/// Returns `FrameTooLong` when the frame's length is over `MAX_FRAME`.
pub(crate) fn next_frame(bytes: &[u8]) -> Result<Option<(&[u8], usize)>, FrameTooLong> {
    let Some(length) = bytes.first_chunk::<LENGTH_BYTES>() else {
        return Ok(None);
    };
    let length = u32::from_le_bytes(*length) as usize;
    if length > MAX_FRAME {
        return Err(FrameTooLong);
    }
    let end = LENGTH_BYTES + length;
    Ok(bytes.get(LENGTH_BYTES..end).map(|body| (body, end)))
}

// The kinds of the messages. Hello is 0 in both directions, and neither the hellos nor EndAll
// ever change.
const HELLO: u8 = 0;
const OPEN: u8 = 1;
const INPUT: u8 = 2;
const RESIZE: u8 = 3;
const END: u8 = 4;
const END_ALL: u8 = 5;
const LIST: u8 = 6;
const ATTACH: u8 = 7;
const HAND_OVER: u8 = 8;
const DETACH: u8 = 9;
const CLAUDE_SESSION: u8 = 10;
const OPENED: u8 = 1;
const NOT_OPENED: u8 = 2;
const SHELLS: u8 = 3;
const OUTPUT: u8 = 4;
const ENDED: u8 = 5;
const REPLAY: u8 = 6;
const HANDED_OVER: u8 = 7;
const OPEN_WINDOW: u8 = 8;
const FOLDER: u8 = 9;
const NOT_ATTACHED: u8 = 10;

impl ToHost {
    /// The message as a frame.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let frame = Frame::default();
        match self {
            ToHost::Hello { version } => frame.kind(HELLO).number(*version),
            ToHost::Open {
                request,
                program,
                args,
                env,
                folder,
                size,
                scrollback,
                restored_text,
                shell_integration,
            } => {
                let frame = args.iter().fold(
                    frame
                        .kind(OPEN)
                        .request(*request)
                        .bytes(program.as_bytes())
                        .number(args.len() as u32),
                    |frame, arg| frame.bytes(arg.as_bytes()),
                );
                env.iter()
                    .fold(frame.number(env.len() as u32), |frame, (name, value)| {
                        frame.bytes(name.as_bytes()).bytes(value.as_bytes())
                    })
                    .path(folder)
                    .size(*size)
                    .number(*scrollback as u32)
                    .bytes(restored_text)
                    .number(u32::from(*shell_integration == ShellIntegration::On))
            }
            ToHost::Input { shell, bytes } => frame.input(*shell, bytes),
            ToHost::Resize { shell, size } => frame.kind(RESIZE).shell(*shell).size(*size),
            ToHost::End { shell } => frame.kind(END).shell(*shell),
            ToHost::EndAll => frame.kind(END_ALL),
            ToHost::List { request } => frame.kind(LIST).request(*request),
            ToHost::Attach { request, shell } => frame.kind(ATTACH).request(*request).shell(*shell),
            ToHost::HandOver { request } => frame.kind(HAND_OVER).request(*request),
            ToHost::Detach { shell } => frame.kind(DETACH).shell(*shell),
            // A session's id is never empty, so an empty string stands for none.
            ToHost::ClaudeSession { shell, session } => frame
                .kind(CLAUDE_SESSION)
                .shell(*shell)
                .bytes(session.as_ref().map_or("", SessionId::as_str).as_bytes()),
        }
        .finish()
    }

    /// The message in a frame's body, or `None` when the body holds no whole message or more
    /// than one.
    pub(crate) fn decode(body: &[u8]) -> Option<ToHost> {
        let (kind, fields) = Fields(body).byte()?;
        let (message, rest) = match kind {
            HELLO => {
                let (version, rest) = fields.number()?;
                (ToHost::Hello { version }, rest)
            }
            OPEN => {
                let (request, fields) = fields.request()?;
                let (program, fields) = fields.string()?;
                let (count, fields) = fields.number()?;
                let (args, fields) = fields.list(count, Fields::string)?;
                let (count, fields) = fields.number()?;
                let (env, fields) = fields.list(count, Fields::variable)?;
                let (folder, fields) = fields.path()?;
                let (size, fields) = fields.size()?;
                let (scrollback, fields) = fields.number()?;
                let (restored_text, fields) = fields.bytes()?;
                let (on, rest) = fields.flag()?;
                let shell_integration = if on {
                    ShellIntegration::On
                } else {
                    ShellIntegration::Off
                };
                let open = ToHost::Open {
                    request,
                    program,
                    args,
                    env: env.into_iter().collect(),
                    folder,
                    size,
                    scrollback: scrollback as usize,
                    restored_text: restored_text.to_vec(),
                    shell_integration,
                };
                (open, rest)
            }
            INPUT => {
                let (shell, fields) = fields.shell()?;
                let (bytes, rest) = fields.bytes()?;
                let bytes = bytes.to_vec();
                (ToHost::Input { shell, bytes }, rest)
            }
            RESIZE => {
                let (shell, fields) = fields.shell()?;
                let (size, rest) = fields.size()?;
                (ToHost::Resize { shell, size }, rest)
            }
            END => {
                let (shell, rest) = fields.shell()?;
                (ToHost::End { shell }, rest)
            }
            END_ALL => (ToHost::EndAll, fields),
            LIST => {
                let (request, rest) = fields.request()?;
                (ToHost::List { request }, rest)
            }
            ATTACH => {
                let (request, fields) = fields.request()?;
                let (shell, rest) = fields.shell()?;
                (ToHost::Attach { request, shell }, rest)
            }
            HAND_OVER => {
                let (request, rest) = fields.request()?;
                (ToHost::HandOver { request }, rest)
            }
            DETACH => {
                let (shell, rest) = fields.shell()?;
                (ToHost::Detach { shell }, rest)
            }
            CLAUDE_SESSION => {
                let (shell, fields) = fields.shell()?;
                let (session, rest) = fields.string()?;
                let session = SessionId::new(&session);
                (ToHost::ClaudeSession { shell, session }, rest)
            }
            _ => return None,
        };
        rest.is_empty().then_some(message)
    }
}

/// The frame of `ToHost::Input` with `bytes`, written into `buffer`, whose bytes it replaces.
/// It reads `bytes` where they are, which `encode` of a message can't, because the message owns
/// a copy of them.
// Every byte that a window types or pastes passes through here, so the caller hands in the
// buffer of the last frame.
#[must_use]
pub(crate) fn input_frame(shell: ShellId, bytes: &[u8], buffer: Vec<u8>) -> Vec<u8> {
    Frame::reusing(buffer, bytes.len())
        .input(shell, bytes)
        .finish()
}

/// The frame of `ToWindow::Output` with `bytes`, written into `buffer`, whose bytes it
/// replaces. It reads `bytes` where they are, as `input_frame` does.
// Every byte that a shell writes passes through here.
#[must_use]
pub(crate) fn output_frame(shell: ShellId, bytes: &[u8], buffer: Vec<u8>) -> Vec<u8> {
    Frame::reusing(buffer, bytes.len())
        .output(shell, bytes)
        .finish()
}

/// The frames that send a window the state of a shell's terminal, the answer to
/// `ToHost::Attach`: `ToWindow::Replay` with the first part of `state`, and `ToWindow::Output`
/// with each later part, so that no frame is longer than `MAX_FRAME`. A state of 10,000 lines
/// of scrollback can be longer than that. The window parses the parts in a row, so a part may
/// end within an escape sequence.
pub(crate) fn replay_frames(
    request: RequestId,
    shell: ShellId,
    state: &[u8],
    bell: bool,
    folder: Option<&Path>,
) -> Vec<Vec<u8>> {
    let mut parts = state.chunks(STATE_PART);
    let replay = ToWindow::Replay {
        request,
        shell,
        bytes: parts.next().unwrap_or_default().to_vec(),
        bell,
        folder: folder.map(Path::to_path_buf),
    };
    std::iter::once(replay.encode())
        .chain(parts.map(|part| output_frame(shell, part, Vec::new())))
        .collect()
}

impl ToWindow {
    /// The request that the message answers, or `None` when it answers none.
    pub(crate) fn request(&self) -> Option<RequestId> {
        match self {
            ToWindow::Opened { request, .. }
            | ToWindow::NotOpened { request, .. }
            | ToWindow::Shells { request, .. }
            | ToWindow::NotAttached { request }
            | ToWindow::Replay { request, .. }
            | ToWindow::HandedOver { request, .. } => Some(*request),
            ToWindow::Hello { .. }
            | ToWindow::Output { .. }
            | ToWindow::Ended { .. }
            | ToWindow::Folder { .. }
            | ToWindow::OpenWindow => None,
        }
    }

    /// The message as a frame.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let frame = Frame::default();
        match self {
            ToWindow::Hello { version, shells } => {
                frame.kind(HELLO).number(*version).number(*shells)
            }
            ToWindow::Opened {
                request,
                shell,
                pid,
            } => frame
                .kind(OPENED)
                .request(*request)
                .shell(*shell)
                .number(*pid),
            ToWindow::NotOpened { request, problem } => frame
                .kind(NOT_OPENED)
                .request(*request)
                .bytes(problem.as_bytes()),
            ToWindow::Shells { request, running } => running.shells.iter().fold(
                frame
                    .kind(SHELLS)
                    .request(*request)
                    .host(running.host)
                    .number(running.shells.len() as u32),
                |frame, listed| {
                    frame
                        .shell(listed.shell)
                        .number(listed.pid)
                        .size(listed.size)
                        .number(listed.scrollback as u32)
                },
            ),
            ToWindow::Output { shell, bytes } => frame.output(*shell, bytes),
            ToWindow::Ended { shell } => frame.kind(ENDED).shell(*shell),
            ToWindow::NotAttached { request } => frame.kind(NOT_ATTACHED).request(*request),
            ToWindow::Replay {
                request,
                shell,
                bytes,
                bell,
                folder,
            } => frame
                .kind(REPLAY)
                .request(*request)
                .shell(*shell)
                .bytes(bytes)
                .number(u32::from(*bell))
                .path(folder.as_deref().unwrap_or(Path::new(""))),
            ToWindow::Folder { shell, folder } => frame.kind(FOLDER).shell(*shell).path(folder),
            ToWindow::HandedOver { request, handed } => frame
                .kind(HANDED_OVER)
                .request(*request)
                .number(u32::from(*handed)),
            ToWindow::OpenWindow => frame.kind(OPEN_WINDOW),
        }
        .finish()
    }

    /// The message in a frame's body, or `None` when the body holds no whole message or more
    /// than one.
    pub(crate) fn decode(body: &[u8]) -> Option<ToWindow> {
        let (kind, fields) = Fields(body).byte()?;
        let (message, rest) = match kind {
            HELLO => {
                let (version, fields) = fields.number()?;
                let (shells, rest) = fields.number()?;
                (ToWindow::Hello { version, shells }, rest)
            }
            OPENED => {
                let (request, fields) = fields.request()?;
                let (shell, fields) = fields.shell()?;
                let (pid, rest) = fields.number()?;
                (
                    ToWindow::Opened {
                        request,
                        shell,
                        pid,
                    },
                    rest,
                )
            }
            NOT_OPENED => {
                let (request, fields) = fields.request()?;
                let (problem, rest) = fields.string()?;
                (ToWindow::NotOpened { request, problem }, rest)
            }
            SHELLS => {
                let (request, fields) = fields.request()?;
                let (host, fields) = fields.host()?;
                let (count, fields) = fields.number()?;
                let (shells, rest) = fields.list(count, Fields::listed_shell)?;
                let running = RunningShells { host, shells };
                (ToWindow::Shells { request, running }, rest)
            }
            OUTPUT => {
                let (shell, fields) = fields.shell()?;
                let (bytes, rest) = fields.bytes()?;
                let bytes = bytes.to_vec();
                (ToWindow::Output { shell, bytes }, rest)
            }
            ENDED => {
                let (shell, rest) = fields.shell()?;
                (ToWindow::Ended { shell }, rest)
            }
            NOT_ATTACHED => {
                let (request, rest) = fields.request()?;
                (ToWindow::NotAttached { request }, rest)
            }
            REPLAY => {
                let (request, fields) = fields.request()?;
                let (shell, fields) = fields.shell()?;
                let (bytes, fields) = fields.bytes()?;
                let (bell, fields) = fields.flag()?;
                let (folder, rest) = fields.path()?;
                let replay = ToWindow::Replay {
                    request,
                    shell,
                    bytes: bytes.to_vec(),
                    bell,
                    folder: Some(folder).filter(|folder| !folder.as_os_str().is_empty()),
                };
                (replay, rest)
            }
            FOLDER => {
                let (shell, fields) = fields.shell()?;
                let (folder, rest) = fields.path()?;
                (ToWindow::Folder { shell, folder }, rest)
            }
            HANDED_OVER => {
                let (request, fields) = fields.request()?;
                let (handed, rest) = fields.flag()?;
                (ToWindow::HandedOver { request, handed }, rest)
            }
            OPEN_WINDOW => (ToWindow::OpenWindow, fields),
            _ => return None,
        };
        rest.is_empty().then_some(message)
    }
}

/// The bytes of `path` on the socket.
#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

/// The bytes of `path` on the named pipe. A Windows path is UTF-16 that may hold an unpaired
/// surrogate, which no `String` can.
#[cfg(windows)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    utf16_bytes(path.as_os_str().encode_wide())
}

/// The path that `path_bytes` gave on the same platform.
#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "the Windows version can fail")]
fn path_from(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(std::ffi::OsStr::from_bytes(bytes).into())
}

/// The path that `path_bytes` gave on the same platform, or `None` for an odd number of
/// bytes.
#[cfg(windows)]
fn path_from(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    Some(std::ffi::OsString::from_wide(&utf16_units(bytes)?).into())
}

/// Each UTF-16 unit of `units` as two little-endian bytes.
#[cfg(any(windows, test))]
fn utf16_bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.flat_map(u16::to_le_bytes).collect()
}

/// The UTF-16 units that `utf16_bytes` wrote, or `None` for an odd number of bytes.
#[cfg(any(windows, test))]
fn utf16_units(bytes: &[u8]) -> Option<Vec<u16>> {
    let (pairs, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    Some(pairs.iter().copied().map(u16::from_le_bytes).collect())
}

/// A frame being written, with room for its length in front.
struct Frame(Vec<u8>);

impl Default for Frame {
    fn default() -> Frame {
        Frame(vec![0; LENGTH_BYTES])
    }
}

// The methods take and return the frame so that a message's fields read as one chain.
impl Frame {
    /// A frame written into `buffer`, which loses its bytes and keeps its room, with room for
    /// a shell's `bytes` more bytes after its kind, its shell and their length.
    fn reusing(mut buffer: Vec<u8>, bytes: usize) -> Frame {
        buffer.clear();
        buffer.reserve(LENGTH_BYTES + 1 + size_of::<u64>() + LENGTH_BYTES + bytes);
        buffer.resize(LENGTH_BYTES, 0);
        Frame(buffer)
    }

    fn input(self, shell: ShellId, bytes: &[u8]) -> Frame {
        self.kind(INPUT).shell(shell).bytes(bytes)
    }

    fn output(self, shell: ShellId, bytes: &[u8]) -> Frame {
        self.kind(OUTPUT).shell(shell).bytes(bytes)
    }

    fn kind(mut self, kind: u8) -> Frame {
        self.0.push(kind);
        self
    }

    fn number(mut self, number: u32) -> Frame {
        self.0.extend(number.to_le_bytes());
        self
    }

    fn request(self, request: RequestId) -> Frame {
        self.number(request.0)
    }

    fn host(mut self, host: HostId) -> Frame {
        self.0.extend(host.0.to_le_bytes());
        self
    }

    fn shell(mut self, shell: ShellId) -> Frame {
        self.0.extend(shell.0.to_le_bytes());
        self
    }

    fn bytes(self, bytes: &[u8]) -> Frame {
        let mut frame = self.number(bytes.len() as u32);
        frame.0.extend_from_slice(bytes);
        frame
    }

    fn path(self, path: &Path) -> Frame {
        self.bytes(&path_bytes(path))
    }

    fn size(self, size: Size) -> Frame {
        [size.columns, size.lines, size.cell_width, size.cell_height]
            .into_iter()
            .fold(self, |mut frame, number| {
                frame.0.extend(number.to_le_bytes());
                frame
            })
    }

    fn finish(mut self) -> Vec<u8> {
        let length = (self.0.len() - LENGTH_BYTES) as u32;
        self.0[..LENGTH_BYTES].copy_from_slice(&length.to_le_bytes());
        self.0
    }
}

/// The fields of a frame's body not yet read. Each read returns the field and the fields after
/// it, or `None` when the body ends first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    fn take<const N: usize>(self) -> Option<([u8; N], Fields<'a>)> {
        let (taken, rest) = self.0.split_first_chunk::<N>()?;
        Some((*taken, Fields(rest)))
    }

    fn byte(self) -> Option<(u8, Fields<'a>)> {
        let ([byte], rest) = self.take::<1>()?;
        Some((byte, rest))
    }

    fn number(self) -> Option<(u32, Fields<'a>)> {
        let (bytes, rest) = self.take()?;
        Some((u32::from_le_bytes(bytes), rest))
    }

    /// A `bool`, written as the number 0 or 1.
    fn flag(self) -> Option<(bool, Fields<'a>)> {
        let (number, rest) = self.number()?;
        let flag = match number {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some((flag, rest))
    }

    fn short(self) -> Option<(u16, Fields<'a>)> {
        let (bytes, rest) = self.take()?;
        Some((u16::from_le_bytes(bytes), rest))
    }

    fn host(self) -> Option<(HostId, Fields<'a>)> {
        let (bytes, rest) = self.take()?;
        Some((HostId(u64::from_le_bytes(bytes)), rest))
    }

    fn request(self) -> Option<(RequestId, Fields<'a>)> {
        let (number, rest) = self.number()?;
        Some((RequestId(number), rest))
    }

    fn shell(self) -> Option<(ShellId, Fields<'a>)> {
        let (bytes, rest) = self.take()?;
        Some((ShellId(u64::from_le_bytes(bytes)), rest))
    }

    fn bytes(self) -> Option<(&'a [u8], Fields<'a>)> {
        let (length, rest) = self.number()?;
        let (bytes, rest) = rest.0.split_at_checked(length as usize)?;
        Some((bytes, Fields(rest)))
    }

    fn string(self) -> Option<(String, Fields<'a>)> {
        let (bytes, rest) = self.bytes()?;
        Some((String::from_utf8(bytes.to_vec()).ok()?, rest))
    }

    /// An environment variable, its name and then its value.
    fn variable(self) -> Option<((String, String), Fields<'a>)> {
        let (name, rest) = self.string()?;
        let (value, rest) = rest.string()?;
        Some(((name, value), rest))
    }

    fn path(self) -> Option<(PathBuf, Fields<'a>)> {
        let (bytes, rest) = self.bytes()?;
        Some((path_from(bytes)?, rest))
    }

    fn size(self) -> Option<(Size, Fields<'a>)> {
        let (columns, rest) = self.short()?;
        let (lines, rest) = rest.short()?;
        let (cell_width, rest) = rest.short()?;
        let (cell_height, rest) = rest.short()?;
        let size = Size {
            columns,
            lines,
            cell_width,
            cell_height,
        };
        Some((size, rest))
    }

    fn listed_shell(self) -> Option<(ListedShell, Fields<'a>)> {
        let (shell, rest) = self.shell()?;
        let (pid, rest) = rest.number()?;
        let (size, rest) = rest.size()?;
        let (scrollback, rest) = rest.number()?;
        let listed = ListedShell {
            shell,
            pid,
            size,
            scrollback: scrollback as usize,
        };
        Some((listed, rest))
    }

    /// `count` fields that `field` reads one after the other.
    fn list<T>(
        self,
        count: u32,
        field: impl Fn(Fields<'a>) -> Option<(T, Fields<'a>)>,
    ) -> Option<(Vec<T>, Fields<'a>)> {
        // The count comes from the socket, so the list grows with what the body holds instead
        // of taking room for the count up front.
        (0..count).try_fold((Vec::new(), self), |(mut list, fields), _| {
            let (item, rest) = field(fields)?;
            list.push(item);
            Some((list, rest))
        })
    }
}

#[cfg(test)]
mod tests;
