//! The exit status that a shell reports in an OSC 133 mark, from `docs/design.md`, section
//! "Terminal features". `/bin/sh` gets no shell integration, so the first test prints the
//! marks. The other tests start zsh, bash and fish with Ruta's shell integration, each with a
//! scratch home folder, and skip a shell that the machine lacks.

use gpui::TestAppContext;

use super::*;
use crate::shell_integration::ExitStatus;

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
                .exit_status()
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
    type_line(r"printf '\033]133;D;1\007'", &mut cx);
    wait_for("the terminal's exit status is failed", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Failed(1)
    });
    type_line(r"printf '\033]133;D;0\033\\'", &mut cx);
    wait_for("the terminal's exit status is clean", &mut cx, |cx| {
        exit_status(&window, id, cx) == ExitStatus::Clean
    });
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
            "#!/bin/sh\nHOME='{home}' XDG_CONFIG_HOME='{home}/.config' \
             XDG_DATA_HOME='{home}/.local/share' exec '{}' \"$@\"\n",
            real.display()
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
    type_line(r#"echo "seen-$ruta_test""#, &mut cx);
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
    type_line("sh -c 'exit 1'", cx);
    wait_for("the terminal's exit status is failed", cx, |cx| {
        exit_status(window, id, cx) == ExitStatus::Failed(1)
    });
    type_line("true", cx);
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
