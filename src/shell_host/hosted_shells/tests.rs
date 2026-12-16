//! Tests of the shell host's shells and windows, with no thread, socket or shell: each test
//! says what happened and reads what the shell host then does.

use std::path::Path;

use super::super::protocol::next_frame;
use super::*;
use crate::testing;

const HOST: HostId = HostId(7);

const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

const PID: u32 = 4242;

/// A shell host with no shell and no window, at a moment of the clock that the test moves.
fn shell_host() -> (HostedShells, Instant) {
    (HostedShells::new(HOST), Instant::now())
}

/// The start of a shell with `restored_text`.
fn start_with(restored_text: &[u8]) -> ShellStart {
    ShellStart {
        restored_text: restored_text.to_vec(),
        ..testing::shell_start(testing::sh(), Path::new("/work"), SIZE)
    }
}

/// Starts a shell for `window`, as the shell host does after the window's open.
fn open(shells: &mut HostedShells, window: WindowId) -> ShellId {
    let shell = HostedShell::started(&start_with(b""), PID);
    shells.started(window, RequestId(1), shell).0
}

/// What the shell host does after `shell` wrote `bytes` at `now`.
fn wrote(shells: &mut HostedShells, shell: ShellId, bytes: &[u8], now: Instant) -> AfterOutput {
    shells.output(shell, bytes, now).unwrap()
}

/// The window and the message of `frame`.
fn sent(frame: &WindowFrame) -> (WindowId, ToWindow) {
    let (body, length) = next_frame(&frame.frame).unwrap().unwrap();
    assert_eq!(length, frame.frame.len(), "one whole frame");
    (frame.window, ToWindow::decode(body).unwrap())
}

/// The windows and the messages that the shell host sends after `message` from `window`.
fn answers(
    shells: &mut HostedShells,
    window: WindowId,
    message: ToHost,
) -> Vec<(WindowId, ToWindow)> {
    match shells.message(window, message, Instant::now()) {
        AfterMessage::Send(frames) => frames.iter().map(sent).collect(),
        other @ (AfterMessage::Nothing
        | AfterMessage::Start { .. }
        | AfterMessage::Input { .. }
        | AfterMessage::Resize { .. }
        | AfterMessage::End { .. }
        | AfterMessage::WakeWriter) => panic!("the shell host sends no frame: {other:?}"),
    }
}

/// What `window` gets when it attaches `shell`: the state as text, whether a bell rang that no
/// window received, and the folder.
fn attach(
    shells: &mut HostedShells,
    window: WindowId,
    shell: ShellId,
) -> (String, bool, Option<PathBuf>) {
    let request = RequestId(9);
    let message = ToHost::Attach { request, shell };
    match &answers(shells, window, message)[..] {
        [
            (
                to,
                ToWindow::Replay {
                    request: answered,
                    shell: replayed,
                    bytes,
                    bell,
                    folder,
                },
            ),
        ] => {
            assert_eq!((*to, *answered, *replayed), (window, request, shell));
            let state = String::from_utf8_lossy(bytes).into_owned();
            (state, *bell, folder.clone())
        }
        other => panic!("one replay: {other:?}"),
    }
}

#[test]
fn output_while_no_window_is_connected_is_kept_and_counts_as_not_delivered() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let shell = open(&mut shells, first);
    shells.disconnect(first);

    let after = wrote(&mut shells, shell, b"kept-42\x07", now);
    assert_eq!((after.output, after.reported), (None, None));

    let second = shells.connect();
    let (state, bell, _) = attach(&mut shells, second, shell);
    assert!(state.contains("kept-42"), "{state}");
    assert!(bell, "the bell reached no window");
}

#[test]
fn a_bell_that_no_window_received_rings_once_at_the_next_attach() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let shell = open(&mut shells, first);
    shells.disconnect(first);
    wrote(&mut shells, shell, b"\x07", now);

    let second = shells.connect();
    assert!(attach(&mut shells, second, shell).1);
    shells.disconnect(second);
    let third = shells.connect();
    assert!(!attach(&mut shells, third, shell).1, "at a second attach");
}

