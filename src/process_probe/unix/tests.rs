//! The tests of the process probe's rules on macOS and Linux, over a snapshot of processes.

use std::path::{Path, PathBuf};

use super::*;
use crate::process_probe::Foreground;

/// A process in the snapshot.
struct Process {
    pid: u32,
    group: u32,
    name: &'static str,
    folder: &'static str,
    /// The process group in the foreground of its terminal.
    terminal_group: u32,
}

/// The processes of a test, as the system would tell of them.
struct Snapshot(Vec<Process>);

impl Snapshot {
    fn process(&self, pid: u32) -> Option<&Process> {
        self.0.iter().find(|process| process.pid == pid)
    }
}

impl Processes for Snapshot {
    fn foreground_group(&self, pid: u32) -> Option<u32> {
        Some(self.process(pid)?.terminal_group)
    }

    fn group_command_name(&self, group: u32) -> Option<String> {
        let member = self
            .process(group)
            .or_else(|| self.0.iter().find(|process| process.group == group))?;
        Some(member.name.to_owned())
    }

    fn program_path(&self, pid: u32) -> Option<PathBuf> {
        Some(Path::new("/usr/bin").join(self.process(pid)?.name))
    }

    fn working_directory(&self, pid: u32) -> Option<PathBuf> {
        Some(self.process(pid)?.folder.into())
    }
}

/// The shell of the tests, with process id 10, which started in `/start`.
fn shell() -> ProbedShell {
    ProbedShell {
        pid: 10,
        told_folder: Some("/start".into()),
    }
}

/// The shell of `shell()` in `/home/jan`, whose terminal has `terminal_group` in its
/// foreground.
fn shell_process(terminal_group: u32) -> Process {
    Process {
        pid: 10,
        group: 10,
        name: "zsh",
        folder: "/home/jan",
        terminal_group,
    }
}

#[test]
fn a_shell_whose_own_process_group_is_in_the_foreground_is_idle_in_its_folder() {
    let snapshot = Snapshot(vec![shell_process(10)]);
    assert_eq!(
        answer(&snapshot, &shell()),
        Answer {
            foreground: None,
            folder: Some("/home/jan".into()),
        }
    );
}

#[test]
fn another_process_group_in_the_foreground_is_the_command_with_its_program_and_folder() {
    let make = Process {
        pid: 20,
        group: 20,
        name: "make",
        folder: "/home/jan/ruta",
        terminal_group: 20,
    };
    let snapshot = Snapshot(vec![shell_process(20), make]);
    let probed = answer(&snapshot, &shell());
    assert_eq!(
        probed,
        Answer {
            foreground: Some(Foreground {
                name: "make".into(),
                pid: 20,
                program: Some("/usr/bin/make".into()),
            }),
            folder: Some("/home/jan/ruta".into()),
        }
    );
    assert!(probed.is_running());
}

#[test]
fn a_command_whose_group_leader_exited_is_named_after_a_member_that_lives() {
    let tail = Process {
        pid: 21,
        group: 20,
        name: "sleep",
        folder: "/tmp",
        terminal_group: 20,
    };
    let snapshot = Snapshot(vec![shell_process(20), tail]);
    let foreground = answer(&snapshot, &shell()).foreground.unwrap();
    assert_eq!((foreground.name.as_str(), foreground.pid), ("sleep", 20));
}

#[test]
fn a_command_in_another_folder_than_the_shell_that_the_system_wont_tell_leaves_the_shells() {
    let sudo = Process {
        pid: 20,
        group: 20,
        name: "sudo",
        folder: "/root",
        terminal_group: 20,
    };
    let snapshot = Snapshot(vec![shell_process(20), sudo]);
    let hidden = Snapshot(vec![shell_process(20)]);
    assert_eq!(answer(&snapshot, &shell()).folder, Some("/root".into()));
    assert_eq!(answer(&hidden, &shell()).folder, Some("/home/jan".into()));
}

/// The callers show the home folder in place of a folder that the system doesn't tell, as
/// they did before the process probe.
#[test]
fn a_shell_that_is_gone_is_idle_in_no_folder() {
    assert_eq!(
        answer(&Snapshot(Vec::new()), &shell()),
        Answer {
            foreground: None,
            folder: None,
        }
    );
}

#[test]
fn the_folder_alone_is_the_folder_of_the_whole_answer() {
    let make = Process {
        pid: 20,
        group: 20,
        name: "make",
        folder: "/home/jan/ruta",
        terminal_group: 20,
    };
    let snapshots = [
        Snapshot(vec![shell_process(10)]),
        Snapshot(vec![shell_process(20), make]),
        Snapshot(Vec::new()),
    ];
    for snapshot in &snapshots {
        assert_eq!(
            folder(snapshot, &shell()),
            answer(snapshot, &shell()).folder
        );
    }
}

/// The question before a close asks whenever a command runs, so a command whose name the
/// system won't tell, such as one that just exited while its group still leads the terminal,
/// counts too.
#[test]
fn another_process_group_in_the_foreground_runs_a_command_even_when_its_name_is_unknown() {
    let snapshot = Snapshot(vec![shell_process(20)]);
    assert_eq!(snapshot.group_command_name(20), None);
    assert!(is_running(&snapshot, &shell()));
    assert!(!is_running(&Snapshot(vec![shell_process(10)]), &shell()));
    assert!(!is_running(&Snapshot(Vec::new()), &shell()));
}

#[test]
fn the_command_name_alone_is_the_name_of_the_whole_answer() {
    let make = Process {
        pid: 20,
        group: 20,
        name: "make",
        folder: "/home/jan/ruta",
        terminal_group: 20,
    };
    let snapshots = [
        Snapshot(vec![shell_process(10)]),
        Snapshot(vec![shell_process(20), make]),
        Snapshot(vec![shell_process(20)]),
        Snapshot(Vec::new()),
    ];
    for snapshot in &snapshots {
        assert_eq!(
            command_name(snapshot, &shell()),
            answer(snapshot, &shell())
                .foreground
                .map(|foreground| foreground.name)
        );
    }
}
