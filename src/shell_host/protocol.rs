//! The messages between a window and the shell host, and their bytes on the socket. This
//! module is in the pure core.
//!
//! Each message is a frame: its length as a little-endian `u32`, then a byte for its kind,
//! then its fields. A number is little-endian, and a string, a path or bytes is its length as
//! a `u32` followed by its bytes. A path's bytes are the platform's: as they are on macOS and
//! Linux, and each UTF-16 unit as two little-endian bytes on Windows. An empty path stands for
//! no folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::pty::Size;

/// The version of these messages. A window and a shell host of different versions can't talk,
/// and the hello tells them so (`docs/design.md`, Updates). Change it with every change to the
/// messages, because a restart after an update keeps the shell host only when the version
/// stays.
pub(crate) const VERSION: u32 = 1;

/// Whether a program that printed `printed` for the flag `--protocol-version`, or failed to
/// (`None`), speaks `VERSION`, so that a restart into it keeps the shells (`docs/design.md`,
/// Updates). A program that prints no number, such as one from before the flag, doesn't.
pub(crate) fn speaks_this_version(printed: Option<&[u8]>) -> bool {
    printed
        .and_then(|printed| std::str::from_utf8(printed).ok())
        .and_then(|printed| printed.trim().parse::<u32>().ok())
        == Some(VERSION)
}

/// The longest frame either side accepts: a replay of 4 MiB with room to spare. A longer
/// length means the bytes on the socket aren't frames.
const MAX_FRAME: usize = 8 * 1024 * 1024;

/// The bytes of a frame's length.
const LENGTH_BYTES: usize = 4;

/// The number the shell host gives a shell when it opens it, which the saved windows record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ShellId(pub(crate) u64);

/// A shell in the answer to `ToHost::List`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ListedShell {
    pub(crate) shell: ShellId,
    /// The shell's process, from which the window reads its folder and its command in the
    /// foreground.
    pub(crate) pid: u32,
    /// The size the shell's PTY has, which the output was written for.
    pub(crate) size: Size,
}

/// A message from a window to the shell host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToHost {
    /// The first message on a connection. The shell host answers with its own version.
    Hello { version: u32 },
    /// Starts `program` with `args` in `folder` on a new PTY of `size`. The answer is
    /// `ToWindow::Opened` or `ToWindow::NotOpened`, and the shell's output goes to this window.
    Open {
        program: String,
        args: Vec<String>,
        folder: PathBuf,
        size: Size,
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
    List,
    /// Asks for the shell's kept output as `ToWindow::Replay`, and for its later output. A
    /// shell that is gone gets `ToWindow::Ended` instead.
    Attach { shell: ShellId },
    /// Asks another connected window to open a new window, for a second launch of the same
    /// program (`docs/design.md`, Windows and quitting). The answer is `ToWindow::HandedOver`.
    HandOver,
    /// Keeps the shell's later output in its buffer and sends it to no window, until a window
    /// attaches it again. The window closed, and the shell runs on.
    Detach { shell: ShellId },
}

/// A message from the shell host to a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ToWindow {
    /// The answer to the window's hello, with the number of shells that run, which a window
    /// of another version counts before it ends them.
    Hello { version: u32, shells: u32 },
    /// The shell of a `ToHost::Open` runs.
    Opened { shell: ShellId, pid: u32 },
    /// The shell of a `ToHost::Open` couldn't start, and why.
    NotOpened { problem: String },
    /// Every shell of the shell host, the answer to `ToHost::List`.
    Shells(Vec<ListedShell>),
    /// Bytes that the shell wrote.
    Output { shell: ShellId, bytes: Vec<u8> },
    /// The shell exited, after its last output.
    Ended { shell: ShellId },
    /// The kept output of a shell, the answer to `ToHost::Attach`. The bytes from
    /// `unreceived` on reached no window before. `folder` is the last folder that the shell
    /// reported through shell integration, which the kept bytes may no longer hold.
    Replay {
        shell: ShellId,
        bytes: Vec<u8>,
        unreceived: usize,
        folder: Option<PathBuf>,
    },
    /// The shell reported a folder through shell integration (ADR 0005) that differs from the
    /// one it reported before. It follows the output that held the report.
    Folder { shell: ShellId, folder: PathBuf },
    /// The answer to `ToHost::HandOver`: whether another window was connected and got
    /// `ToWindow::OpenWindow`.
    HandedOver { handed: bool },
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
const OPENED: u8 = 1;
const NOT_OPENED: u8 = 2;
const SHELLS: u8 = 3;
const OUTPUT: u8 = 4;
const ENDED: u8 = 5;
const REPLAY: u8 = 6;
const HANDED_OVER: u8 = 7;
const OPEN_WINDOW: u8 = 8;
const FOLDER: u8 = 9;

