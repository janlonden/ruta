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

#[cfg(unix)]
use alacritty_terminal::event::Event;
#[cfg(unix)]
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
#[cfg(unix)]
use futures::channel::mpsc::UnboundedReceiver;

use super::protocol::{ToHost, ToWindow};
use super::*;
use crate::terminal_size::Size;
use crate::testing::{self, sh, wait_for};

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

const SCROLLBACK: usize = crate::config::SCROLLBACK_LINES;

/// How long the shell hosts of the tests that wait for a terminal's file wait after its output
/// stops, so that the tests don't wait out the app's `terminal_file::QUIET`.
pub(crate) const TEST_QUIET: Duration = Duration::from_millis(50);

/// A socket in a new folder of its own.
#[cfg(unix)]
pub(crate) fn new_socket() -> PathBuf {
    testing::folder("host").join("s")
}

/// A socket like `new_socket` whose folder outlives the test that makes it.
#[cfg(unix)]
fn shared_socket() -> PathBuf {
    testing::shared_folder("host").join("s")
}

/// A named pipe of its own. A pipe has no folder.
#[cfg(windows)]
fn shared_socket() -> PathBuf {
    new_socket()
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
/// shell host does. It writes its terminal files to a new folder, after the app's wait.
pub(crate) fn serve_in_thread(socket: &Path) -> JoinHandle<()> {
    serve_in_thread_with_files_in(socket, testing::folder("terminals"))
}

/// Starts a shell host in a thread on `socket` as `serve_in_thread` does, which writes its
/// terminal files to `terminals`.
fn serve_in_thread_with_files_in(socket: &Path, terminals: PathBuf) -> JoinHandle<()> {
    let listener = serve::bind(socket).unwrap().unwrap();
    let socket = socket.to_path_buf();
    std::thread::spawn(move || {
        let (quiet, resolve) = (terminal_file::QUIET, serve::without_links);
        serve::serve(&listener, &socket, &terminals, quiet, resolve, |_| {});
    })
}

/// Starts a shell host in a thread on `socket` that writes the file of a terminal to
/// `terminals` once its output has stopped for `quiet`, and returns what tells it that the
/// session ends.
pub(crate) fn serve_in_thread_writing_to(
    socket: &Path,
    terminals: &Path,
    quiet: Duration,
) -> serve::SessionEnd {
    let listener = serve::bind(socket).unwrap().unwrap();
    let (socket, terminals) = (socket.to_path_buf(), terminals.to_path_buf());
    let (sender, session_end) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let resolve = serve::without_links;
        let watch = |session_end| sender.send(session_end).unwrap();
        serve::serve(&listener, &socket, &terminals, quiet, resolve, watch);
    });
    session_end.recv().unwrap()
}

/// Writes the file of the shell `shell` of the shell host `host` into `terminals` with `text`
/// and `claude_session`, as the shell host writes it.
pub(crate) fn write_terminal_file(
    terminals: &Path,
    host: HostId,
    shell: ShellId,
    text: &[u8],
    claude_session: Option<crate::claude_session::SessionId>,
) {
    let file = terminal_file::TerminalFile {
        saved: std::time::SystemTime::now(),
        text: text.to_vec(),
        claude_session,
    };
    files::write_terminal(terminals, &file_name(host, shell), &file).unwrap();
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
    Arc::clone(SHARED.get_or_init(|| {
        // The shell host outlives the test that starts it, and so do its folders.
        let socket = shared_socket();
        serve_in_thread_with_files_in(&socket, testing::shared_folder("terminals"));
        Connection::connect(&socket).unwrap()
    }))
}

/// A program file in an app bundle of a new folder, which prints `version` and exits with
/// `status`, as a newly installed Ruta answers the flag `--protocol-version`. On Windows it is
/// a `.cmd` file.
fn program_that_prints(version: u32, status: u8) -> PathBuf {
    #[cfg(unix)]
    let script = format!("#!/bin/sh\nprintf '{version}\\n'\nexit {status}\n");
    #[cfg(windows)]
    let script = format!("@echo off\r\necho {version}\r\nexit /b {status}\r\n");
    program_file(&script)
}

