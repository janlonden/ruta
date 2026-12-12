//! The program a terminal runs, the kind of shell it is, and the files it may be. This module
//! is in the pure core. `pty` in the edge finds the login shell, and `config/file.rs` looks
//! for the files.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::command::Platform;

/// The program a terminal runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shell {
    /// The path or the name of the program.
    pub(crate) program: String,
    /// The arguments after the program.
    pub(crate) args: Vec<String>,
}

impl Shell {
    /// PowerShell 7 when `is_program`, the caller's look at the file system, finds `pwsh.exe`,
    /// else Windows PowerShell, which every Windows has. Windows looks the program up on PATH
    /// itself.
    #[cfg(any(windows, test))]
    pub(crate) fn powershell(is_program: impl FnOnce(&str) -> bool) -> Shell {
        let program = if is_program("pwsh.exe") {
            "pwsh.exe"
        } else {
            "powershell.exe"
        };
        Shell {
            program: program.into(),
            args: vec!["-NoLogo".into()],
        }
    }

    /// The program's name, as `program_name` gives it. An idle terminal has it as its title.
    pub(crate) fn name(&self) -> &str {
        program_name(&self.program)
    }
}

/// The kind of shell a program is, which decides how a path is quoted for it
/// (`shell_quoting`) and which shell integration it gets (ADR 0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellKind {
    /// sh, bash, zsh and every other shell that isn't fish, PowerShell or cmd.
    Posix,
    /// fish, which reads quotes and escapes in its own way.
    Fish,
    /// PowerShell 7 (`pwsh`) and Windows PowerShell (`powershell`).
    PowerShell,
    /// The Windows command processor, `cmd`.
    Cmd,
}

impl ShellKind {
    /// The kind of the shell that `program` starts, from its name in any case.
    pub(crate) fn of_program(program: &str) -> ShellKind {
        match ShellName::of_program(program) {
            ShellName::PowerShell => ShellKind::PowerShell,
            ShellName::Cmd => ShellKind::Cmd,
            ShellName::Fish => ShellKind::Fish,
            ShellName::Zsh | ShellName::Bash | ShellName::Other => ShellKind::Posix,
        }
    }
}

/// The shell a program is by its file name, for the shells that Ruta treats apart: the ones
/// with shell integration (ADR 0005 and ADR 0013).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellName {
    Zsh,
    Bash,
    Fish,
    /// PowerShell 7 (`pwsh`) and Windows PowerShell (`powershell`).
    PowerShell,
    Cmd,
    /// Every other shell, such as sh, dash or nu.
    Other,
}

impl ShellName {
    /// The shell that `program` starts, from its name in any case.
    pub(crate) fn of_program(program: &str) -> ShellName {
        match program_name(program).to_ascii_lowercase().as_str() {
            "zsh" => ShellName::Zsh,
            "bash" => ShellName::Bash,
            "fish" => ShellName::Fish,
            "pwsh" | "powershell" => ShellName::PowerShell,
            "cmd" => ShellName::Cmd,
            _ => ShellName::Other,
        }
    }
}

/// The file name of `program` without an ending of `.exe` in any case, such as `zsh`, `pwsh`
/// or `PING`. Both separators count, so a Windows path reads the same everywhere. Windows
/// ignores the case of a file name, and its own programs are named in capitals, such as
/// `PING.EXE`.
pub(crate) fn program_name(program: &str) -> &str {
    let file_name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    file_name
        .len()
        .checked_sub(".exe".len())
        .filter(|&end| {
            file_name
                .get(end..)
                .is_some_and(|ending| ending.eq_ignore_ascii_case(".exe"))
        })
        .map_or(file_name, |end| &file_name[..end])
}

/// The files that `program` may be when a shell starts it on `platform`: the path itself
/// when it has a folder in it, else the name in each folder of `path`, the value of PATH.
/// Windows starts a program named without an ending from its `.exe` file, so there each
/// file without an ending is followed by its `.exe` file.
pub(crate) fn program_files(program: &str, path: &OsStr, platform: Platform) -> Vec<PathBuf> {
    let program = Path::new(program);
    let with_folder = (program.components().count() > 1).then(|| program.to_path_buf());
    let in_path = with_folder
        .is_none()
        .then(|| std::env::split_paths(path).map(|folder| folder.join(program)))
        .into_iter()
        .flatten();
    with_folder
        .into_iter()
        .chain(in_path)
        .flat_map(|file| {
            let exe = (platform == Platform::Windows && file.extension().is_none())
                .then(|| file.with_extension("exe"));
            std::iter::once(file).chain(exe)
        })
        .collect()
}

#[cfg(test)]
mod tests;
