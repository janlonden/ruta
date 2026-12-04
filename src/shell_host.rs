//! The shell host: the `ruta` process that owns the shells, and a window's connection to it
//! (`docs/adr/0008-a-shell-host-keeps-the-shells-running-after-ruta-quits.md`). `output`,
//! `protocol` and `socket` are in the pure core, and this file, `connection` and `serve` are
//! in the edge layer.

use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;

mod connection;
mod output;
mod protocol;
mod serve;
mod socket;

pub(crate) use connection::Connection;
pub(crate) use protocol::{ListedShell, ShellId};

/// The flag that makes `ruta` the shell host, followed by the socket's path.
const FLAG: &str = "--shell-host";

/// The bytes of one read from the socket.
const READ_SIZE: usize = 64 * 1024;

/// The socket that `args`, the program's arguments without the program, ask a shell host to
/// listen on, or `None` when they don't start one.
pub fn socket_in_args(args: impl IntoIterator<Item = OsString>) -> Option<PathBuf> {
    let mut args = args.into_iter();
    (args.next()? == FLAG).then(|| args.next().map(PathBuf::from))?
}

/// Runs the shell host on `socket` until its last shell has ended and no window is connected.
/// It returns at once when another shell host listens there.
///
/// # Errors
///
/// Returns the error of the file system when the socket can't be bound.
pub fn run(socket: &Path) -> anyhow::Result<()> {
    crate::process::start_session();
    if let Some(listener) = serve::bind(socket)? {
        serve::serve(&listener, socket);
    }
    Ok(())
}

/// Connects to the shell host of the running program, and starts it when none listens. Its
/// socket is in the folder of the saved windows.
///
/// # Errors
///
/// Returns why the program's path or the folder is unknown, or why the connection failed.
pub(crate) fn connect() -> anyhow::Result<Arc<Connection>> {
    let program = std::env::current_exe().context("finding the program file")?;
    let saved = crate::saved::default_path().context("finding the folder of the saved windows")?;
    let folder = saved
        .parent()
        .context("finding the folder of the saved windows")?;
    Connection::connect_or_start(&socket::path(folder, &program), &program)
}

/// The bytes read from a socket that don't yet make a whole frame.
#[derive(Default)]
struct Frames {
    pending: Vec<u8>,
}

impl Frames {
    /// Reads from `stream` once and hands the body of each whole frame to `handle`. Says
    /// whether the stream is still open.
    ///
    /// # Errors
    ///
    /// Returns the error of the read, or `InvalidData` for a frame longer than any message.
    fn read(&mut self, stream: &mut UnixStream, mut handle: impl FnMut(&[u8])) -> io::Result<bool> {
        let start = self.pending.len();
        self.pending.resize(start + READ_SIZE, 0);
        let read = loop {
            match stream.read(&mut self.pending[start..]) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                read => break read,
            }
        };
        self.pending.truncate(start + *read.as_ref().unwrap_or(&0));
        let read = read?;
        let mut used = 0;
        while let Some((body, length)) =
            protocol::next_frame(&self.pending[used..]).map_err(|_| {
                io::Error::new(ErrorKind::InvalidData, "a frame longer than any message")
            })?
        {
            handle(body);
            used += length;
        }
        self.pending.drain(..used);
        Ok(read > 0)
    }
}

#[cfg(test)]
pub(crate) mod tests;
