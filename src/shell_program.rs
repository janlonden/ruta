//! The program a terminal runs and the kind of shell it is, from the program's file name.
//! This module is in the pure core, and `pty` in the edge finds the login shell.

/// The program a terminal runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shell {
    /// The path or the name of the program.
    pub(crate) program: String,
    /// The arguments after the program.
    pub(crate) args: Vec<String>,
}

impl Shell {
    /// The program's name, as `program_name` gives it. An idle terminal has it as its title.
    pub(crate) fn name(&self) -> &str {
        program_name(&self.program)
    }
}

/// The kind of shell a program is, which decides how a path is quoted for it
/// (`shell_quoting`) and which shell integration it gets (ADR 0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellKind {
    /// sh, bash, zsh, fish and every other shell that isn't PowerShell or cmd.
    Posix,
    /// PowerShell 7 (`pwsh`) and Windows PowerShell (`powershell`).
    PowerShell,
    /// The Windows command processor, `cmd`.
    Cmd,
}

impl ShellKind {
    /// The kind of the shell that `program` starts, from its name in any case.
    pub(crate) fn of_program(program: &str) -> ShellKind {
        match program_name(program).to_ascii_lowercase().as_str() {
            "pwsh" | "powershell" => ShellKind::PowerShell,
            "cmd" => ShellKind::Cmd,
            _ => ShellKind::Posix,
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

#[cfg(test)]
mod tests;
