//! These tests start PowerShell in a window on Windows, without the machine's profile, and
//! check what its shell integration reports, and that `shell-integration = false` turns it
//! off (`docs/design.md`, "Terminal features").

use std::cell::RefCell;
use std::time::Duration;

use super::*;
use crate::command::Platform;
use crate::config::Config;
use crate::shell_integration::ExitStatus;

/// How long a test waits for PowerShell. It can take more than the tests' usual 5 seconds to
/// start on a busy CI runner, as in `src/pty/tests/shell_integration.rs`.
const POWERSHELL_WAIT: Duration = Duration::from_secs(30);

/// `program`, PowerShell 7 or Windows PowerShell, without the banner and the profile.
fn powershell(program: &str) -> Shell {
    Shell {
        program: program.into(),
        args: vec!["-NoLogo".into(), "-NoProfile".into()],
    }
}

/// Starts the app with the config file `config` and one window whose terminal runs `shell` in
/// `folder`, and waits for the shell's first prompt. Returns the window and the terminal.
fn start_in(
    folder: &Path,
    shell: Shell,
    config: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, TerminalId) {
    let path = testing::folder("powershell-state").join("windows.json");
    let window = SavedWindow {
        bounds: None,
        grid: Some(GridSize::new(24, 12).unwrap()),
        terminals: vec![terminal(rect(0, 0, 24, 12), folder, None)],
        minimized: vec![],
        focused: Some(0),
        sidebar: SidebarState {
            shown: false,
            view: View::FileTree,
        },
    };
    saved::save(&path, &saved_windows(vec![window], 0)).unwrap();
    cx.update(|cx| settings::apply(Config::parse(config, Platform::current()), cx));
    cx.update(crate::window::connect_to_test_shell_host);
    let window = launch_running(&path, shell, cx)[0];
    let id = focused_terminal(window, cx);
    wait_for_powershell("PowerShell's first prompt", window, id, cx, |cx| {
        screen(window, id, cx).contains("PS ")
    });
    (window, id)
}

/// Runs the app until `condition` holds, for up to `POWERSHELL_WAIT`. A failure prints the
/// screen of terminal `id`.
fn wait_for_powershell(
    what: &str,
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
    mut condition: impl FnMut(&mut TestAppContext) -> bool,
) {
    let shown = RefCell::new(String::new());
    testing::wait_up_to(
        POWERSHELL_WAIT,
        what,
        || {
            cx.run_until_parked();
            *shown.borrow_mut() = screen(window, id, cx);
            condition(cx)
        },
        || format!("the screen shows {:?}", shown.borrow()),
    );
}

/// The exit status of the last command that the shell of terminal `id` reported.
fn exit_status(
    window: WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut TestAppContext,
) -> ExitStatus {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id)
                .unwrap()
                .read(cx)
                .pty()
                .command_report()
                .last_ended()
                .map_or(ExitStatus::Unknown, |command| command.exit_status)
        })
        .unwrap()
}

/// Starts `program` with shell integration, and checks that a program that fails gives its
/// exit code, a cmdlet that fails gives 1 and a command that passes gives a clean exit.
fn assert_powershell_reports_each_exit_status(program: &str, cx: &mut TestAppContext) {
    let folder = testing::folder("powershell-exit-status");
    let (window, id) = start_in(&folder, powershell(program), "", cx);
    // The first prompt follows no command, so it reports none.
    assert_eq!(exit_status(window, id, cx), ExitStatus::Unknown);
    let steps = [
        ("cmd /c exit 3", ExitStatus::Failed(3)),
        ("cmd /c exit 0", ExitStatus::Clean),
        ("Get-Item ruta-missing-file", ExitStatus::Failed(1)),
    ];
    for (line, expected) in steps {
        type_line_at_once(window, line, cx);
        wait_for_powershell(
            &format!("{line} reports {expected:?}"),
            window,
            id,
            cx,
            |cx| exit_status(window, id, cx) == expected,
        );
    }
}

#[gpui::test]
fn powershell_7_reports_the_exit_status_of_each_command(cx: &mut TestAppContext) {
    if Shell::login().program != "pwsh.exe" {
        eprintln!("PowerShell 7 isn't on PATH, so this test checks nothing");
        return;
    }
    assert_powershell_reports_each_exit_status("pwsh.exe", cx);
}

#[gpui::test]
fn windows_powershell_reports_the_exit_status_of_each_command(cx: &mut TestAppContext) {
    assert_powershell_reports_each_exit_status("powershell.exe", cx);
}

#[gpui::test]
fn without_shell_integration_set_location_leaves_the_folder_where_powershell_started(
    cx: &mut TestAppContext,
) {
    let start = testing::folder("powershell-off-start");
    let target = testing::folder("powershell-off-target");
    let shell = powershell(&Shell::login().program);
    let (window, id) = start_in(&start, shell, "shell-integration = false", cx);
    type_line_at_once(window, "cmd /c exit 3", cx);
    type_line_at_once(
        window,
        &format!("Set-Location -LiteralPath '{}'", target.display()),
        cx,
    );
    // The output holds `after-both` and the typed line doesn't. It shows after the prompts
    // that follow the two commands, which would report the exit code and the new folder.
    type_line_at_once(window, "'after-' + 'both'", cx);
    wait_for_powershell("the third line's output shows", window, id, cx, |cx| {
        screen(window, id, cx).contains("after-both")
    });
    assert_eq!(folder(window, id, cx), Some(start));
    assert_eq!(exit_status(window, id, cx), ExitStatus::Unknown);
}
