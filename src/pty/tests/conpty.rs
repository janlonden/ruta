//! These tests start `cmd.exe` and PowerShell on real Windows pseudo consoles. A terminal on
//! Windows is running while its shell has a child process.
use std::time::Duration;

use super::*;
use crate::process;
use crate::shell_host::tests::shared_connection;
use crate::testing::{self, wait_for, wait_for_showing};

/// `cmd.exe` without echo and without the commands that the registry runs at its start, so
/// nothing but the test starts a child.
fn cmd() -> Shell {
    Shell {
        program: "cmd.exe".into(),
        args: vec!["/d".into(), "/q".into()],
    }
}

/// The name of the command in the foreground of `pty`, as the process probe finds it.
fn foreground_command(pty: &Pty) -> Option<String> {
    pty.probe().foreground.map(|foreground| foreground.name)
}

#[test]
fn a_child_of_the_shell_runs_and_names_the_terminal_until_ctrl_c_stops_it() {
    let start = testing::shell_start(cmd(), &testing::folder("running"), SIZE);
    let (pty, _events) = Pty::spawn(&shared_connection(), start).unwrap();
    assert!(!pty.probe().is_running());
    assert_eq!(foreground_command(&pty), None);
    pty.write(b"ping -n 30 127.0.0.1\r".to_vec());
    wait_for("ping runs", || {
        foreground_command(&pty).as_deref() == Some("PING")
    });
    assert!(pty.probe().is_running());
    // A process shows in the snapshot before its startup code joins the console, and the
    // console sends a Ctrl+C only to the processes that have joined. Ping's first line shows
    // that it has.
    wait_for("ping writes", || screen_text(&pty).contains("Pinging"));
    pty.write(vec![0x03]);
    wait_for_showing(
        "Ctrl+C stops ping",
        || !pty.probe().is_running(),
        || {
            format!(
                "The children of cmd: {}\nThe screen:\n{}",
                process::listed_children(pty.pid),
                screen_text(&pty).trim_end()
            )
        },
    );
    assert_eq!(foreground_command(&pty), None);
}

#[test]
fn a_shell_program_in_a_folder_with_a_space_starts_with_its_own_arguments() {
    let program = r"C:\Program Files\PowerShell\7\pwsh.exe";
    if !Path::new(program).is_file() {
        eprintln!("{program} is missing, so this test checks nothing");
        return;
    }
    let pwsh = Shell {
        program: program.into(),
        args: vec!["-NoLogo".into(), "-NoProfile".into()],
    };
    let start = testing::shell_start(pwsh, &testing::folder("program-files"), SIZE);
    let (pty, _events) = Pty::spawn(&shared_connection(), start).unwrap();
    // The typed line holds no `ruta-ok`, so only the output of the command shows it.
    pty.write(b"'ruta' + '-ok'\r".to_vec());
    // pwsh can take more than the tests' usual wait to start on a busy CI runner.
    testing::wait_up_to(
        Duration::from_secs(30),
        "pwsh runs the typed command",
        || {
            screen_text(&pty)
                .lines()
                .any(|line| line.trim_end() == "ruta-ok")
        },
        || format!("the screen shows:\n{}", screen_text(&pty)),
    );
}
