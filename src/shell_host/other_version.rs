//! A shell host that speaks another protocol version than this Ruta: the error that a connect
//! returns, and the end of that shell host (`docs/design.md`, Updates). This module is in the
//! edge layer.

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, bail};

use super::protocol::{ToHost, VERSION};
use super::{CONNECT_INTERVAL, PATIENCE, Stream};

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