#[test]
fn a_bell_that_a_window_received_rings_no_more_at_the_next_attach() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let shell = open(&mut shells, first);
    let after = wrote(&mut shells, shell, b"rang-42\x07", now);
    let (to, output) = sent(&after.output.unwrap());
    let bytes = b"rang-42\x07".to_vec();
    assert_eq!((to, output), (first, ToWindow::Output { shell, bytes }));
    shells.disconnect(first);

    let second = shells.connect();
    let (state, bell, _) = attach(&mut shells, second, shell);
    assert!(state.contains("rang-42"), "{state}");
    assert!(!bell);
}

#[test]
fn a_shell_that_started_answers_its_window_with_its_number_and_its_process() {
    let (mut shells, _) = shell_host();
    let window = shells.connect();
    let request = RequestId(3);
    let start = start_with(b"");
    let open = ToHost::Open {
        request,
        start: start.clone(),
    };
    let after = shells.message(window, open, Instant::now());
    assert_eq!(after, AfterMessage::Start { request, start });

    let opened = [5, 6].map(|pid| {
        let shell = HostedShell::started(&start_with(b""), pid);
        let (id, opened) = shells.started(window, request, shell);
        assert_eq!(
            sent(&opened),
            (
                window,
                ToWindow::Opened {
                    request,
                    shell: id,
                    pid
                }
            )
        );
        id
    });
    assert_ne!(opened[0], opened[1]);
}

#[test]
fn a_shells_output_goes_to_the_window_that_attached_it_last() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let second = shells.connect();
    let shell = open(&mut shells, first);
    attach(&mut shells, second, shell);

    let after = wrote(&mut shells, shell, b"later", now);
    assert_eq!(after.output.unwrap().window, second);
}

#[test]
fn a_window_that_attaches_a_shell_that_is_gone_is_told_so() {
    let (mut shells, _) = shell_host();
    let window = shells.connect();
    let request = RequestId(4);
    let shell = ShellId(99);
    assert_eq!(
        answers(&mut shells, window, ToHost::Attach { request, shell }),
        [(window, ToWindow::NotAttached { request })]
    );
}

/// The bytes with which a shell reports `folder` through shell integration.
fn report(folder: &str) -> Vec<u8> {
    format!("\x1b]7;file://studio{folder}\x07").into_bytes()
}

/// The folder in `frame`, and the window that the shell host sends it to.
fn folder_sent(frame: Option<&WindowFrame>) -> Option<(WindowId, PathBuf)> {
    frame.map(|frame| match sent(frame) {
        (window, ToWindow::Folder { folder, .. }) => (window, folder),
        other => panic!("a folder: {other:?}"),
    })
}

/// The rule of commit 9dd5081: a shell with integration reports its folder at each prompt,
/// and resolving its links reads the disk, so only a report that the shell wrote differently
/// from its last one is resolved and sent.
#[test]
fn a_reported_folder_is_sent_when_the_report_changed_and_not_again_for_the_same_report() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let mut resolved = Vec::new();
    let mut reports = |shells: &mut HostedShells, folder: &str| {
        let written = wrote(shells, shell, &report(folder), now).reported?;
        resolved.push(written.clone());
        // `/link` is a link to `/work/a`.
        let folder = if written == Path::new("/link") {
            PathBuf::from("/work/a")
        } else {
            written
        };
        folder_sent(shells.folder_resolved(shell, folder).as_ref())
    };

    let sent_to_window = |folder: &str| Some((window, PathBuf::from(folder)));
    assert_eq!(reports(&mut shells, "/work/a"), sent_to_window("/work/a"));
    assert_eq!(reports(&mut shells, "/work/a"), None, "the same report");
    assert_eq!(reports(&mut shells, "/work/b"), sent_to_window("/work/b"));
    assert_eq!(reports(&mut shells, "/link"), sent_to_window("/work/a"));
    assert_eq!(reports(&mut shells, "/link"), None, "the same report");
    assert_eq!(
        reports(&mut shells, "/work/a"),
        None,
        "another report of the same folder"
    );
    assert_eq!(
        resolved,
        ["/work/a", "/work/b", "/link", "/work/a"].map(PathBuf::from),
        "only a report that changed is resolved"
    );
    assert_eq!(wrote(&mut shells, shell, b"no report", now).reported, None);
}

