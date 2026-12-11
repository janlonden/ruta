//! Tests of the threads that serve a shell in the shell host: the one that drains its PTY and
//! the one that hands its output on. They start `/bin/sh` on real PTYs.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::*;
use crate::locking::lock;
use crate::shell_integration::ShellIntegration;
use crate::terminal_size::Size;
use crate::testing::{self, wait_for};

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// A `ShellOutput` that counts the bytes it takes, and whose first `output` waits until the
/// test lets it go on.
#[derive(Clone, Default)]
struct HeldOutput(Arc<(Mutex<Held>, Condvar)>);

#[derive(Default)]
struct Held {
    /// Whether `output` has been called.
    called: bool,
    /// Whether `output` may return.
    let_go: bool,
    bytes: usize,
    /// The bytes that `output` had taken when `exited` came.
    exited_after: Option<usize>,
}

impl HeldOutput {
    fn held(&self) -> MutexGuard<'_, Held> {
        lock(&self.0.0)
    }

    fn let_go(&self) {
        self.held().let_go = true;
        self.0.1.notify_all();
    }
}

impl ShellOutput for HeldOutput {
    fn output(&mut self, bytes: &[u8]) -> Option<Instant> {
        let (held, changed) = &*self.0;
        let mut held = lock(held);
        held.called = true;
        while !held.let_go {
            held = changed.wait(held).unwrap_or_else(PoisonError::into_inner);
        }
        held.bytes += bytes.len();
        None
    }

    fn end_sync(&mut self) -> Option<Instant> {
        None
    }

    fn exited(self) {
        let mut held = self.held();
        held.exited_after = Some(held.bytes);
    }
}

/// Starts `/bin/sh` that writes `zeros` zero bytes and nothing else, and then makes the file
/// `done`, with its output handed to a new `HeldOutput`. Returns the output, the file, and the control that
/// keeps the shell alive.
fn write_zeros(name: &str, zeros: usize) -> (HeldOutput, std::path::PathBuf, PtyControl) {
    let folder = testing::folder(name);
    let done = folder.join("done");
    let shell = crate::shell_program::Shell {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            format!("head -c {zeros} /dev/zero; touch '{}'", done.display()),
        ],
    };
    let start = ShellStart {
        shell_integration: ShellIntegration::Off,
        ..testing::shell_start(shell, &folder, SIZE)
    };
    let (hosted, control) = spawn(&start, None).unwrap();
    let output = HeldOutput::default();
    hosted.run(output.clone()).unwrap();
    wait_for("the first output", || output.held().called);
    (output, done, control)
}

#[test]
fn a_shell_writes_on_while_its_output_waits_to_be_parsed() {
    let zeros = WAITING_OUTPUT_LIMIT / 2;
    let (output, done, _control) = write_zeros("writes-on", zeros);
    wait_for("the shell to write all", || done.exists());
    output.let_go();
    wait_for("the shell to exit", || output.held().exited_after.is_some());
    assert_eq!(output.held().exited_after, Some(zeros));
}

#[test]
fn a_shell_that_writes_faster_than_its_output_is_parsed_waits_for_the_parse() {
    // The parse holds up to the limit, the bytes that wait up to the limit, and the PTY a
    // little more.
    let zeros = 4 * WAITING_OUTPUT_LIMIT + 1024 * 1024;
    let (output, done, _control) = write_zeros("waits", zeros);
    // Without the limit the shell writes it all in a few milliseconds.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!done.exists());
    output.let_go();
    wait_for("the shell to exit", || output.held().exited_after.is_some());
    assert_eq!(output.held().exited_after, Some(zeros));
    assert!(done.exists());
}
