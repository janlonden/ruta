//! The tests of the shell that a terminal runs. `posix` starts real POSIX shells on real
//! PTYs, and `shell_integration` starts cmd and PowerShell on Windows.

use super::*;

#[cfg(unix)]
mod posix;
#[cfg(windows)]
mod shell_integration;

/// The size of the terminals that the tests start.
const SIZE: Size = Size {
    columns: 80,
    lines: 24,
    cell_width: 8,
    cell_height: 16,
};

#[test]
fn a_shell_is_named_after_its_program() {
    let shell = Shell {
        program: "/opt/homebrew/bin/fish".into(),
        args: vec!["-l".into()],
    };
    assert_eq!(shell.name(), "fish");
}

#[test]
fn a_windows_shell_is_named_without_its_extension() {
    let shell = Shell {
        program: "pwsh.exe".into(),
        args: vec!["-NoLogo".into()],
    };
    assert_eq!(shell.name(), "pwsh");
}

#[test]
fn powershell_7_is_the_windows_shell_when_its_program_is_on_the_path() {
    let empty = crate::testing::folder("path-empty");
    let installed = crate::testing::folder("path-pwsh");
    std::fs::write(installed.join("pwsh.exe"), "").unwrap();
    let path = std::env::join_paths([&empty, &installed]).unwrap();
    assert_eq!(
        Shell::powershell(&path),
        Shell {
            program: "pwsh.exe".into(),
            args: vec!["-NoLogo".into()],
        }
    );
}

#[test]
fn windows_powershell_is_the_windows_shell_without_powershell_7() {
    let empty = crate::testing::folder("path-without-pwsh");
    let path = std::env::join_paths([&empty]).unwrap();
    assert_eq!(
        Shell::powershell(&path),
        Shell {
            program: "powershell.exe".into(),
            args: vec!["-NoLogo".into()],
        }
    );
}
