//! What `RUTA_BENCH` makes the app record for `bench.sh`: the time of the first frame and the
//! time of each frame (`docs/performance.md`, Speed). This module is in the shell, and
//! `bench/line.rs` in the pure core makes the text of each line. Without `RUTA_BENCH` the app
//! records nothing.

mod line;

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use anyhow::Context;
use gpui::{App, Global};

/// The variable that names the file of the frames.
const VARIABLE: &str = "RUTA_BENCH";

/// The file that the frames go to.
struct FrameLog {
    file: RefCell<File>,
    first_frame_written: Cell<bool>,
}

/// The frame log, in an `Rc` so that the task at the end of a frame can hold it.
struct Recording(Rc<FrameLog>);

impl Global for Recording {}

/// Has every window record its frames to the file that `RUTA_BENCH` names, when it names one.
pub fn record_when_asked(cx: &mut App) {
    let Some(path) = std::env::var_os(VARIABLE) else {
        return;
    };
    if let Err(error) = record_to(Path::new(&path), cx) {
        eprintln!("ruta: {VARIABLE}: {error:#}");
    }
}

/// Has every window record its frames to the file at `path`, which this makes or empties.
///
/// # Errors
///
/// Returns the error of the file system when the file can't be made.
pub(crate) fn record_to(path: &Path, cx: &mut App) -> anyhow::Result<()> {
    let file = File::create(path).with_context(|| format!("making {}", path.display()))?;
    cx.set_global(Recording(Rc::new(FrameLog {
        file: RefCell::new(file),
        first_frame_written: Cell::new(false),
    })));
    Ok(())
}

/// Starts the time of a frame, when the app records frames. A window calls it first in its
/// render. GPUI draws and presents the whole frame before the main thread runs the next task,
/// so the task that this spawns ends the frame's time after the present.
pub(crate) fn frame_started(cx: &App) {
    let Some(Recording(log)) = cx.try_global::<Recording>() else {
        return;
    };
    let log = Rc::clone(log);
    let start = Instant::now();
    cx.foreground_executor()
        .spawn(async move {
            let took = start.elapsed();
            let mut text = String::new();
            if !log.first_frame_written.replace(true) {
                // A clock before the epoch can't happen on a machine that runs the bench.
                let since_epoch = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default();
                text.push_str(&line::first_frame(since_epoch));
            }
            text.push_str(&line::frame(took));
            // A failed write leaves a gap that the bench's count of frames shows, and the app
            // has nothing better to do with it.
            let _ = log.file.borrow_mut().write_all(text.as_bytes());
        })
        .detach();
}
