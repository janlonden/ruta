//! Tests of the shell host and a window's connection to it. Each test runs a shell host in a
//! thread on a socket or a named pipe of its own, with real `/bin/sh` shells, or `cmd.exe` on
//! Windows. This module also holds the helpers that start such a shell host for the tests of
//! the PTY and the windows.

use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::OnceLock;
use std::thread::JoinHandle;

use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
#[cfg(unix)]
use futures::channel::mpsc::UnboundedReceiver;

use super::protocol::{ToHost, ToWindow};
use super::*;
#[cfg(unix)]
use crate::pty::Event;
use crate::pty::{Listener, ReportedFolder, Size, new_term};
use crate::testing::{self, sh, wait_for};

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

/// A socket in a new folder of its own.
#[cfg(unix)]
pub(crate) fn new_socket() -> PathBuf {
    testing::folder("host").join("s")
}

/// A named pipe of its own.
#[cfg(windows)]
pub(crate) fn new_socket() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    PathBuf::from(format!(r"\\.\pipe\ruta-test-{}-{n}", std::process::id()))
}

/// Starts a shell host in a thread on `socket`, and returns the thread, which ends when the
/// shell host does.
pub(crate) fn serve_in_thread(socket: &Path) -> JoinHandle<()> {
    let listener = serve::bind(socket).unwrap().unwrap();
    let socket = socket.to_path_buf();
    std::thread::spawn(move || serve::serve(&listener, &socket))
}

/// Starts a stand-in for a shell host of another protocol version on `socket`, which says it
/// has `shells` shells. It answers each connection with its hello, and the thread ends once a
/// window sends `EndAll`.
pub(crate) fn serve_another_version_in_thread(socket: &Path, shells: u32) -> JoinHandle<()> {
    let listener = serve::bind(socket).unwrap().unwrap();
    #[cfg(unix)]
    let socket = socket.to_path_buf();
    let hello = ToWindow::Hello {
        version: protocol::VERSION + 1,
        shells,
    };
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            // A window that only looks whether the socket listens has closed it already.
            let _ = stream.write_all(&hello.encode());
            let mut frames = Frames::default();
            let mut ended = false;
            while frames
                .read(&mut stream, |body| {
                    ended |= ToHost::decode(body) == Some(ToHost::EndAll);
                })
                .unwrap_or(false)
            {}
            if ended {
                // A named pipe goes away with its listener when the thread returns.
                #[cfg(unix)]
                std::fs::remove_file(&socket).unwrap();
                return;
            }
        }
    })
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

