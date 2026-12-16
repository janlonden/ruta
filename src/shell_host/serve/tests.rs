//! Tests of the shell host's process that read what the app's shell host holds.

use std::sync::mpsc;
use std::time::Duration;

use crate::shell_host::tests::{TEST_QUIET, new_socket, serve_in_thread_writing_to};
use crate::shell_host::{Connection, OutputState, file_name};
use crate::terminal_size::Size;
use crate::testing::{self, wait_for};

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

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

/// A shell can exit just before the signal of a logout, and its thread can come to remove the
/// shell's file only after the signal. The write at the signal then skips the shell, which is
/// gone, so a removal would take the last text that a launch could restore. The test holds
/// the lock of the disk where the write of a terminal's file would hold it.
#[test]
fn a_shell_that_exited_before_the_session_ended_keeps_its_file_when_its_removal_comes_after() {
    let socket = new_socket();
    let terminals = testing::folder("files").join("terminals");
    let session_end = serve_in_thread_writing_to(&socket, &terminals, TEST_QUIET);
    let connection = Connection::connect(&socket).unwrap();
    let (state, events) = OutputState::new(SIZE, crate::config::SCROLLBACK_LINES);
    // The events matter to no test here, and the receiver would close the channel.
    std::mem::forget(events);
    let start = testing::shell_start(testing::sh(), &testing::folder("shell"), SIZE);
    let (shell, _) = connection.open(start, &state).unwrap();
    let host = connection.list().unwrap().host;
    let file = terminals.join(file_name(host, shell));
    wait_for("the shell host writes the shell's file", || file.exists());

    let disk = crate::locking::lock(&session_end.0.disk);
    connection.input(shell, b"exit\r");
    wait_for("the shell exits", || {
        connection.list().unwrap().shells.is_empty()
    });
    session_end.0.lock().shells.session_ends();
    drop(disk);

    // The thread of the shell takes the lock of the disk next, and a removal there takes no
    // longer than this.
    std::thread::sleep(Duration::from_millis(200));
    assert!(file.exists());
}

/// A window can end a shell just before the signal of a logout, and the removal of the shell's
/// file can wait for a write that is in progress until after the signal. The user closed that
/// terminal, so the file goes all the same. The test holds the lock of the disk where the
/// write of a terminal's file would hold it.
#[test]
fn a_shell_that_a_window_ended_before_the_session_ended_loses_its_file_when_its_removal_comes_after()
 {
    let socket = new_socket();
    let terminals = testing::folder("files").join("terminals");
    let session_end = serve_in_thread_writing_to(&socket, &terminals, TEST_QUIET);
    let connection = Connection::connect(&socket).unwrap();
    let (state, events) = OutputState::new(SIZE, crate::config::SCROLLBACK_LINES);
    // The events matter to no test here, and the receiver would close the channel.
    std::mem::forget(events);
    let start = testing::shell_start(testing::sh(), &testing::folder("shell"), SIZE);
    let (shell, _) = connection.open(start, &state).unwrap();
    let host = connection.list().unwrap().host;
    let file = terminals.join(file_name(host, shell));
    wait_for("the shell host writes the shell's file", || file.exists());
    // The thread that reads the first window's messages waits for the lock of the disk after
    // the end of the shell, so a second window asks for the list.
    let other = Connection::connect(&socket).unwrap();

    let disk = crate::locking::lock(&session_end.0.disk);
    connection.end(shell);
    wait_for("the shell host ends the shell", || {
        other.list().unwrap().shells.is_empty()
    });
    session_end.0.lock().shells.session_ends();
    drop(disk);

    wait_for("the file of the ended shell goes", || !file.exists());
}