#[test]
fn a_folder_that_no_window_received_comes_with_the_state_at_the_next_attach() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let shell = open(&mut shells, first);
    shells.disconnect(first);
    let written = wrote(&mut shells, shell, &report("/work/a"), now).reported;
    let folder = shells.folder_resolved(shell, written.unwrap());
    assert_eq!(folder, None, "no window is connected");

    let second = shells.connect();
    let (_, _, folder) = attach(&mut shells, second, shell);
    assert_eq!(folder, Some(PathBuf::from("/work/a")));
    let after = wrote(&mut shells, shell, &report("/work/a"), now);
    assert_eq!(after.reported, None, "the state held the folder");
}

/// The shell host resolves a reported folder without the lock that the shells are under, so a
/// window can end the shell in the meantime.
#[test]
fn a_shell_that_ended_while_its_folder_was_resolved_gets_no_folder_and_stays_gone() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let kept = open(&mut shells, window);
    let reported = wrote(&mut shells, shell, &report("/work/a"), now).reported;
    let after = shells.message(window, ToHost::End { shell }, now);
    assert_eq!(after, ends(&[shell], &[file_of(shell)]));

    assert_eq!(shells.folder_resolved(shell, reported.unwrap()), None);
    assert_eq!(listed(&mut shells, window), [kept]);
    let (_, _, folder) = attach(&mut shells, window, kept);
    assert_eq!(folder, None, "the folder of another shell");
}

/// As above, with a window that attaches the shell in the meantime. It gets the folder that
/// the shell host knew with the state, and the resolved one after it.
#[test]
fn a_window_that_attached_a_shell_while_its_folder_was_resolved_gets_the_folder() {
    let (mut shells, now) = shell_host();
    let first = shells.connect();
    let shell = open(&mut shells, first);
    let before = wrote(&mut shells, shell, &report("/work/a"), now).reported;
    let _ = shells.folder_resolved(shell, before.unwrap());
    let bytes = [b"read-42".to_vec(), report("/work/b")].concat();
    let reported = wrote(&mut shells, shell, &bytes, now).reported;

    let second = shells.connect();
    let (state, _, folder) = attach(&mut shells, second, shell);
    assert!(state.contains("read-42"), "{state}");
    assert_eq!(folder, Some(PathBuf::from("/work/a")));

    let frame = shells.folder_resolved(shell, reported.unwrap());
    let sent_folder = folder_sent(frame.as_ref());
    assert_eq!(sent_folder, Some((second, PathBuf::from("/work/b"))));
}

#[test]
fn a_detach_by_a_window_that_doesnt_own_the_shell_changes_nothing() {
    let (mut shells, now) = shell_host();
    let owner = shells.connect();
    let other = shells.connect();
    let shell = open(&mut shells, owner);

    let after = shells.message(other, ToHost::Detach { shell }, now);
    assert_eq!(after, AfterMessage::Nothing);
    let after = wrote(&mut shells, shell, b"still-owned", now);
    assert_eq!(after.output.unwrap().window, owner);
}

#[test]
fn a_detach_by_the_window_that_owns_the_shell_keeps_its_later_output_from_every_window() {
    let (mut shells, now) = shell_host();
    let owner = shells.connect();
    let shell = open(&mut shells, owner);

    let after = shells.message(owner, ToHost::Detach { shell }, now);
    assert_eq!(after, AfterMessage::Nothing);
    assert_eq!(wrote(&mut shells, shell, b"kept-42\x07", now).output, None);
    let (state, bell, _) = attach(&mut shells, owner, shell);
    assert!(state.contains("kept-42") && bell, "{state}");
}

/// The numbers of the shells that the shell host lists for `window`.
fn listed(shells: &mut HostedShells, window: WindowId) -> Vec<ShellId> {
    let request = RequestId(2);
    match &answers(shells, window, ToHost::List { request })[..] {
        [(_, ToWindow::Shells { running, .. })] => {
            running.shells.iter().map(|listed| listed.shell).collect()
        }
        other => panic!("one list: {other:?}"),
    }
}

