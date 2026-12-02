use std::path::PathBuf;

use super::*;
use crate::command::Platform;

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

#[test]
fn powershell_7_is_the_windows_shell_when_its_program_is_on_the_path() {
    assert_eq!(
        Shell::powershell(|program| program == "pwsh.exe"),
        Shell {
            program: "pwsh.exe".into(),
            args: vec!["-NoLogo".into()],
        }
    );
}

#[test]
fn windows_powershell_is_the_windows_shell_without_powershell_7() {
    assert_eq!(
        Shell::powershell(|_| false),
        Shell {
            program: "powershell.exe".into(),
            args: vec!["-NoLogo".into()],
        }
    );
}

/// `folders` as the value of PATH on the platform that runs the tests.
fn path_of(folders: &[&str]) -> std::ffi::OsString {
    std::env::join_paths(folders).unwrap()
}

#[test]
fn a_program_with_a_folder_is_that_file_and_a_bare_name_is_in_a_folder_of_path() {
    let path = path_of(&["/usr/bin", "/opt/bin"]);
    for platform in [Platform::MacOs, Platform::Linux] {
        assert_eq!(
            program_files("/bin/zsh", &path, platform),
            [PathBuf::from("/bin/zsh")]
        );
        assert_eq!(
            program_files("zsh", &path, platform),
            [PathBuf::from("/usr/bin/zsh"), PathBuf::from("/opt/bin/zsh")]
        );
    }
}

#[test]
fn on_windows_a_program_without_an_ending_may_also_be_its_exe_file() {
    let path = path_of(&["/tools", "/git/bin"]);
    assert_eq!(
        program_files("bash", &path, Platform::Windows),
        [
            PathBuf::from("/tools/bash"),
            PathBuf::from("/tools/bash.exe"),
            PathBuf::from("/git/bin/bash"),
            PathBuf::from("/git/bin/bash.exe"),
        ]
    );
    assert_eq!(
        program_files("/git/bin/bash", &path, Platform::Windows),
        [
            PathBuf::from("/git/bin/bash"),
            PathBuf::from("/git/bin/bash.exe")
        ]
    );
    assert_eq!(
        program_files("pwsh.exe", &path, Platform::Windows),
        [
            PathBuf::from("/tools/pwsh.exe"),
            PathBuf::from("/git/bin/pwsh.exe")
        ]
    );
}
