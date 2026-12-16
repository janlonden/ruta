//! Tests of what restored terminals start with, and of which terminal files in a scratch
//! folder a launch reads and removes.

use std::path::Path;

use super::*;
use crate::claude_session::SessionId;
use crate::grid::tests::rect;
use crate::grid::{GridSize, TerminalId};
use crate::saved::tests::{hosted, listed, saved_with, terminal};
use crate::saved::{Saved, SavedTerminal};
use crate::shell_host::tests::write_terminal_file;
use crate::shell_host::{HostId, file_name, read_terminal_files, remove_left_over_files};
use crate::testing;

/// The shell host that numbered the saved shells.
const OLD_HOST: HostId = HostId(1);

/// The shell host that a launch after a logout or a reboot finds.
const NEW_HOST: HostId = HostId(2);

/// One saved window with `terminals` on its grid, whose shells `OLD_HOST` numbered.
fn saved(terminals: Vec<SavedTerminal>) -> Saved {
    Saved {
        windows: vec![saved_with(terminals, vec![])],
        shell_host: Some(OLD_HOST),
        ..Saved::default()
    }
}

/// The windows that a launch opens for `saved` when the shell host lists `running`.
fn restored(saved: &Saved, running: &RunningShells) -> Vec<RestoredWindow> {
    saved.restore(
        GridSize::new(24, 12).unwrap(),
        Path::new("/home"),
        |_| true,
        Some(running),
    )
}

/// The start of each terminal of `windows`.
fn starts(windows: Vec<RestoredWindow<ReadyStart>>) -> Vec<ReadyStart> {
    windows
        .into_iter()
        .flat_map(|window| window.restored.terminals)
        .map(|terminal| terminal.start)
        .collect()
}

/// The restored text above a new shell, or `None` for a running shell.
fn restored_text(start: &ReadyStart) -> Option<String> {
    match start {
        ReadyStart::Running(_) => None,
        ReadyStart::New(restored) => {
            Some(String::from_utf8_lossy(&restored.restored_text).into_owned())
        }
    }
}

#[test]
fn a_launch_after_a_restart_reads_the_files_of_its_terminals_and_removes_the_left_over_ones() {
    let terminals = testing::folder("ready-restart");
    let session = SessionId::new("83dbcdc2-77e6-4905-acf2-3eb2563223cd").unwrap();
    let write = |host, shell, text: &str, session| {
        write_terminal_file(&terminals, host, ShellId(shell), text.as_bytes(), session);
    };
    write(OLD_HOST, 1, "first text", Some(session.clone()));
    write(OLD_HOST, 3, "text of no saved window", None);
    write(NEW_HOST, 1, "text of the new shell host", None);
    let partial = format!("{}.partial", file_name(OLD_HOST, ShellId(3)));
    std::fs::write(terminals.join(&partial), "cut off").unwrap();
    // The file of shell 2 is missing, and the last terminal has no recorded shell.
    let saved = saved(vec![
        hosted(rect(0, 0, 8, 12), 1),
        hosted(rect(8, 0, 8, 12), 2),
        terminal(rect(16, 0, 8, 12), "/", None),
    ]);
    let running = RunningShells {
        host: NEW_HOST,
        shells: vec![],
    };

    let windows = restored(&saved, &running);
    let names = files_to_read(&windows);
    assert_eq!(
        names,
        vec![
            file_name(OLD_HOST, ShellId(1)),
            file_name(OLD_HOST, ShellId(2))
        ]
    );
    let files = read_terminal_files(&terminals, names);
    let starts = starts(ready(windows, Some(&running), files));
    let ReadyStart::New(first) = &starts[0] else {
        panic!("{:?}", starts[0]);
    };
    assert_eq!(first.claude_session, Some(session));
    let first = restored_text(&starts[0]).unwrap();
    assert!(first.starts_with("first text"), "{first}");
    assert!(first.contains("Restored from "), "{first}");
    let empty = ReadyStart::New(RestoredShell::default());
    assert_eq!(starts[1..], [empty.clone(), empty]);

    remove_left_over_files(&terminals, &saved.terminal_files(), running.host);
    let mut kept: Vec<String> = std::fs::read_dir(&terminals)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        vec![
            file_name(OLD_HOST, ShellId(1)),
            file_name(NEW_HOST, ShellId(1))
        ]
    );
}

#[test]
fn a_launch_on_the_shell_host_of_the_saved_windows_shows_the_listed_shells_and_reads_no_file() {
    let saved = saved(vec![
        hosted(rect(0, 0, 12, 12), 1),
        terminal(rect(12, 0, 12, 12), "/", None),
    ]);
    let running = RunningShells {
        host: OLD_HOST,
        shells: vec![listed(4), listed(1)],
    };

    let windows = restored(&saved, &running);
    assert_eq!(files_to_read(&windows), Vec::<String>::new());
    assert_eq!(
        starts(ready(windows, Some(&running), HashMap::new())),
        vec![
            ReadyStart::Running(listed(1)),
            ReadyStart::New(RestoredShell::default()),
            ReadyStart::Running(listed(4)),
        ]
    );
}

#[test]
fn a_terminal_whose_shell_the_list_lacks_is_gone_and_its_neighbour_grows() {
    let saved = saved(vec![
        hosted(rect(0, 0, 12, 12), 1),
        hosted(rect(12, 0, 12, 12), 2),
    ]);
    let list = |shells| RunningShells {
        host: OLD_HOST,
        shells,
    };
    let windows = restored(&saved, &list(vec![listed(1), listed(2)]));
    let ready = ready(windows, Some(&list(vec![listed(2)])), HashMap::new());
    assert_eq!(
        ready[0]
            .restored
            .arrangement
            .grid()
            .terminals()
            .collect::<Vec<_>>(),
        vec![(TerminalId(2), rect(0, 0, 24, 12))]
    );
    assert_eq!(starts(ready), vec![ReadyStart::Running(listed(2))]);
}
