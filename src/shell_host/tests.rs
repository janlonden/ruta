//! Tests of the shell host and a window's connection to it. Each test runs a shell host in a
//! thread on a socket of its own, with real `/bin/sh` shells. This module also holds the
//! helpers that start such a shell host for the tests of the PTY and the windows.

use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;
use std::thread::JoinHandle;

use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;

use super::*;
use crate::pty::{Listener, Size, new_term};
use crate::testing::{self, sh, wait_for};

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// A socket in a new folder of its own.
fn new_socket() -> PathBuf {
    testing::folder("host").join("s")
}

/// Starts a shell host in a thread on `socket`, and returns the thread, which ends when the
/// shell host does.
fn serve_in_thread(socket: &Path) -> JoinHandle<()> {
    let listener = serve::bind(socket).unwrap().unwrap();
    let socket = socket.to_path_buf();
    std::thread::spawn(move || serve::serve(&listener, &socket))
}

/// A connection to a new shell host that runs in a thread on a socket of its own.
pub(crate) fn connection() -> Arc<Connection> {
    let socket = new_socket();
    serve_in_thread(&socket);
    Connection::connect(&socket).unwrap()
}

/// A connection to one shell host that the tests share, for the tests that never end every
/// shell.
pub(crate) fn shared_connection() -> Arc<Connection> {
    static SHARED: OnceLock<Arc<Connection>> = OnceLock::new();
    Arc::clone(SHARED.get_or_init(connection))
}

/// A terminal state that nothing reads but the test.
fn term() -> (Arc<FairMutex<Term<Listener>>>, Listener) {
    let (listener, events) = Listener::new();
    // The events matter to no test here, and the receiver would close the channel.
    std::mem::forget(events);
    (
        Arc::new(FairMutex::new(new_term(SIZE, listener.clone()))),
        listener,
    )
}

/// Opens `/bin/sh` in a new folder through `connection`.
fn open(connection: &Connection) -> (ShellId, u32) {
    let (term, listener) = term();
    connection
        .open(&sh(), &testing::folder("shell"), SIZE, term, listener)
        .unwrap()
}

#[test]
fn the_socket_folder_is_open_only_to_its_owner() {
    let socket = testing::folder("private").join("state/shell-hosts/s");
    let listener = serve::bind(&socket).unwrap();
    assert!(listener.is_some());
    let mode = std::fs::metadata(socket.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_socket_folder_that_others_can_open_is_closed_to_them() {
    let folder = testing::folder("opened");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    serve::bind(&folder.join("s")).unwrap();
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_second_shell_host_leaves_the_socket_to_the_first() {
    let socket = new_socket();
    serve_in_thread(&socket);
    assert!(serve::bind(&socket).unwrap().is_none());
    Connection::connect(&socket).unwrap();
}

#[test]
fn the_flag_names_the_socket() {
    let args = ["--shell-host", "/state/s"].map(OsString::from);
    assert_eq!(socket_in_args(args), Some(PathBuf::from("/state/s")));
    assert_eq!(socket_in_args([OsString::from("--shell-host")]), None);
    assert_eq!(socket_in_args([]), None);
    assert_eq!(socket_in_args([OsString::from("README.md")]), None);
}

#[test]
fn the_list_has_each_shell_with_its_pid_and_size() {
    let connection = connection();
    let (first, first_pid) = open(&connection);
    let (second, second_pid) = open(&connection);
    connection.resize(
        second,
        Size {
            columns: 100,
            ..SIZE
        },
    );
    let listed = connection.list().unwrap();
    let listed: Vec<_> = listed
        .into_iter()
        .map(|listed| (listed.shell, listed.pid, listed.size.columns))
        .collect();
    assert_eq!(listed, [(first, first_pid, 80), (second, second_pid, 100)]);
}

#[test]
fn a_shell_that_cant_start_says_why() {
    let (term, listener) = term();
    let shell = crate::shell_program::Shell {
        program: "/no/such/shell".into(),
        args: vec![],
    };
    let error = connection()
        .open(&shell, &testing::folder("missing"), SIZE, term, listener)
        .unwrap_err();
    assert!(format!("{error:#}").contains("/no/such/shell"), "{error:#}");
}

#[test]
fn ending_every_shell_empties_the_list() {
    let connection = connection();
    open(&connection);
    open(&connection);
    connection.end_all();
    wait_for("the shells end", || connection.list().unwrap().is_empty());
}

#[test]
fn a_window_that_attaches_gets_the_kept_output_and_where_its_unreceived_bytes_start() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("replay");
    let first = Connection::connect(&socket).unwrap();
    let (first_term, listener) = term();
    let (shell, _) = first
        .open(&sh(), &folder, SIZE, Arc::clone(&first_term), listener)
        .unwrap();
    first.input(
        shell,
        b"echo before-$((6*7)); sleep 0.5; echo after-$((6*7)); touch done\r",
    );
    wait_for("the first window shows the output", || {
        screen(&first_term.lock()).contains("before-42")
    });
    drop(first);
    wait_for("the shell writes while no window is connected", || {
        folder.join("done").exists()
    });
    // The shell host reads the output before the shell runs `touch`, and a moment more lets
    // its thread keep it.
    std::thread::sleep(std::time::Duration::from_millis(100));

    let second = Connection::connect(&socket).unwrap();
    let (term, listener) = term();
    let (bytes, unreceived) = second.attach(shell, term, listener).unwrap().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let (received, unreceived) = text.split_at(unreceived);
    assert!(received.contains("before-42"), "{received:?}");
    assert!(!received.contains("after-42"), "{received:?}");
    assert!(unreceived.contains("after-42"), "{unreceived:?}");
}

#[test]
fn a_window_that_attaches_to_a_shell_that_is_gone_gets_nothing() {
    let (term, listener) = term();
    assert_eq!(
        connection().attach(ShellId(99), term, listener).unwrap(),
        None
    );
}

#[test]
fn the_shell_host_ends_once_its_last_shell_ended_and_no_window_is_connected() {
    let socket = new_socket();
    let host = serve_in_thread(&socket);
    let connection = Connection::connect(&socket).unwrap();
    let (shell, _) = open(&connection);
    connection.input(shell, b"exit\r");
    drop(connection);
    wait_for("the shell host ends", || host.is_finished());
    assert!(!socket.exists());
}

#[test]
fn the_shell_host_keeps_running_while_a_shell_runs_without_a_window() {
    let socket = new_socket();
    let host = serve_in_thread(&socket);
    let connection = Connection::connect(&socket).unwrap();
    open(&connection);
    drop(connection);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!host.is_finished());
    Connection::connect(&socket).unwrap().end_all();
    wait_for("the shell host ends", || host.is_finished());
}

/// The text on the screen of `term`, one line per row.
fn screen(term: &Term<Listener>) -> String {
    let mut text = String::new();
    let mut line = None;
    for cell in term.renderable_content().display_iter {
        if line.is_some() && line != Some(cell.point.line) {
            text.push('\n');
        }
        line = Some(cell.point.line);
        text.push(cell.c);
    }
    text
}
