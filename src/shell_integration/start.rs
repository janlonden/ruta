//! What Ruta adds to a shell to start it with shell integration (ADR 0005). This module is in
//! the pure core. Only Windows shells get it, so the app builds it on Windows and the tests
//! check it everywhere.

use crate::shell_program::ShellKind;

/// What Ruta adds to a shell to start it with shell integration (ADR 0005).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Integration {
    /// Arguments after the shell's own.
    Arguments(Vec<String>),
    /// The value of cmd's `PROMPT` variable.
    Prompt(String),
    /// The shell gets no integration.
    None,
}

impl Integration {
    /// The script that PowerShell runs after the profile, with `-NoExit` so that it stays open.
    /// It wraps the prompt function so that each prompt prints its folder in OSC 9;9 first. A
    /// provider path that isn't a folder, such as `HKCU:\`, prints nothing. The original prompt
    /// runs first, because prompt tools read `$?` for the last command's result. The script has
    /// no double quotes, so the quoting of its argument can't break it.
    const POWERSHELL_SCRIPT: &str = "$global:RutaPrompt = $function:prompt; \
         function global:prompt { \
         $prompt = & $global:RutaPrompt; \
         $location = $executionContext.SessionState.Path.CurrentLocation; \
         if ($location.Provider.Name -ne 'FileSystem') { return $prompt }; \
         ('{0}]9;9;{1}{2}{1}{0}\\' -f [char]27, [char]34, $location.ProviderPath) + $prompt }";

    /// The prompt that cmd shows when the `PROMPT` variable is unset.
    const CMD_DEFAULT_PROMPT: &str = "$P$G";

    /// The integration of the shell that `program` starts with `arguments`, picked from the
    /// program's file name as its quoting is. `user_prompt` is the `PROMPT` variable that cmd
    /// would otherwise get. PowerShell whose arguments run a command or a file of the user's
    /// gets none, because those parameters take the rest of the command line.
    pub(crate) fn for_shell(
        program: &str,
        arguments: &[String],
        user_prompt: Option<&str>,
    ) -> Integration {
        match ShellKind::of_program(program) {
            ShellKind::PowerShell if arguments.iter().any(|argument| runs_users_own(argument)) => {
                Integration::None
            }
            ShellKind::PowerShell => Integration::Arguments(vec![
                "-NoExit".into(),
                "-Command".into(),
                Integration::POWERSHELL_SCRIPT.into(),
            ]),
            ShellKind::Cmd => {
                let user_prompt = user_prompt
                    .filter(|prompt| !prompt.is_empty())
                    .unwrap_or(Integration::CMD_DEFAULT_PROMPT);
                Integration::Prompt(format!("$e]9;9;$P$e\\{user_prompt}"))
            }
            ShellKind::Posix => Integration::None,
        }
    }
}

/// PowerShell's parameters that take the rest of the command line, each with the shortest
/// prefix that PowerShell reads as it. PowerShell reads any longer prefix of the name too.
const RUNS_USERS_OWN: [(&str, &str); 6] = [
    ("command", "c"),
    ("commandwithargs", "commandwithargs"),
    ("cwa", "cwa"),
    ("encodedcommand", "e"),
    ("ec", "ec"),
    ("file", "f"),
];

/// Whether `argument` is one of `RUNS_USERS_OWN`, in any case, as PowerShell reads it.
fn runs_users_own(argument: &str) -> bool {
    let Some(name) = parameter_name(argument) else {
        return false;
    };
    RUNS_USERS_OWN.iter().any(|(parameter, shortest)| {
        name.len() >= shortest.len()
            && parameter
                .get(..name.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(name))
    })
}

/// The name of a PowerShell parameter without the `-`, `--` or `/` in front, or `None` when
/// `argument` is no parameter. PowerShell takes the en, em and horizontal bar dashes for `-`.
fn parameter_name(argument: &str) -> Option<&str> {
    let is_dash = |character: char| matches!(character, '-' | '\u{2013}' | '\u{2014}' | '\u{2015}');
    let name = argument.strip_prefix(|character: char| is_dash(character) || character == '/')?;
    Some(name.strip_prefix(is_dash).unwrap_or(name))
}

#[cfg(test)]
mod tests;