/// A program file of a new install that runs `script`, a `/bin/sh` script on macOS and Linux
/// and a batch file on Windows.
fn program_file(script: &str) -> PathBuf {
    let folder = testing::folder("program");
    let bundle = folder.join("Ruta.app/Contents/MacOS");
    std::fs::create_dir_all(&bundle).unwrap();
    // macOS has syspolicyd assess each new program file in an app bundle before it runs,
    // which held the program at `_dyld_start` for minutes while other gates ran, and a link
    // in the bundle to a file outside it runs at once.
    #[cfg(unix)]
    let program = {
        let file = folder.join("ruta");
        std::fs::write(&file, script).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let program = bundle.join("ruta");
        std::os::unix::fs::symlink(&file, &program).unwrap();
        program
    };
    #[cfg(windows)]
    let program = {
        let program = bundle.join("ruta.cmd");
        std::fs::write(&program, script).unwrap();
        program
    };
    // On Linux a shell that another test thread forks while the file is open for writing
    // keeps it open until its exec, and running the program fails with "Text file busy"
    // until then. The output goes nowhere, because on macOS such a shell can also keep the
    // write end of an output pipe, and a read of the pipe would wait for that shell to end
    // (`docs/facts.md`, "macOS").
    wait_for("the program file can run", || {
        Command::new(&program)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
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

/// An output state whose events nothing reads.
fn output_state() -> OutputState {
    let (state, events) = OutputState::new(SIZE, SCROLLBACK);
    // The events matter to no test here, and the receiver would close the channel.
    std::mem::forget(events);
    state
}

/// Opens the test shell in a new folder through `connection`.
fn open(connection: &Connection) -> (ShellId, u32) {
    connection
        .open(
            testing::shell_start(sh(), &testing::folder("shell"), SIZE),
            &output_state(),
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
    let shell = crate::shell_program::Shell {
        program: "/no/such/shell".into(),
        args: vec![],
    };
    let error = connection()
        .open(
            testing::shell_start(shell, &testing::folder("missing"), SIZE),
            &output_state(),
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

/// The events that arrived so far.
#[cfg(unix)]
fn arrived(events: &mut UnboundedReceiver<FeedEvent>) -> Vec<FeedEvent> {
    std::iter::from_fn(|| events.try_recv().ok()).collect()
}

/// Opens `/bin/sh` in `folder` through a first connection to a shell host on `socket`, types
/// `command`, waits until the screen shows `shown`, and disconnects. The shell keeps running.
#[cfg(unix)]
fn type_and_disconnect(socket: &Path, folder: &Path, command: &[u8], shown: &str) -> ShellId {
    let first = Connection::connect(socket).unwrap();
    let state = output_state();
    let (shell, _) = first
        .open(testing::shell_start(sh(), folder, SIZE), &state)
        .unwrap();
    first.input(shell, command);
    wait_for("the first window shows the output", || {
        screen(&state.term().lock()).contains(shown)
    });
    shell
}

/// Attaches `shell` through a new connection to the shell host on `socket`, and returns the
/// connection, the terminal and the receiver of its events.
#[cfg(unix)]
fn attach(
    socket: &Path,
    shell: ShellId,
) -> (
    Arc<Connection>,
    Arc<FairMutex<Term<Listener>>>,
    UnboundedReceiver<FeedEvent>,
) {
    let connection = Connection::connect(socket).unwrap();
    let (state, events) = OutputState::new(SIZE, SCROLLBACK);
    assert!(connection.attach(shell, &state).unwrap());
    let term = Arc::clone(state.term());
    (connection, term, events)
}

/// The bells that arrived so far.
#[cfg(unix)]
fn bells(events: &mut UnboundedReceiver<FeedEvent>) -> usize {
    arrived(events)
        .into_iter()
        .filter(|event| matches!(event, FeedEvent::Terminal(Event::Bell)))
        .count()
}

/// Waits until the shell has made `file` in `folder`, and a moment more, in which the shell
/// host's thread takes the output that the shell wrote before.
#[cfg(unix)]
fn wait_for_file(folder: &Path, file: &str) {
    wait_for("the shell makes the file", || folder.join(file).exists());
    std::thread::sleep(std::time::Duration::from_millis(100));
}

#[test]
#[cfg(unix)]
fn a_connect_after_more_than_4_mib_of_output_shows_the_oldest_lines_of_the_scrollback() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("oldest");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf 'oldest-%s\\n' $((6*7)); sleep 0.5; head -c 5000000 /dev/zero; seq 1 100\r",
        "oldest-42",
    );
    // The shell host parses the 5 MB as it reads them, which under load takes longer than
    // any fixed wait, so each check attaches again.
    let mut text = String::new();
    wait_for("a connect shows the last line", || {
        let (_second, term, _) = attach(&socket, shell);
        text = scrollback_and_screen(&term.lock());
        text.contains("\n100")
    });
    assert!(text.contains("oldest-42"), "{text}");
}

#[test]
#[cfg(unix)]
fn the_shell_host_keeps_the_scrollback_size_that_the_open_asked_for() {
    use alacritty_terminal::grid::Dimensions;

    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("scrollback-size");
    let first = Connection::connect(&socket).unwrap();
    let (shell, _) = first
        .open(
            ShellStart {
                scrollback: 50,
                ..testing::shell_start(sh(), &folder, SIZE)
            },
            &output_state(),
        )
        .unwrap();
    first.input(shell, b"seq 1 200; touch done\r");
    wait_for_file(&folder, "done");
    drop(first);

    let (second, term, _) = attach(&socket, shell);
    let listed = second.list().unwrap().shells;
    assert_eq!(listed[0].scrollback, 50);
    // The window's output state has room for 10,000 lines, so only the shell host's size limits it.
    assert_eq!(term.lock().history_size(), 50);
}

#[test]
#[cfg(unix)]
fn a_connect_while_a_program_is_on_the_alternate_screen_shows_its_whole_screen() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("alternate");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf '\\033[?1049h\\033[2;1Htop-%s\\033[23;1Hbottom-%s' 42 42; sleep 0.5; head -c 5000000 /dev/zero; touch done\r",
        "top-42",
    );
    wait_for_file(&folder, "done");

    let (_second, term, _) = attach(&socket, shell);
    let term = term.lock();
    assert!(
        term.mode()
            .contains(alacritty_terminal::term::TermMode::ALT_SCREEN)
    );
    let text = screen(&term);
    assert!(
        text.contains("top-42") && text.contains("bottom-42"),
        "{text}"
    );
}

#[test]
#[cfg(unix)]
fn a_window_that_attaches_after_a_clear_of_the_scrollback_gets_no_cleared_line() {
    use alacritty_terminal::grid::Dimensions;

    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("cleared");
    let first = Connection::connect(&socket).unwrap();
    let state = output_state();
    let (shell, _) = first
        .open(testing::shell_start(sh(), &folder, SIZE), &state)
        .unwrap();
    // 100 lines on a screen of 24 put the first ones in the scrollback and the last ones
    // above the cursor's line.
    first.input(shell, b"seq 1001 1100; echo end-$((6*7))\r");
    // The shell host parses the output before it sends it to the window, so once the window
    // shows the last line, the shell host's terminal has every line.
    wait_for("the window shows the last line", || {
        screen(&state.term().lock()).contains("end-42")
    });
    first.clear_scrollback(shell);
    // The shell host handles a connection's messages in order, and the second connection's
    // in a thread of its own, so the clear is done once the list is answered.
    first.list().unwrap();
    drop(first);

    let (_second, term, _) = attach(&socket, shell);
    let term = term.lock();
    let text = scrollback_and_screen(&term);
    assert!(!text.contains("1010") && !text.contains("1095"), "{text}");
    assert_eq!(term.history_size(), 0);
}

#[test]
#[cfg(unix)]
fn a_bell_that_no_window_received_rings_once_at_the_next_connect() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("unreceived-bell");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf 'before-%s' $((6*7)); sleep 0.5; printf 'after-%s\\a' $((6*7)); touch done\r",
        "before-42",
    );
    wait_for_file(&folder, "done");

    let (second, term, mut events) = attach(&socket, shell);
    assert!(screen(&term.lock()).contains("after-42"));
    assert_eq!(bells(&mut events), 1);
    drop(second);
    let (_third, _, mut events) = attach(&socket, shell);
    assert_eq!(bells(&mut events), 0);
}