/// A program file in an app bundle of a new folder, which prints `version` and exits with
/// `status`, as a newly installed Ruta answers the flag `--protocol-version`. On Windows it is
/// a `.cmd` file.
fn program_that_prints(version: u32, status: u8) -> PathBuf {
    let bundle = testing::folder("program").join("Ruta.app/Contents/MacOS");
    std::fs::create_dir_all(&bundle).unwrap();
    #[cfg(unix)]
    let program = {
        let program = bundle.join("ruta");
        std::fs::write(
            &program,
            format!("#!/bin/sh\nprintf '{version}\\n'\nexit {status}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    };
    #[cfg(windows)]
    let program = {
        let program = bundle.join("ruta.cmd");
        std::fs::write(
            &program,
            format!("@echo off\r\necho {version}\r\nexit /b {status}\r\n"),
        )
        .unwrap();
        program
    };
    // On Linux a shell that another test thread forks while the file is open for writing
    // keeps it open until its exec, and running the program fails with "Text file busy"
    // until then.
    wait_for("the program file can run", || {
        Command::new(&program).output().is_ok()
    });
    program
}

/// A program file of a new install that speaks this Ruta's protocol version.
pub(crate) fn program_of_this_version() -> PathBuf {
    program_that_prints(protocol::VERSION, 0)
}

/// A program file of a new install that speaks another protocol version.
pub(crate) fn program_of_another_version() -> PathBuf {
    program_that_prints(protocol::VERSION + 1, 0)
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

/// Opens the test shell in a new folder through `connection`.
fn open(connection: &Connection) -> (ShellId, u32) {
    let (term, listener) = term();
    connection
        .open(
            &sh(),
            &testing::folder("shell"),
            SIZE,
            term,
            listener,
            ReportedFolder::default(),
        )
        .unwrap()
}

#[test]
#[cfg(unix)]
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
#[cfg(unix)]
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
    let listed = connection.list().unwrap().shells;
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
        .open(
            &shell,
            &testing::folder("missing"),
            SIZE,
            term,
            listener,
            ReportedFolder::default(),
        )
        .unwrap_err();
    assert!(format!("{error:#}").contains("/no/such/shell"), "{error:#}");
}

#[test]
fn ending_every_shell_empties_the_list() {
    let connection = connection();
    open(&connection);
    open(&connection);
    connection.end_all();
    wait_for("the shells end", || {
        connection.list().unwrap().shells.is_empty()
    });
}

/// A terminal state whose events the test reads.
#[cfg(unix)]
fn term_with_events() -> (
    Arc<FairMutex<Term<Listener>>>,
    Listener,
    UnboundedReceiver<Event>,
) {
    let (listener, events) = Listener::new();
    let term = Arc::new(FairMutex::new(new_term(SIZE, listener.clone())));
    (term, listener, events)
}

/// The events that arrived so far.
#[cfg(unix)]
fn arrived(events: &mut UnboundedReceiver<Event>) -> Vec<Event> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

/// Opens `/bin/sh` in `folder` through a first connection to a shell host on `socket`, types
/// `command`, waits until the screen shows `shown`, and disconnects. The shell keeps running.
#[cfg(unix)]
fn type_and_disconnect(socket: &Path, folder: &Path, command: &[u8], shown: &str) -> ShellId {
    let first = Connection::connect(socket).unwrap();
    let (term, listener) = term();
    let (shell, _) = first
        .open(
            &sh(),
            folder,
            SIZE,
            Arc::clone(&term),
            listener,
            ReportedFolder::default(),
        )
        .unwrap();
    first.input(shell, command);
    wait_for("the first window shows the output", || {
        screen(&term.lock()).contains(shown)
    });
    shell
}

#[test]
#[cfg(unix)]
fn a_replay_shows_the_kept_output_and_rings_only_the_bells_that_no_window_received() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("replay");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf 'before-%s\\a' $((6*7)); sleep 0.5; printf 'after-%s\\a' $((6*7)); touch done\r",
        "before-42",
    );
    wait_for("the shell writes while no window is connected", || {
        folder.join("done").exists()
    });
    // The shell host reads the output before the shell runs `touch`, and a moment more lets
    // its thread keep it.
    std::thread::sleep(std::time::Duration::from_millis(100));

    let second = Connection::connect(&socket).unwrap();
    let (term, listener, mut events) = term_with_events();
    assert!(
        second
            .attach(
                shell,
                Arc::clone(&term),
                listener,
                ReportedFolder::default()
            )
            .unwrap()
    );
    let text = screen(&term.lock());
    assert!(
        text.contains("before-42") && text.contains("after-42"),
        "{text}"
    );
    let bells = arrived(&mut events)
        .into_iter()
        .filter(|event| matches!(event, Event::Bell))
        .count();
    assert_eq!(bells, 1);
}

#[test]
#[cfg(unix)]
fn a_replay_drops_the_replies_to_the_queries_in_its_bytes() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("replay-queries");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf '\\033[6n\\033[c\\033]11;?\\007asked-%s' $((6*7))\r",
        "asked-42",
    );

    let second = Connection::connect(&socket).unwrap();
    let (term, listener, mut events) = term_with_events();
    assert!(
        second
            .attach(
                shell,
                Arc::clone(&term),
                listener,
                ReportedFolder::default()
            )
            .unwrap()
    );
    assert!(screen(&term.lock()).contains("asked-42"));
    let replies: Vec<Event> = arrived(&mut events)
        .into_iter()
        .filter(|event| {
            matches!(
                event,
                Event::PtyWrite(_) | Event::ColorRequest(..) | Event::TextAreaSizeRequest(_)
            )
        })
        .collect();
    assert!(replies.is_empty(), "{replies:?}");

    second.input(shell, b"printf '\\033[6n'\r");
    wait_for("a live query gets its reply", || {
        arrived(&mut events)
            .iter()
            .any(|event| matches!(event, Event::PtyWrite(_)))
    });
}