#[test]
fn a_window_that_goes_away_leaves_its_shells_running_without_an_owner() {
    let (mut shells, now) = shell_host();
    let leaving = shells.connect();
    let staying = shells.connect();
    let left = open(&mut shells, leaving);
    let kept = open(&mut shells, staying);
    shells.disconnect(leaving);

    assert_eq!(listed(&mut shells, staying), [left, kept]);
    assert_eq!(wrote(&mut shells, left, b"alone", now).output, None);
    let after = wrote(&mut shells, kept, b"owned", now);
    assert_eq!(after.output.unwrap().window, staying);
    let ended = shells.exited(left).ended;
    assert_eq!(ended, None, "no window hears of its end");
}

const QUIET: Duration = Duration::from_secs(5);

/// A moment less than `QUIET`.
const ALMOST_QUIET: Duration = Duration::from_millis(4999);

/// What `ALMOST_QUIET` lacks.
const MOMENT: Duration = Duration::from_millis(1);

/// The names and the texts of the files that the shell host writes at `occasion`.
fn written(shells: &mut HostedShells, occasion: Occasion) -> Vec<(String, String)> {
    shells
        .take_due_files(occasion, QUIET, SystemTime::UNIX_EPOCH)
        .into_iter()
        .map(|(name, file)| (name, String::from_utf8_lossy(&file.text).into_owned()))
        .collect()
}

/// The name of the terminal file of `shell`.
fn file_of(shell: ShellId) -> String {
    terminal_file::file_name(HOST, shell)
}

/// What the shell host does after a window ended `shells`, when the terminal files `files` go
/// with them.
fn ends(shells: &[ShellId], files: &[String]) -> AfterMessage {
    AfterMessage::End {
        shells: shells.to_vec(),
        files: files.to_vec(),
    }
}

#[test]
fn a_terminal_file_is_due_after_the_quiet_time_and_not_before() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    assert_eq!(shells.next_write(start, QUIET), NextWrite::WhenWoken);

    let after = wrote(&mut shells, shell, b"marker-42", start);
    assert!(after.wakes_writer, "the writer waited for an output");
    let early = start + ALMOST_QUIET;
    assert_eq!(shells.next_write(early, QUIET), NextWrite::After(MOMENT));
    assert_eq!(written(&mut shells, Occasion::At(early)), []);

    let due = start + QUIET;
    assert_eq!(shells.next_write(due, QUIET), NextWrite::Now);
    let files = written(&mut shells, Occasion::At(due));
    let [(name, text)] = &files[..] else {
        panic!("one file: {files:?}");
    };
    assert_eq!(*name, file_of(shell));
    assert!(text.contains("marker-42"), "{text}");

    assert_eq!(shells.next_write(due, QUIET), NextWrite::WhenWoken);
    assert_eq!(written(&mut shells, Occasion::At(due + QUIET)), []);
}

#[test]
fn output_that_keeps_arriving_moves_the_write_and_wakes_the_writer_only_once() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    assert!(wrote(&mut shells, shell, b"first", start).wakes_writer);
    let later = start + ALMOST_QUIET;
    assert!(!wrote(&mut shells, shell, b"second", later).wakes_writer);

    assert_eq!(
        shells.next_write(start + QUIET, QUIET),
        NextWrite::After(ALMOST_QUIET)
    );
    assert_eq!(shells.next_write(later + QUIET, QUIET), NextWrite::Now);
}

#[test]
fn a_new_shells_file_waits_for_its_first_output_and_then_holds_the_restored_text() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = HostedShell::started(&start_with(b"restored-42\r\n"), PID);
    let (shell, _) = shells.started(window, RequestId(1), shell);
    assert_eq!(
        shells.next_write(start + QUIET, QUIET),
        NextWrite::WhenWoken
    );

    wrote(&mut shells, shell, b"$ ", start);
    let files = written(&mut shells, Occasion::At(start + QUIET));
    assert!(files[0].1.contains("restored-42"), "{files:?}");
    // The window parsed the restored text itself, so the shell host sent it to none.
    assert!(!attach(&mut shells, window, shell).1);
}