#[test]
#[cfg(unix)]
fn a_bell_that_a_window_received_rings_no_more_at_the_next_connect() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("received-bell");
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"printf 'rang-%s\\a' $((6*7))\r",
        "rang-42",
    );

    let (_second, term, mut events) = attach(&socket, shell);
    assert!(screen(&term.lock()).contains("rang-42"));
    assert_eq!(bells(&mut events), 0);
}

#[test]
#[cfg(unix)]
fn a_query_while_no_window_is_connected_gets_no_answer_and_one_while_a_window_is_gets_one() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let folder = testing::folder("queries");
    // With these settings `head` reads what comes within a second, and then ends.
    let shell = type_and_disconnect(
        &socket,
        &folder,
        b"stty -icanon -echo min 0 time 10; printf 'asking-%s' $((6*7)); sleep 0.5; printf '\\033[c'; head -c 64 > unanswered; touch asked\r",
        "asking-42",
    );
    wait_for_file(&folder, "asked");
    assert_eq!(std::fs::read(folder.join("unanswered")).unwrap(), b"");

    let (second, _, mut events) = attach(&socket, shell);
    assert!(
        arrived(&mut events)
            .iter()
            .all(|event| !matches!(event, FeedEvent::Terminal(Event::PtyWrite(_))))
    );
    // `head` now waits for the 5 bytes of the reply, because a loaded machine can take
    // longer than the second above to bring it back.
    second.input(
        shell,
        b"stty min 1 time 0; printf '\\033[c'; head -c 5 > answered; touch done\r",
    );
    let mut replies = Vec::new();
    wait_for("the window's output state answers the query", || {
        replies.extend(
            arrived(&mut events)
                .into_iter()
                .filter_map(|event| match event {
                    FeedEvent::Terminal(Event::PtyWrite(reply)) => Some(reply),
                    FeedEvent::Terminal(_) | FeedEvent::Notification(_) | FeedEvent::Reported => {
                        None
                    }
                }),
        );
        !replies.is_empty()
    });
    // The view writes the reply of the window's output state to the shell.
    second.input(shell, replies[0].as_bytes());
    wait_for_file(&folder, "done");
    assert_eq!(replies, ["\x1b[?6c"]);
    assert_eq!(std::fs::read(folder.join("answered")).unwrap(), b"\x1b[?6c");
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
    assert!(!connection().attach(ShellId(99), &output_state()).unwrap());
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
                    ToHost::Open { .. }
                    | ToHost::Input { .. }
                    | ToHost::Resize { .. }
                    | ToHost::End { .. }
                    | ToHost::EndAll
                    | ToHost::Attach { .. }
                    | ToHost::HandOver { .. }
                    | ToHost::Detach { .. }
                    | ToHost::ClaudeSession { .. }
                    | ToHost::ClearScrollback { .. } => {}
                }
            }
            if let [first, second] = lists[..] {
                let listed = ListedShell {
                    shell: ShellId(1),
                    pid: 1,
                    size: SIZE,
                    scrollback: SCROLLBACK,
                    program: crate::testing::sh(),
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
    let connection =
        Connection::connect_with_patience(&socket, Duration::from_millis(200)).unwrap();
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

/// The text of the scrollback and the screen of `term`, one line per row.
#[cfg(unix)]
fn scrollback_and_screen(term: &Term<Listener>) -> String {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line};
    let grid = term.grid();
    (grid.topmost_line().0..=grid.bottommost_line().0)
        .map(|line| {
            (0..grid.columns())
                .map(|column| grid[Line(line)][Column(column)].c)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text on the screen of `term`, one line per row.
pub(super) fn screen(term: &Term<Listener>) -> String {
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

/// The design's 5 seconds that a restart waits for the new program (`docs/design.md`,
/// Updates), read from the check that a restart runs, without waiting it out.
#[test]
fn a_restart_waits_5_seconds_for_the_new_program_to_print_its_version() {
    let check = VersionCheck::of(Path::new("/no/such/program"));
    assert_eq!(check.patience, Duration::from_secs(5));
}

#[test]
fn a_connection_of_the_app_waits_the_patience_for_the_hello_and_each_answer() {
    let socket = new_socket();
    serve_in_thread(&socket);
    let connection = Connection::connect(&socket).unwrap();
    assert_eq!(connection.patience, PATIENCE);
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

/// A shell that another thread starts while the check makes its pipe can hold the pipe open
/// after the program exits (`docs/facts.md`, "macOS"). Here the program's own `sleep` in the
/// background holds it.
#[cfg(unix)]
#[test]
fn a_program_whose_output_stays_open_speaks_its_version_within_the_patience() {
    let program = program_file(&format!(
        "#!/bin/sh\nprintf '{}\\n'\nsleep 30 &\nexit 0\n",
        protocol::VERSION
    ));
    let patience = Duration::from_millis(250);
    let start = Instant::now();
    let check = VersionCheck {
        program: &program,
        patience,
    };
    assert!(check.speaks_this_version());
    assert!(start.elapsed() < patience + Duration::from_secs(2));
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

mod terminal_files;
