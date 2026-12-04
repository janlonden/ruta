//! These tests start cmd and PowerShell on Windows and check that the folder follows `cd`
//! through shell integration (ADR 0005).

use super::*;
use crate::shell_host::tests::shared_connection;
use crate::testing::{self, wait_for};

/// Starts `shell` in one folder, types `cd` into another, and waits for `Pty::folder` to
/// follow.
fn assert_folder_follows_cd(shell: &Shell, cd: impl Fn(&Path) -> String) {
    let start = testing::folder("integration-start");
    let target = testing::folder("integration-target");
    let (pty, _events) = Pty::spawn(&shared_connection(), shell, &start, SIZE).unwrap();
    assert_eq!(pty.folder(), Some(start));
    pty.write(format!("{}\r", cd(&target)).into_bytes());
    wait_for("the folder follows cd", || {
        pty.folder().as_ref() == Some(&target)
    });
}

#[test]
fn the_folder_follows_cd_in_cmd() {
    let cmd = Shell {
        program: "cmd.exe".into(),
        args: vec!["/d".into()],
    };
    assert_folder_follows_cd(&cmd, |target| format!("cd /d \"{}\"", target.display()));
}

#[test]
fn the_folder_follows_cd_in_powershell_7() {
    let shell = Shell::login();
    if shell.program != "pwsh.exe" {
        eprintln!("PowerShell 7 isn't on PATH, so this test checks nothing");
        return;
    }
    let pwsh = Shell {
        args: vec!["-NoLogo".into(), "-NoProfile".into()],
        ..shell
    };
    assert_folder_follows_cd(&pwsh, |target| {
        format!("Set-Location -LiteralPath '{}'", target.display())
    });
}

#[test]
fn the_folder_follows_cd_in_windows_powershell() {
    let powershell = Shell {
        program: "powershell.exe".into(),
        args: vec!["-NoLogo".into(), "-NoProfile".into()],
    };
    assert_folder_follows_cd(&powershell, |target| {
        format!("Set-Location -LiteralPath '{}'", target.display())
    });
}
