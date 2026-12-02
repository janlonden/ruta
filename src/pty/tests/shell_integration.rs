//! These tests start cmd and PowerShell on Windows and check that the folder follows `cd`
//! through shell integration (ADR 0005).

use super::*;
use crate::testing::{self, wait_for};

/// A new folder for a test, without the `\\?\` that `canonicalize` puts in front on Windows,
/// because cmd can't `cd` into such a path.
fn plain_folder(name: &str) -> PathBuf {
    let folder = testing::folder(name);
    let path = folder.to_str().expect("the temporary folder is UTF-8");
    PathBuf::from(path.strip_prefix(r"\\?\").unwrap_or(path))
}

/// Starts `shell` in one folder, types `cd` into another, and waits for `Pty::folder` to
/// follow.
fn assert_folder_follows_cd(shell: &Shell, cd: impl Fn(&Path) -> String) {
    let start = plain_folder("integration-start");
    let target = plain_folder("integration-target");
    let (pty, _events) = Pty::spawn(shell, &start, SIZE).unwrap();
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
    let path = std::env::var_os("PATH").unwrap_or_default();
    let shell = Shell::powershell(&path);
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
