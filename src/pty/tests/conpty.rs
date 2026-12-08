//! These tests start `cmd.exe` on real Windows pseudo consoles. A terminal on Windows is
//! running while its shell has a child process.

use std::collections::BTreeMap;

use super::*;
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

#[test]
fn a_child_of_the_shell_runs_and_names_the_terminal_until_ctrl_c_stops_it() {
    let (pty, _events) = Pty::spawn(
        &shared_connection(),
        &cmd(),
        &testing::folder("running"),
        SIZE,
        crate::config::SCROLLBACK_LINES,
        &BTreeMap::new(),
        &[],
        ShellIntegration::On,
    )
    .unwrap();
    assert!(!pty.has_running_command());
    assert_eq!(pty.foreground_command(), None);
    pty.write(b"ping -n 30 127.0.0.1\r".to_vec());
    wait_for("ping runs", || {
        pty.foreground_command().as_deref() == Some("PING")
    });
    assert!(pty.has_running_command());
    // A process shows in the snapshot before its startup code joins the console, and the
    // console sends a Ctrl+C only to the processes that have joined. Ping's first line shows
    // that it has.
    wait_for("ping writes", || screen_text(&pty).contains("Pinging"));
    pty.write(vec![0x03]);
    wait_for_showing(
        "Ctrl+C stops ping",
        || !pty.has_running_command(),
        || {
            format!(
                "The children of cmd: {}\nThe screen:\n{}",
                process::listed_children(pty.pid),
                screen_text(&pty).trim_end()
            )
        },
    );
    assert_eq!(pty.foreground_command(), None);
}
