//! The exit status that a shell reports in an OSC 133 mark and the ended mark it colors, from
//! `docs/design.md`, sections "Terminal features", "Titles and marks" and "Notifications".
//! `/bin/sh` gets no shell integration, so most tests print the marks. The tests of shell
//! integration start zsh, bash and fish with Ruta's startup files, each with a scratch home
//! folder, and skip a shell that the machine lacks. They check the folder that each prompt
//! reports too.
use std::cell::RefCell;
use std::time::Duration;

use gpui::TestAppContext;

use super::attention::{activate, mark, notifications};
use super::terminals::{wait_for_resting_status_poll, wait_for_shell};
use super::*;
use crate::shell_integration::ExitStatus;
use crate::status::{Ending, Mark};

fn exit_status(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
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

#[gpui::test]
fn a_d_mark_with_code_1_makes_the_exit_status_failed_and_code_0_makes_it_clean(
    cx: &mut TestAppContext,
) {
    let folder = testing::folder("exit-status-marks");
    let (window, mut cx) = open(&folder, cx);
    let id = focused(&window, &mut cx);
    assert_eq!(exit_status(&window, id, &mut cx), ExitStatus::Unknown);
    testing::type_line_at_once(r"printf '\033]133;D;1\007'", &mut cx);
    wait_for("the terminal's exit status is failed", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Failed(1)
    });
    testing::type_line_at_once(r"printf '\033]133;D;0\033\\'", &mut cx);
    wait_for("the terminal's exit status is clean", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Clean
    });
}

/// Opens a window whose ended mark on the grid takes a command of `NOTIFY_AFTER`, with two
/// terminals side by side and the first one focused. Returns the second one.
fn open_two(
    name: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let (window, mut cx) = open(&testing::folder(name), cx);
    // The config file takes whole seconds.
    apply_config_with(|config| config.notify_after = NOTIFY_AFTER, &mut cx);
    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-d"));
    let second = focused(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-left"));
    assert_ne!(focused(&window, &mut cx), second);
    (window, cx, second)
}

/// The run time from which a command in a window of `open_two` is long.
const NOTIFY_AFTER: Duration = Duration::from_millis(100);

/// A command that runs `sleep 0.6`, half a second longer than `NOTIFY_AFTER`, and fails with
/// exit code 1, between the marks that a shell with integration prints around it.
const LONG_FAILURE: &[u8] = b"printf '\\033]133;C\\007'; sleep 0.6; printf '\\033]133;D;1\\007'\r";

/// Waits, with the window's clock standing, until the shell's `C` mark has reached terminal
/// `id`, then until the title shows `sleep`, and then, with the clock standing again, until
/// the `D` mark of exit code 1 has reached the terminal.
///
/// A round of the status poll that sees the command more than half a second before its `C`
/// mark has reached the window takes the mark for one of a shell inside the command, and the
/// `D` mark then doesn't count (`docs/design.md`, "Titles and marks"). On a loaded machine the
/// mark reached the window up to 14 ms after such a round, and the wait keeps a longer delay
/// from failing the test. The clock of `wait_for` moves on every check, and it passes the half
/// second that "Notifications" gives a late `D` mark long before a loaded machine has carried
/// the mark through the shell host.
fn wait_for_the_failed_sleep(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::wait_for("the C mark reaches the terminal", || {
        window
            .read_with(cx, |this, cx| {
                let report = this.terminal(id).unwrap().read(cx).pty().command_report();
                report.command_start().is_some() || report.last_ended().is_some()
            })
            .unwrap()
    });
    wait_for("the title shows sleep", cx, |cx| {
        title(window, id, cx) == "sleep"
    });
    testing::wait_for("the D mark reaches the terminal", || {
        exit_status(window, id, cx) == ExitStatus::Failed(1)
    });
}

#[gpui::test]
fn a_long_command_that_fails_in_a_terminal_without_the_focus_gets_the_red_mark_and_a_notification(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, second) = open_two("ended-long", cx);
    write_to_shell(&window, second, LONG_FAILURE, &mut cx);
    wait_for_the_failed_sleep(&window, second, &mut cx);
    wait_for("the red ended mark", &mut cx, |cx| {
        mark(&window, second, cx) == Mark::Ended(Ending::Failed)
    });
    assert_eq!(title(&window, second, &mut cx), "sleep");
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].title, "sleep");
    assert_eq!(posted[0].body, "Failed with exit code 1");

    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);
    assert_eq!(title(&window, second, &mut cx), "sh");
    assert_eq!(notifications(&cx), []);
}

