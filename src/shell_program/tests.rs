use super::*;

/// A shell of `program` with no arguments.
fn shell(program: &str) -> Shell {
    Shell {
        program: program.into(),
        args: Vec::new(),
    }
}

#[test]
fn a_shell_is_named_after_its_program() {
    assert_eq!(shell("/opt/homebrew/bin/fish").name(), "fish");
}

#[test]
fn a_windows_shell_is_named_without_its_extension() {
    assert_eq!(shell("pwsh.exe").name(), "pwsh");
    assert_eq!(
        shell(r"C:\Program Files\PowerShell\7\pwsh.exe").name(),
        "pwsh"
    );
}

#[test]
fn a_windows_program_in_capitals_is_named_without_its_extension() {
    assert_eq!(program_name("PING.EXE"), "PING");
    assert_eq!(program_name("exe"), "exe");
    assert_eq!(program_name(".exe"), "");
}

#[test]
fn the_kind_follows_the_file_name_of_the_shell_program() {
    for (program, kind) in [
        ("/bin/zsh", ShellKind::Posix),
        ("bash", ShellKind::Posix),
        ("/opt/homebrew/bin/fish", ShellKind::Posix),
        ("nu", ShellKind::Posix),
        ("pwsh.exe", ShellKind::PowerShell),
        ("/usr/local/bin/pwsh", ShellKind::PowerShell),
        ("PowerShell.EXE", ShellKind::PowerShell),
        (
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            ShellKind::PowerShell,
        ),
        ("cmd.exe", ShellKind::Cmd),
        ("CMD", ShellKind::Cmd),
        ("pwsh-preview", ShellKind::Posix),
    ] {
        assert_eq!(ShellKind::of_program(program), kind, "{program}");
    }
}