impl ToHost {
    /// The message as a frame.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let frame = Frame::default();
        match self {
            ToHost::Hello { version } => frame.kind(HELLO).number(*version),
            ToHost::Open {
                program,
                args,
                folder,
                size,
            } => args
                .iter()
                .fold(
                    frame
                        .kind(OPEN)
                        .bytes(program.as_bytes())
                        .number(args.len() as u32),
                    |frame, arg| frame.bytes(arg.as_bytes()),
                )
                .path(folder)
                .size(*size),
            ToHost::Input { shell, bytes } => frame.kind(INPUT).shell(*shell).bytes(bytes),
            ToHost::Resize { shell, size } => frame.kind(RESIZE).shell(*shell).size(*size),
            ToHost::End { shell } => frame.kind(END).shell(*shell),
            ToHost::EndAll => frame.kind(END_ALL),
            ToHost::List => frame.kind(LIST),
            ToHost::Attach { shell } => frame.kind(ATTACH).shell(*shell),
            ToHost::HandOver => frame.kind(HAND_OVER),
            ToHost::Detach { shell } => frame.kind(DETACH).shell(*shell),
        }
        .finish()
    }

    /// The message in a frame's body, or `None` when the body holds no whole message or more
    /// than one.
    pub(crate) fn decode(body: &[u8]) -> Option<ToHost> {
        let mut fields = Fields(body);
        let message = match fields.byte()? {
            HELLO => ToHost::Hello {
                version: fields.number()?,
            },
            OPEN => {
                let program = fields.string()?;
                let count = fields.number()?;
                let args = (0..count)
                    .map(|_| fields.string())
                    .collect::<Option<Vec<_>>>()?;
                ToHost::Open {
                    program,
                    args,
                    folder: fields.path()?,
                    size: fields.size()?,
                }
            }
            INPUT => ToHost::Input {
                shell: fields.shell()?,
                bytes: fields.bytes()?.to_vec(),
            },
            RESIZE => ToHost::Resize {
                shell: fields.shell()?,
                size: fields.size()?,
            },
            END => ToHost::End {
                shell: fields.shell()?,
            },
            END_ALL => ToHost::EndAll,
            LIST => ToHost::List,
            ATTACH => ToHost::Attach {
                shell: fields.shell()?,
            },
            HAND_OVER => ToHost::HandOver,
            DETACH => ToHost::Detach {
                shell: fields.shell()?,
            },
            _ => return None,
        };
        fields.0.is_empty().then_some(message)
    }
}

impl ToWindow {
    /// The message as a frame.
    pub(crate) fn encode(&self) -> Vec<u8> {
        let frame = Frame::default();
        match self {
            ToWindow::Hello { version, shells } => {
                frame.kind(HELLO).number(*version).number(*shells)
            }
            ToWindow::Opened { shell, pid } => frame.kind(OPENED).shell(*shell).number(*pid),
            ToWindow::NotOpened { problem } => frame.kind(NOT_OPENED).bytes(problem.as_bytes()),
            ToWindow::Shells(shells) => shells.iter().fold(
                frame.kind(SHELLS).number(shells.len() as u32),
                |frame, listed| {
                    frame
                        .shell(listed.shell)
                        .number(listed.pid)
                        .size(listed.size)
                },
            ),
            ToWindow::Output { shell, bytes } => frame.kind(OUTPUT).shell(*shell).bytes(bytes),
            ToWindow::Ended { shell } => frame.kind(ENDED).shell(*shell),
            ToWindow::Replay {
                shell,
                bytes,
                unreceived,
                folder,
            } => frame
                .kind(REPLAY)
                .shell(*shell)
                .bytes(bytes)
                .number(*unreceived as u32)
                .path(folder.as_deref().unwrap_or(Path::new(""))),
            ToWindow::Folder { shell, folder } => frame.kind(FOLDER).shell(*shell).path(folder),
            ToWindow::HandedOver { handed } => frame.kind(HANDED_OVER).number(u32::from(*handed)),
            ToWindow::OpenWindow => frame.kind(OPEN_WINDOW),
        }
        .finish()
    }

    /// The message in a frame's body, or `None` when the body holds no whole message or more
    /// than one.
    pub(crate) fn decode(body: &[u8]) -> Option<ToWindow> {
        let mut fields = Fields(body);
        let message = match fields.byte()? {
            HELLO => ToWindow::Hello {
                version: fields.number()?,
                shells: fields.number()?,
            },
            OPENED => ToWindow::Opened {
                shell: fields.shell()?,
                pid: fields.number()?,
            },
            NOT_OPENED => ToWindow::NotOpened {
                problem: fields.string()?,
            },
            SHELLS => {
                let count = fields.number()?;
                let shells = (0..count)
                    .map(|_| {
                        Some(ListedShell {
                            shell: fields.shell()?,
                            pid: fields.number()?,
                            size: fields.size()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                ToWindow::Shells(shells)
            }
            OUTPUT => ToWindow::Output {
                shell: fields.shell()?,
                bytes: fields.bytes()?.to_vec(),
            },
            ENDED => ToWindow::Ended {
                shell: fields.shell()?,
            },
            REPLAY => ToWindow::Replay {
                shell: fields.shell()?,
                bytes: fields.bytes()?.to_vec(),
                unreceived: fields.number()? as usize,
                folder: Some(fields.path()?).filter(|folder| !folder.as_os_str().is_empty()),
            },
            FOLDER => ToWindow::Folder {
                shell: fields.shell()?,
                folder: fields.path()?,
            },
            HANDED_OVER => ToWindow::HandedOver {
                handed: match fields.number()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
            },
            OPEN_WINDOW => ToWindow::OpenWindow,
            _ => return None,
        };
        fields.0.is_empty().then_some(message)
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
    fn kind(mut self, kind: u8) -> Frame {
        self.0.push(kind);
        self
    }

    fn number(mut self, number: u32) -> Frame {
        self.0.extend(number.to_le_bytes());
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

/// The fields of a frame's body not yet read. Each read returns `None` when the body ends
/// first.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn number(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn short(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn shell(&mut self) -> Option<ShellId> {
        self.take().map(u64::from_le_bytes).map(ShellId)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = self.number()? as usize;
        let (bytes, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(bytes)
    }

    fn string(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }

    fn path(&mut self) -> Option<PathBuf> {
        path_from(self.bytes()?)
    }

    fn size(&mut self) -> Option<Size> {
        Some(Size {
            columns: self.short()?,
            lines: self.short()?,
            cell_width: self.short()?,
            cell_height: self.short()?,
        })
    }
}

#[cfg(test)]
mod tests;