#[test]
fn a_second_launch_hands_over_to_the_window_that_is_connected() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let first = Connection::connect(&socket).unwrap();
    let mut requests = first.take_window_requests().unwrap();
    let second = Connection::connect(&socket).unwrap();
    assert!(second.hand_over().unwrap());
    wait_for("the first window is asked to open a window", || {
        requests.try_recv().is_ok()
    });
}

#[test]
fn a_launch_with_no_other_window_connected_doesnt_hand_over() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let only = Connection::connect(&socket).unwrap();
    assert!(!only.hand_over().unwrap());
}

#[test]
fn a_window_that_attaches_to_a_shell_that_is_gone_gets_nothing() {
    let (term, listener) = term();
    assert!(
        !connection()
            .attach(ShellId(99), term, listener, ReportedFolder::default())
            .unwrap()
    );
}

/// A stand-in shell host on `socket` that answers the first `ToHost::List` only once the
/// second one comes, and then answers both, the first with one shell and the second with none.
fn serve_late_answers_in_thread(socket: &Path) -> JoinHandle<()> {
    let listener = serve::bind(socket).unwrap().unwrap();
    std::thread::spawn(move || {
        let mut stream = listener.incoming().next().unwrap().unwrap();
        let mut frames = Frames::default();
        let mut lists = Vec::new();
        loop {
            let mut messages = Vec::new();
            let open = frames
                .read(&mut stream, |body| messages.extend(ToHost::decode(body)))
                .unwrap_or(false);
            for message in messages {
                match message {
                    ToHost::Hello { .. } => {
                        let hello = ToWindow::Hello {
                            version: protocol::VERSION,
                            shells: 1,
                        };
                        stream.write_all(&hello.encode()).unwrap();
                    }
                    ToHost::List { request } => lists.push(request),
                    _ => {}
                }
            }
            if let [first, second] = lists[..] {
                let listed = ListedShell {
                    shell: ShellId(1),
                    pid: 1,
                    size: SIZE,
                };
                for (request, shells) in [(first, vec![listed]), (second, vec![])] {
                    let running = RunningShells {
                        host: HostId(1),
                        shells,
                    };
                    let answer = ToWindow::Shells { request, running };
                    stream.write_all(&answer.encode()).unwrap();
                }
                lists.clear();
            }
            if !open {
                return;
            }
        }
    })
}

#[test]
fn an_answer_that_comes_after_the_wait_answers_no_later_request() {
    let socket = new_socket();
    serve_late_answers_in_thread(&socket);
    let connection = Connection::connect(&socket).unwrap();
    assert!(connection.list().is_err());
    assert_eq!(connection.list().unwrap().shells, vec![]);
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
    assert!(Connection::connect(&socket).is_err());
    #[cfg(unix)]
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
#[cfg(unix)]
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

#[test]
fn the_version_flag_asks_for_the_protocol_version() {
    assert!(asks_for_version([OsString::from("--protocol-version")]));
    assert!(!asks_for_version([]));
    assert!(!asks_for_version([OsString::from("README.md")]));
    assert!(!asks_for_version(
        ["--protocol-version", "README.md"].map(OsString::from)
    ));
}

#[test]
fn a_program_of_this_version_speaks_it() {
    assert!(program_speaks_this_version(&program_of_this_version()));
    assert!(!program_speaks_this_version(&program_of_another_version()));
}

#[test]
fn a_program_that_fails_does_not_speak_this_version() {
    let program = program_that_prints(protocol::VERSION, 1);
    assert!(!program_speaks_this_version(&program));
    assert!(!program_speaks_this_version(Path::new("/no/such/program")));
}

#[test]
fn a_shell_host_of_another_version_says_how_many_shells_it_has() {
    let socket = new_socket();
    serve_another_version_in_thread(&socket, 3);
    let Err(error) = Connection::connect(&socket) else {
        panic!("the connection speaks another version");
    };
    let other = error.downcast_ref::<OtherVersion>().unwrap();
    assert_eq!(other.shells, 3);
    assert!(format!("{error:#}").contains("speaks version"), "{error:#}");
}

#[test]
fn ending_a_shell_host_of_another_version_waits_until_it_is_gone() {
    let socket = new_socket();
    let host = serve_another_version_in_thread(&socket, 3);
    end_shell_host(&socket).unwrap();
    #[cfg(unix)]
    assert!(!socket.exists());
    wait_for("the shell host ends", || host.is_finished());
}