#[gpui::test]
fn after_a_key_ends_the_rest_a_quiet_command_that_ends_posts_its_notification_a_round_after_its_mark(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, second) = open_two("ended-after-rest", cx);
    let first = focused(&window, &mut cx);
    for id in [first, second] {
        write_to_shell(&window, id, testing::QUIET_PROMPT, &mut cx);
    }
    wait_for_resting_status_poll(&window, &mut cx);
    let folder = folder_of(&window, second, &mut cx).unwrap();
    write_to_shell(&window, second, b"cat\r", &mut cx);
    wait_for_shell(&window, second, &folder, Some("cat"), &mut cx);
    // The first terminal's quiet shell takes the key without a word.
    cx.simulate_keystrokes("a");
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    assert_eq!(mark(&window, second, &mut cx), Mark::Running);

    std::thread::sleep(NOTIFY_AFTER);
    // Ctrl+D ends cat, and the quiet shell prints no D mark and no prompt after it.
    write_to_shell(&window, second, b"\x04", &mut cx);
    wait_for_shell(&window, second, &folder, None, &mut cx);
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    assert_eq!(
        mark(&window, second, &mut cx),
        Mark::Ended(Ending::Finished)
    );
    assert_eq!(notifications(&cx), []);
    cx.executor().advance_clock(STATUS_INTERVAL);
    cx.run_until_parked();
    let posted = notifications(&cx);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].title, "cat");
    assert_eq!(posted[0].body, "Finished");
}

#[gpui::test]
fn a_notification_sequence_after_a_long_command_posts_beside_the_ended_marks_notification(
    cx: &mut TestAppContext,
) {
    let (window, mut cx, second) = open_two("ended-and-osc-777", cx);
    cx.deactivate_window();
    write_to_shell(
        &window,
        second,
        b"printf '\\033]133;C\\007'; sleep 0.6; printf '\\033]133;D;1\\007'; \
          printf '\\033]777;notify;Gemini CLI;Waiting for you\\007'\r",
        &mut cx,
    );
    wait_for_the_failed_sleep(&window, second, &mut cx);
    wait_for("two notifications", &mut cx, |cx| {
        notifications(cx).len() == 2
    });
    let posted = notifications(&cx);
    let text = |tag_end: &str| {
        let notification = posted
            .iter()
            .find(|notification| notification.tag.ends_with(tag_end))
            .unwrap();
        (notification.title.as_ref(), notification.body.as_ref())
    };
    assert_eq!(text("-ended"), ("sleep", "Failed with exit code 1"));
    let attention_tag = format!("-{}", second.0);
    assert_eq!(text(&attention_tag), ("Gemini CLI", "Waiting for you"));

    activate(&window, &mut cx);
    cx.simulate_keystrokes(&crate::test_keys("cmd-alt-right"));
    assert_eq!(mark(&window, second, &mut cx), Mark::Idle);
    assert_eq!(notifications(&cx), []);
    let mut dismissed = cx.dismissed_system_notifications();
    dismissed.sort();
    let mut tags: Vec<_> = posted
        .into_iter()
        .map(|notification| notification.tag)
        .collect();
    tags.sort();
    assert_eq!(dismissed, tags);
}

/// A shell that a test starts: a program with the shell's name in a scratch folder, which
/// runs the shell of that name on PATH with `HOME` and fish's XDG folders in a scratch home
/// folder that holds `files`. Returns `None` when PATH has no such shell, or when it is
/// macOS's own bash.
fn shell_in_scratch_home(name: &str, args: &[&str], files: &[(&str, &str)]) -> Option<Shell> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(real) = std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
    else {
        eprintln!("{name} isn't on PATH, so this test checks nothing");
        return None;
    };
    if cfg!(target_os = "macos") && real == Path::new("/bin/bash") {
        eprintln!("macOS's own bash gets no shell integration, so this test checks nothing");
        return None;
    }
    let home = testing::folder(&format!("{name}-home"));
    for (file, text) in files {
        testing::write(&home, file, text);
    }
    let home = home.display();
    let wrapper = testing::write_with_mode(
        &testing::folder(&format!("{name}-program")),
        name,
        &format!(
            "#!/bin/sh\n{}\n",
            testing::without_inherited(&format!(
                "HOME='{home}' XDG_CONFIG_HOME='{home}/.config' \
                 XDG_DATA_HOME='{home}/.local/share' exec '{}' \"$@\"",
                real.display()
            ))
        ),
        0o755,
    );
    // On Linux a shell that another test thread forks while the file is open for writing
    // keeps it open until its exec, and the program can't start until then.
    testing::wait_for("the shell's program can run", || {
        std::process::Command::new(&wrapper)
            .args(["-c", "true"])
            .output()
            .is_ok()
    });
    Some(Shell {
        program: wrapper.display().to_string(),
        args: args.iter().map(|&arg| arg.into()).collect(),
    })
}

