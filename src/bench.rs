//! What `RUTA_BENCH` makes the app record for `bench.sh`: the time of the first frame and the
//! time of each frame (`docs/performance.md`, Speed). This module is in the shell,
//! `bench/file.rs` in the edge writes the file, and `bench/line.rs` in the pure core makes the
//! text of each line. Without `RUTA_BENCH` the app records nothing.

mod file;
mod line;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Global};

use file::FrameLog;

/// The environment variable that names the file of the frames.
const FRAME_LOG_VARIABLE: &str = "RUTA_BENCH";

/// The frame log as the app's global, in an `Rc` so that the task at the end of a frame can
/// hold it.
struct GlobalFrameLog(Rc<RefCell<FrameLog>>);

impl Global for GlobalFrameLog {}

/// Has every window record its frames to the file that `RUTA_BENCH` names, when it names one.
pub fn record_when_asked(cx: &mut App) {
    let Some(path) = std::env::var_os(FRAME_LOG_VARIABLE) else {
        return;
    };
    if let Err(error) = record_to(Path::new(&path), cx) {
        eprintln!("ruta: {FRAME_LOG_VARIABLE}: {error:#}");
    }
}

/// Has every window record its frames to the file at `path`, which this makes or empties.
///
/// # Errors
///
/// Returns the error of the file system when the file can't be made.
pub(crate) fn record_to(path: &Path, cx: &mut App) -> anyhow::Result<()> {
    let log = FrameLog::create(path)?;
    cx.set_global(GlobalFrameLog(Rc::new(RefCell::new(log))));
    Ok(())
}

/// Starts the time of a frame, when the app records frames. A window calls it first in its
/// render. GPUI draws and presents the whole frame before the main thread runs the next task,
/// so the task that this spawns ends the frame's time after the present.
pub(crate) fn frame_started(cx: &App) {
    let Some(GlobalFrameLog(log)) = cx.try_global::<GlobalFrameLog>() else {
        return;
    };
    let log = Rc::clone(log);
    let start = Instant::now();
    cx.foreground_executor()
        .spawn(async move { log.borrow_mut().write_frame(start.elapsed()) })
        .detach();
}
