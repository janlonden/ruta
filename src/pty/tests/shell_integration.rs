//! These tests start cmd and PowerShell on Windows and check that the folder follows `cd`
//! through shell integration (ADR 0005).

use super::*;
use crate::shell_host::tests::shared_connection;
use std::collections::BTreeMap;
use std::time::Duration;

use crate::testing;

/// How long a test waits for the folder after it types `cd`. PowerShell can take more than
/// the tests' usual 5 seconds to start on a busy CI runner, and it reports no folder before
/// its first prompt.
const FIRST_PROMPT: Duration = Duration::from_secs(30);

/// Starts `shell` in one folder, types `cd` into another, and waits for `Pty::folder` to
/// follow.
fn assert_folder_follows_cd(shell: &Shell, cd: impl Fn(&Path) -> String) {
    assert_folder_follows_cd_with_env(shell, &BTreeMap::new(), cd);
}

/// `assert_folder_follows_cd` with the variables of `env` as the `[env]` table. Returns the
/// PTY.
fn assert_folder_follows_cd_with_env(
    shell: &Shell,
    env: &BTreeMap<String, String>,
    cd: impl Fn(&Path) -> String,
) -> Pty {
    let start = testing::folder("integration-start");
    let target = testing::folder("integration-target");
    let (pty, _events) = Pty::spawn(
        &shared_connection(),
        shell,
        &start,
        SIZE,
        crate::config::SCROLLBACK_LINES,
        env,
        &[],
        ShellIntegration::On,
    )
    .unwrap();
    assert_eq!(pty.folder(), Some(start));
    pty.write(format!("{}\r", cd(&target)).into_bytes());
    testing::wait_up_to(
        FIRST_PROMPT,
        "the folder follows cd",
        || pty.folder().as_ref() == Some(&target),
        || format!("the folder is {:?}, not {target:?}", pty.folder()),
    );
    pty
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
fn a_prompt_of_the_env_table_shows_in_cmd_and_the_folder_still_follows_cd() {
    let cmd = Shell {
        program: "cmd.exe".into(),
        args: vec!["/d".into()],
    };
    let env = BTreeMap::from([("PROMPT".to_string(), "env-prompt$G".to_string())]);
    let pty = assert_folder_follows_cd_with_env(&cmd, &env, |target| {
        format!("cd /d \"{}\"", target.display())
    });
    testing::wait_for("cmd shows the prompt of the env table", || {
        screen_text(&pty).contains("env-prompt>")
    });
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