#[test]
fn the_end_of_the_session_writes_every_terminal_also_one_whose_file_had_all_its_output() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let quiet = open(&mut shells, window);
    let busy = open(&mut shells, window);
    wrote(&mut shells, busy, b"busy-42", start);

    let files = written(&mut shells, Occasion::SessionEnds);
    let names: Vec<&String> = files.iter().map(|(name, _)| name).collect();
    assert_eq!(names, [&file_of(quiet), &file_of(busy)]);
    assert!(files[1].1.contains("busy-42"), "{files:?}");
    assert_eq!(
        shells.next_write(start + QUIET, QUIET),
        NextWrite::WhenWoken
    );
}

/// The Claude Code session in each file that the shell host writes at `now`.
fn sessions_written(shells: &mut HostedShells, now: Instant) -> Vec<Option<SessionId>> {
    let files = shells.take_due_files(Occasion::At(now), QUIET, SystemTime::UNIX_EPOCH);
    files
        .into_iter()
        .map(|(_, file)| file.claude_session)
        .collect()
}

#[test]
fn a_claude_code_session_that_changed_makes_the_file_due_and_one_that_stayed_doesnt() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let session = SessionId::new("83dbcdc2-77e6-4905-acf2-3eb2563223cd");
    let named = ToHost::ClaudeSession {
        shell,
        session: session.clone(),
    };

    let after = shells.message(window, named.clone(), start);
    assert_eq!(after, AfterMessage::WakeWriter);
    assert_eq!(sessions_written(&mut shells, start + QUIET), [session]);

    let again = shells.message(window, named, start + QUIET);
    assert_eq!(again, AfterMessage::Nothing, "the same session");
    assert_eq!(sessions_written(&mut shells, start + QUIET * 2), []);

    let ended = ToHost::ClaudeSession {
        shell,
        session: None,
    };
    let after = shells.message(window, ended, start + QUIET * 2);
    assert_eq!(after, AfterMessage::WakeWriter);
    assert_eq!(sessions_written(&mut shells, start + QUIET * 3), [None]);
}

#[test]
fn a_change_to_a_file_that_output_made_due_keeps_the_time_of_the_output() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    wrote(&mut shells, shell, b"marker-42", start);

    let later = start + ALMOST_QUIET;
    let clear = ToHost::ClearScrollback { shell };
    let after = shells.message(window, clear, later);
    assert_eq!(after, AfterMessage::Nothing, "the writer waits already");
    assert_eq!(shells.next_write(start + QUIET, QUIET), NextWrite::Now);
}

#[test]
fn clearing_the_scrollback_makes_the_file_due_without_the_cleared_lines() {
    let (mut shells, start) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    wrote(&mut shells, shell, b"marker-42\r\n$ ", start);
    let files = written(&mut shells, Occasion::At(start + QUIET));
    assert!(files[0].1.contains("marker-42"), "{files:?}");

    let clear = ToHost::ClearScrollback { shell };
    let after = shells.message(window, clear, start + QUIET);
    assert_eq!(after, AfterMessage::WakeWriter);
    let files = written(&mut shells, Occasion::At(start + QUIET * 2));
    assert!(!files[0].1.contains("marker-42"), "{files:?}");
    assert!(!attach(&mut shells, window, shell).0.contains("marker-42"));

    let gone = ToHost::ClearScrollback { shell: ShellId(99) };
    assert_eq!(shells.message(window, gone, start), AfterMessage::Nothing);
}

#[test]
fn the_shell_host_is_done_when_the_last_shell_ended_and_no_window_is_connected() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let first = open(&mut shells, window);
    let second = open(&mut shells, window);
    assert!(!shells.end_when_idle(), "with a window and two shells");

    shells.disconnect(window);
    assert!(!shells.end_when_idle(), "with two shells");
    let _ = shells.exited(first);
    assert!(!shells.end_when_idle(), "with one shell");
    assert!(!shells.is_done());
    assert_ne!(shells.next_write(now, QUIET), NextWrite::Never);

    let _ = shells.exited(second);
    assert!(shells.end_when_idle());
    assert!(shells.is_done());
    assert_eq!(shells.next_write(now, QUIET), NextWrite::Never);
}

