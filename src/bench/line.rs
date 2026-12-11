//! The lines of the file that `RUTA_BENCH` names, which `bench.sh` reads. This module is in
//! the pure core. A line is a value that `Display` writes, so the frame log writes each frame's
//! line into its own buffer and makes no `String` per frame.

use std::fmt;
use std::time::Duration;

/// The line of the first frame: when it ended, as the time since the Unix epoch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FirstFrame(pub(crate) Duration);

impl fmt::Display for FirstFrame {
    /// Writes the seconds to the microsecond.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            formatter,
            "first-frame {}.{:06}",
            self.0.as_secs(),
            self.0.subsec_micros()
        )
    }
}

/// The line of one frame: how long it took.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame(pub(crate) Duration);

impl fmt::Display for Frame {
    /// Writes the milliseconds to the microsecond.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let micros = self.0.as_micros();
        writeln!(formatter, "frame {}.{:03}", micros / 1000, micros % 1000)
    }
}

#[cfg(test)]
mod tests;
