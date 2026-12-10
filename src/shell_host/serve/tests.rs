//! Tests of the shell host's process that read what the app's shell host holds.

use std::sync::mpsc;
use std::time::Duration;

use crate::shell_host::tests::new_socket;
use crate::testing;

/// The design's "5 seconds after its output stops" (`docs/design.md`, Windows and quitting),
/// read from the shell host that `run` starts, without waiting it out.
#[test]
fn the_shell_host_of_the_app_writes_a_terminal_5_seconds_after_its_output_stops() {
    let socket = new_socket();
    let terminals = testing::folder("terminals");
    let (sender, session_end) = mpsc::channel();
    // A failed bind ends the thread and drops the sender, which fails the receive.
    std::thread::spawn(move || {
        let watch = |session_end| sender.send(session_end).unwrap();
        crate::shell_host::serve_on(&socket, &terminals, watch).unwrap();
    });
    let session_end = session_end.recv().unwrap();
    assert_eq!(session_end.0.quiet, Duration::from_secs(5));
}
