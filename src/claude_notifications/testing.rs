//! What the window tests and the tests of the app's windows share about Claude Code's
//! notifications: a program with Claude Code's name in a terminal, and whether the
//! Notifications button is drawn. This
//! module is compiled only for tests.

use std::cell::RefCell;
use std::path::Path;

use gpui::{VisualTestContext, WindowHandle};

use crate::status_poll::STATUS_INTERVAL;
use crate::testing;
use crate::window::RutaWindow;

/// Runs a program at `program` that sleeps, as `sleep` does, in the focused terminal of
/// `window` and waits until the window's poll has seen it, which starts a read of the settings
/// file. The terminal's foreground command then has the program's file name, as Claude Code's
/// has.
pub(crate) fn run_program(
    window: WindowHandle<RutaWindow>,
    program: &Path,
    cx: &mut VisualTestContext,
) {
    testing::install_sleep(program);
    let name = program.file_name().unwrap().to_str().unwrap().to_string();
    let line = format!("'{}' 60\n", program.display());
    let id = window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            this.terminal(id)
                .unwrap()
                .read(cx)
                .pty()
                .write(line.into_bytes());
            id
        })
        .unwrap();
    let title = RefCell::new(String::new());
    testing::wait_for_showing(
        "the poll sees the program",
        || {
            cx.executor().advance_clock(STATUS_INTERVAL);
            cx.run_until_parked();
            let seen = window
                .read_with(cx, |this, _| this.status(id).unwrap().title().to_string())
                .unwrap();
            let found = seen == name;
            title.replace(seen);
            found
        },
        || format!("the title the poll saw: {:?}", title.borrow()),
    );
    cx.run_until_parked();
}

/// Runs a program named `claude` in the focused terminal, as `run_program` does, from the
/// folder `bin` beside the scratch folder's settings file `settings`.
pub(crate) fn run_claude(
    window: WindowHandle<RutaWindow>,
    settings: &Path,
    cx: &mut VisualTestContext,
) {
    let program = settings.parent().unwrap().join("bin").join("claude");
    run_program(window, &program, cx);
}

/// Whether the toolbar of the window of `cx` shows the Notifications button.
pub(crate) fn button_is_drawn(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds("notifications-button").is_some()
}