#[test]
fn the_shell_host_is_not_done_while_a_window_is_connected_to_no_shell() {
    let (mut shells, _) = shell_host();
    assert!(!shells.is_done(), "before the first window");
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let _ = shells.exited(shell);
    assert!(!shells.end_when_idle());

    shells.disconnect(window);
    assert!(shells.end_when_idle());
}

#[test]
fn a_shell_that_exits_tells_its_window_and_takes_its_file_with_it() {
    let (mut shells, _) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);

    let after = shells.exited(shell);
    let ended = after.ended.as_ref().map(sent);
    assert_eq!(ended, Some((window, ToWindow::Ended { shell })));
    assert_eq!(shells.file_to_remove(&after.exited), Some(file_of(shell)));
    assert_eq!(listed(&mut shells, window), []);
    assert_eq!(shells.output(shell, b"late", Instant::now()), None);
    assert_eq!(shells.end_sync(shell), None);
}

#[test]
fn a_shell_that_ends_after_the_session_ended_keeps_its_file_until_the_session_goes_on() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let exiting = open(&mut shells, window);
    let ended = open(&mut shells, window);
    let later = open(&mut shells, window);
    shells.session_ends();

    let exited = shells.exited(exiting).exited;
    assert_eq!(shells.file_to_remove(&exited), None);
    let after = shells.message(window, ToHost::End { shell: ended }, now);
    assert_eq!(after, ends(&[ended], &[]));

    shells.session_goes_on();
    let exited = shells.exited(later).exited;
    assert_eq!(shells.file_to_remove(&exited), Some(file_of(later)));
}

#[test]
fn a_window_that_ends_a_shell_hangs_it_up_and_removes_its_file_and_no_window_hears_of_it() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let ended = open(&mut shells, window);
    let kept = open(&mut shells, window);

    let after = shells.message(window, ToHost::End { shell: ended }, now);
    assert_eq!(after, ends(&[ended], &[file_of(ended)]));
    assert_eq!(listed(&mut shells, window), [kept]);
}

#[test]
fn ending_every_shell_hangs_up_each_one_and_removes_each_file() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let first = open(&mut shells, window);
    let second = open(&mut shells, window);

    let after = shells.message(window, ToHost::EndAll, now);
    let files = [file_of(first), file_of(second)];
    assert_eq!(after, ends(&[first, second], &files));
    assert_eq!(listed(&mut shells, window), []);
    assert!(!shells.end_when_idle(), "the window is connected");
}

#[test]
fn input_and_a_resize_reach_the_pty_of_a_shell_that_runs_and_of_no_other() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let gone = ShellId(99);
    let size = Size {
        columns: 100,
        ..SIZE
    };
    let bytes = b"ls\r".to_vec();

    let input = ToHost::Input {
        shell,
        bytes: bytes.clone(),
    };
    let after = shells.message(window, input, now);
    assert_eq!(after, AfterMessage::Input { shell, bytes });
    let after = shells.message(window, ToHost::Resize { shell, size }, now);
    assert_eq!(after, AfterMessage::Resize { shell, size });

    let input = ToHost::Input {
        shell: gone,
        bytes: b"ls\r".to_vec(),
    };
    assert_eq!(shells.message(window, input, now), AfterMessage::Nothing);
    let resize = ToHost::Resize { shell: gone, size };
    assert_eq!(shells.message(window, resize, now), AfterMessage::Nothing);
}

