//! The tests of the process probe's rules on Windows, over a snapshot of processes.

use super::*;

/// The shell's start in the tests, in the system's ticks.
const SHELL_STARTED: u64 = 1_000;

fn child(name: &str, started: Option<u64>) -> Child {
    Child {
        threads: 1,
        started,
        name: name.into(),
    }
}

#[test]
fn a_shell_without_children_has_no_command() {
    assert_eq!(newest_live_child::<Child>(Some(SHELL_STARTED), &[]), None);
}

#[test]
fn the_newest_child_is_the_command() {
    let children = [
        child("notepad.exe", Some(1_200)),
        child("PING.EXE", Some(1_500)),
        child("git.exe", Some(1_100)),
    ];
    assert_eq!(
        newest_live_child(Some(SHELL_STARTED), &children),
        Some(&children[1])
    );
}

#[test]
fn a_child_that_has_exited_no_longer_counts() {
    let exited = Child {
        threads: 0,
        ..child("PING.EXE", Some(1_500))
    };
    let children = [child("notepad.exe", Some(1_200)), exited];
    assert_eq!(
        newest_live_child(Some(SHELL_STARTED), &children),
        Some(&children[0])
    );
}

#[test]
fn a_process_that_started_before_the_shell_belonged_to_an_earlier_process_with_its_pid() {
    let children = [child("orphan.exe", Some(900))];
    assert_eq!(newest_live_child(Some(SHELL_STARTED), &children), None);
}

#[test]
fn a_child_whose_start_the_system_wont_tell_still_counts() {
    let children = [child("elevated.exe", None)];
    assert_eq!(
        newest_live_child(Some(SHELL_STARTED), &children),
        Some(&children[0])
    );
}

#[test]
fn every_live_child_counts_when_the_shells_start_is_unknown() {
    let children = [child("PING.EXE", Some(900))];
    assert_eq!(newest_live_child(None, &children), Some(&children[0]));
}

#[test]
fn the_newest_child_of_each_of_several_shells_comes_from_one_list_of_processes() {
    let process = |pid, parent, name, started| Process {
        pid,
        parent,
        child: child(name, Some(started)),
    };
    let processes = [
        process(4, 0, "System", 10),
        process(20, 10, "git.exe", 1_100),
        process(21, 10, "PING.EXE", 1_500),
        process(30, 4, "smss.exe", 20),
        process(31, 12, "vim.exe", 2_200),
        process(32, 21, "conhost.exe", 1_600),
    ];
    let shells = [
        ShellProcess {
            pid: 10,
            started: Some(SHELL_STARTED),
        },
        ShellProcess {
            pid: 11,
            started: Some(SHELL_STARTED),
        },
        ShellProcess {
            pid: 12,
            started: Some(2_000),
        },
    ];
    assert_eq!(
        newest_live_children(&shells, &processes),
        vec![Some(&processes[2]), None, Some(&processes[4])]
    );
}

/// A shell of the tests with process id `pid`, which reported `folder`.
fn probed(pid: u32, folder: &str) -> ProbedShell {
    ProbedShell {
        pid,
        told_folder: Some(folder.into()),
    }
}

#[test]
fn each_shell_answers_with_its_newest_child_without_exe_and_its_told_folder() {
    let process = |pid, parent, name: &str| Process {
        pid,
        parent,
        child: child(name, Some(1_000 + u64::from(pid))),
    };
    let processes = [
        process(20, 10, "git.exe"),
        process(21, 10, "PING.EXE"),
        process(31, 99, "vim.exe"),
    ];
    let shells = [probed(10, "C:\\Users\\jan"), probed(11, "D:\\work")];
    let ping = Answer {
        foreground: Some(Foreground {
            name: "PING".into(),
            pid: 21,
            program: None,
        }),
        folder: Some("C:\\Users\\jan".into()),
    };
    let idle = Answer {
        foreground: None,
        folder: Some("D:\\work".into()),
    };
    assert_eq!(
        answers(&shells, Some(&processes), |_| Some(SHELL_STARTED)),
        vec![ping, idle]
    );
}

#[test]
fn without_a_snapshot_every_shell_is_idle_in_its_told_folder() {
    let answered = answers(&[probed(10, "C:\\Users\\jan")], None, |_| None);
    assert_eq!(answered[0].foreground, None);
    assert_eq!(answered[0].folder, Some("C:\\Users\\jan".into()));
}
