//! The lines of the file that `RUTA_BENCH` names, which `bench.sh` reads. This module is in
//! the pure core.

use std::time::Duration;

/// The line of the first frame: when it ended, in seconds since the Unix epoch.
#[must_use]
pub(crate) fn first_frame(since_epoch: Duration) -> String {
    format!(
        "first-frame {}.{:06}\n",
        since_epoch.as_secs(),
        since_epoch.subsec_micros()
    )
}

/// The line of one frame: how long it took, in milliseconds.
#[must_use]
pub(crate) fn frame(took: Duration) -> String {
    let micros = took.as_micros();
    format!("frame {}.{:03}\n", micros / 1000, micros % 1000)
}

#[cfg(test)]
mod tests;