#[test]
fn the_hello_counts_the_shells_and_the_list_has_each_with_its_process_and_its_size() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let first = open(&mut shells, window);
    let second = open(&mut shells, window);
    let size = Size {
        columns: 100,
        ..SIZE
    };
    let resize = ToHost::Resize {
        shell: second,
        size,
    };
    let _ = shells.message(window, resize, now);

    let hello = ToHost::Hello { version: VERSION };
    let counted = ToWindow::Hello {
        version: VERSION,
        shells: 2,
    };
    assert_eq!(answers(&mut shells, window, hello), [(window, counted)]);

    let request = RequestId(6);
    let start = start_with(b"");
    let listed = |shell, size| ListedShell {
        shell,
        pid: PID,
        size,
        scrollback: start.scrollback,
        program: start.shell.clone(),
    };
    let running = RunningShells {
        host: HOST,
        shells: vec![listed(first, SIZE), listed(second, size)],
    };
    assert_eq!(
        answers(&mut shells, window, ToHost::List { request }),
        [(window, ToWindow::Shells { request, running })]
    );
}

#[test]
fn a_second_launch_hands_over_to_another_window_that_is_connected() {
    let (mut shells, _) = shell_host();
    let launch = shells.connect();
    let request = RequestId(8);
    assert_eq!(
        answers(&mut shells, launch, ToHost::HandOver { request }),
        [(
            launch,
            ToWindow::HandedOver {
                request,
                handed: false
            }
        )],
        "with no other window"
    );

    let other = shells.connect();
    assert_eq!(
        answers(&mut shells, launch, ToHost::HandOver { request }),
        [
            (other, ToWindow::OpenWindow),
            (
                launch,
                ToWindow::HandedOver {
                    request,
                    handed: true
                }
            )
        ]
    );
}

#[test]
fn a_synchronized_update_names_its_deadline_until_it_ends() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    assert_eq!(wrote(&mut shells, shell, b"plain", now).deadline, None);

    let after = wrote(&mut shells, shell, b"\x1b[?2026hheld", now);
    assert!(after.deadline.is_some());
    assert_eq!(shells.end_sync(shell), None, "the update ended");
}

/// The write at the signal of a logout skips a shell that is gone, so a removal that the shell
/// host asks for after the signal would take the last text that a launch could restore.
#[test]
fn an_exit_before_the_session_ends_and_the_removal_asked_after_it_keeps_the_file() {
    let (mut shells, _) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let exited = shells.exited(shell).exited;

    shells.session_ends();
    assert_eq!(shells.file_to_remove(&exited), None);
}

/// Resolving the links of a folder reads the disk, which a network mount that stalls holds
/// up, so the shell host has the output of the read for the window before it resolves
/// anything, and hears of the resolved folder in a second step.
#[test]
fn the_output_of_a_read_is_ready_for_its_window_before_the_reported_folder_is_resolved() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let bytes = [report("/link"), b"$ ".to_vec()].concat();

    let after = wrote(&mut shells, shell, &bytes, now);
    let output = after.output.as_ref().map(sent);
    assert_eq!(output, Some((window, ToWindow::Output { shell, bytes })));
    assert_eq!(after.reported, Some(PathBuf::from("/link")));

    let folder = PathBuf::from("/work/a");
    let frame = shells.folder_resolved(shell, folder.clone());
    let sent_folder = frame.as_ref().map(sent);
    assert_eq!(
        sent_folder,
        Some((window, ToWindow::Folder { shell, folder }))
    );
    let gone = shells.folder_resolved(ShellId(99), PathBuf::from("/work/b"));
    assert_eq!(gone, None, "for a shell that is gone");
}

/// The user closed the terminal, so its text is not for the next launch, and the signal of a
/// logout that comes before the shell host gets to the removal doesn't keep the file.
#[test]
fn a_window_ends_a_shell_then_the_session_ends_and_the_file_still_goes() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let shell = open(&mut shells, window);
    let after = shells.message(window, ToHost::End { shell }, now);

    shells.session_ends();
    assert_eq!(after, ends(&[shell], &[file_of(shell)]));
}

#[test]
fn a_window_ends_every_shell_then_the_session_ends_and_each_file_still_goes() {
    let (mut shells, now) = shell_host();
    let window = shells.connect();
    let first = open(&mut shells, window);
    let second = open(&mut shells, window);
    let after = shells.message(window, ToHost::EndAll, now);

    shells.session_ends();
    let files = [file_of(first), file_of(second)];
    assert_eq!(after, ends(&[first, second], &files));
}