/// Opens a window whose terminal runs `shell` with the config file `config`, and waits until
/// the shell has read the startup file that sets `$ruta_test` to `startup_mark`.
fn open_shell(
    shell: Shell,
    config: &str,
    startup_mark: &str,
    cx: &mut TestAppContext,
) -> (WindowHandle<RutaWindow>, VisualTestContext, TerminalId) {
    let folder = testing::folder("exit-status-shell");
    let (window, mut cx) = open_running(&folder, shell, config, |this, _| this, cx);
    let id = focused(&window, &mut cx);
    testing::type_line_at_once(r#"echo "seen-$ruta_test""#, &mut cx);
    let seen = format!("seen-{startup_mark}");
    wait_for("the user's startup file has run", &mut cx, |cx| {
        screen_text(&window, id, cx).contains(&seen)
    });
    (window, cx, id)
}

/// Runs a command that exits with 1 and then `true` in terminal `id`, and checks that the
/// terminal's exit status follows each.
fn assert_failed_then_clean(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once("sh -c 'exit 1'", cx);
    wait_for("the terminal's exit status is failed", cx, |cx| {
        exit_status(window, id, cx) == ExitStatus::Failed(1)
    });
    testing::type_line_at_once("true", cx);
    wait_for("the terminal's exit status is clean", cx, |cx| {
        exit_status(window, id, cx) == ExitStatus::Clean
    });
}

/// The startup files of a zsh user whose `.zshenv` moves the other files to a folder of their
/// own, as `ZDOTDIR` does.
const ZSH_FILES: [(&str, &str); 2] = [
    (".zshenv", "ZDOTDIR=\"$HOME/zdotdir\"\n"),
    ("zdotdir/.zshrc", "ruta_test=from-zdotdir\n"),
];

#[gpui::test]
fn zsh_reports_a_failed_and_a_clean_command_and_reads_the_users_zdotdir(cx: &mut TestAppContext) {
    let Some(zsh) = shell_in_scratch_home("zsh", &["-l"], &ZSH_FILES) else {
        return;
    };
    let (window, mut cx, id) = open_shell(zsh, "", "from-zdotdir", cx);
    assert_failed_then_clean(&window, id, &mut cx);
}

#[gpui::test]
fn bash_reports_a_failed_and_a_clean_command_and_reads_the_users_bashrc(cx: &mut TestAppContext) {
    let files = [(".bashrc", "ruta_test=from-bashrc\n")];
    let Some(bash) = shell_in_scratch_home("bash", &[], &files) else {
        return;
    };
    let (window, mut cx, id) = open_shell(bash, "", "from-bashrc", cx);
    assert_failed_then_clean(&window, id, &mut cx);
}

#[gpui::test]
fn a_login_bash_reports_a_failed_and_a_clean_command_and_reads_the_users_bash_profile(
    cx: &mut TestAppContext,
) {
    let files = [
        (".bash_profile", "ruta_test=from-bash-profile\n"),
        (".bashrc", "ruta_test=from-bashrc\n"),
    ];
    let Some(bash) = shell_in_scratch_home("bash", &["-l"], &files) else {
        return;
    };
    let (window, mut cx, id) = open_shell(bash, "", "from-bash-profile", cx);
    assert_failed_then_clean(&window, id, &mut cx);
}

#[gpui::test]
fn fish_reports_a_failed_and_a_clean_command_and_reads_the_users_config(cx: &mut TestAppContext) {
    let files = [(".config/fish/config.fish", "set -g ruta_test from-config\n")];
    let Some(fish) = shell_in_scratch_home("fish", &["-l"], &files) else {
        return;
    };
    let (window, mut cx, id) = open_shell(fish, "", "from-config", cx);
    assert_failed_then_clean(&window, id, &mut cx);
}

/// A PowerShell profile whose prompt shows the `$?` and `$LASTEXITCODE` that it reads, as
/// prompt tools such as oh-my-posh read them.
///
/// pwsh prints its prompt before `PSReadLine` takes the terminal out of canonical mode. A line
/// that the test types in between reaches `PSReadLine` with its Enter turned into a line feed,
/// which `PSReadLine` reads as Ctrl+Enter, and Ctrl+Enter inserts a line above by default. Under
/// load the line then never runs, so the profile makes Ctrl+Enter accept the line.
const POWERSHELL_PROFILE: (&str, &str) = (
    ".config/powershell/Microsoft.PowerShell_profile.ps1",
    "Set-PSReadLineKeyHandler -Chord Ctrl+Enter -Function AcceptLine\n\
     function prompt { $ok = $global:?; $code = $global:LASTEXITCODE; \
     'ruta-test ok=' + $ok + ' code=' + $code + '> ' }\n",
);

/// How long a test waits for pwsh, which takes longer than the other shells to start.
const PWSH_WAIT: Duration = Duration::from_secs(30);

/// Runs the app until the screen of terminal `id` shows `text`, for up to `PWSH_WAIT`.
fn wait_for_pwsh_text(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    text: &str,
    cx: &mut VisualTestContext,
) {
    let shown = RefCell::new(String::new());
    testing::wait_up_to(
        PWSH_WAIT,
        &format!("the screen shows {text}"),
        || {
            cx.run_until_parked();
            *shown.borrow_mut() = screen_text(window, id, cx);
            shown.borrow().contains(text)
        },
        || format!("the screen shows {:?}", shown.borrow()),
    );
}

// The Windows tests of PowerShell start it without a profile, so this test checks the user's
// prompt. pwsh is on PATH on GitHub's macOS runners.
#[gpui::test]
fn pwsh_reports_each_exit_status_and_the_users_prompt_still_reads_the_last_result(
    cx: &mut TestAppContext,
) {
    let Some(pwsh) = shell_in_scratch_home("pwsh", &["-NoLogo"], &[POWERSHELL_PROFILE]) else {
        return;
    };
    let folder = testing::folder("exit-status-pwsh");
    let (window, mut cx) = open_running(&folder, pwsh, "", |this, _| this, cx);
    let id = focused(&window, &mut cx);
    wait_for_pwsh_text(&window, id, "ruta-test ok=True code=>", &mut cx);
    assert_eq!(exit_status(&window, id, &mut cx), ExitStatus::Unknown);
    let steps = [
        (
            "Get-Item ruta-missing-file",
            ExitStatus::Failed(1),
            "ok=False code=>",
        ),
        ("sh -c 'exit 3'", ExitStatus::Failed(3), "ok=False code=3>"),
        ("sh -c 'exit 0'", ExitStatus::Clean, "ok=True code=0>"),
    ];
    for (line, expected, prompt) in steps {
        testing::type_line_at_once(line, &mut cx);
        wait_for_pwsh_text(&window, id, prompt, &mut cx);
        assert_eq!(exit_status(&window, id, &mut cx), expected, "{line}");
    }
}

/// Runs a command that exits with 1 in terminal `id`, then a command after it, and checks that
/// the terminal's exit status is still unknown once the second command's output shows.
fn assert_unknown_after_a_failed_command(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) {
    testing::type_line_at_once("sh -c 'exit 1'", cx);
    // The quotes keep the typed line from holding the text that the output shows.
    testing::type_line_at_once(r#"echo after-""done"#, cx);
    wait_for("the second command's output shows", cx, |cx| {
        screen_text(window, id, cx).contains("after-done")
    });
    assert_eq!(exit_status(window, id, cx), ExitStatus::Unknown);
}

// fish 4.0 and later print the marks themselves, so fish has no such test.
#[gpui::test]
fn without_shell_integration_a_failed_command_in_zsh_or_bash_leaves_the_exit_status_unknown(
    cx: &mut TestAppContext,
) {
    let shells = [
        shell_in_scratch_home("zsh", &["-l"], &ZSH_FILES).map(|zsh| (zsh, "from-zdotdir")),
        shell_in_scratch_home("bash", &[], &[(".bashrc", "ruta_test=from-bashrc\n")])
            .map(|bash| (bash, "from-bashrc")),
    ];
    for (shell, startup_mark) in shells.into_iter().flatten() {
        let (window, mut cx, id) = open_shell(shell, "shell-integration = false", startup_mark, cx);
        assert_unknown_after_a_failed_command(&window, id, &mut cx);
    }
}

/// The folder that the shell of terminal `id` reported last through shell integration.
fn reported_folder(
    window: &WindowHandle<RutaWindow>,
    id: TerminalId,
    cx: &mut VisualTestContext,
) -> Option<PathBuf> {
    window
        .read_with(cx, |this, cx| {
            this.terminal(id).unwrap().read(cx).pty().reported_folder()
        })
        .unwrap()
}

#[gpui::test]
fn zsh_and_bash_report_the_folder_at_each_prompt_without_its_links(cx: &mut TestAppContext) {
    let shells = [
        shell_in_scratch_home("zsh", &["-l"], &ZSH_FILES).map(|zsh| (zsh, "from-zdotdir")),
        shell_in_scratch_home("bash", &[], &[(".bashrc", "ruta_test=from-bashrc\n")])
            .map(|bash| (bash, "from-bashrc")),
    ];
    for (shell, startup_mark) in shells.into_iter().flatten() {
        let (window, mut cx, id) = open_shell(shell, "", startup_mark, cx);
        // A `%` that the report didn't escape would read as the escape of an `A`.
        let target = testing::folder("reported").join("a %41 b");
        std::fs::create_dir(&target).unwrap();
        let link = testing::folder("reported-link").join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        testing::type_line_at_once(&format!("cd '{}'", link.display()), &mut cx);
        wait_for("the shell reports the folder", &mut cx, |cx| {
            reported_folder(&window, id, cx).as_ref() == Some(&target)
        });
    }
}
