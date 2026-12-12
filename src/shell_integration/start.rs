//! What Ruta adds to a shell to start it with shell integration: arguments and variables for
//! pwsh, powershell and cmd on Windows (ADR 0005), and for zsh, bash and fish on macOS and
//! Linux, which read startup files of Ruta's (ADR 0013). This module is in the pure core. The
//! shell host writes the startup files and starts the shell.

use std::path::Path;

use crate::command::Platform;
use crate::shell_program::ShellName;

/// What Ruta adds to a shell to start it with shell integration. The default adds nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IntegrationStart {
    /// Arguments before the shell's own.
    pub(crate) leading: Vec<String>,
    /// Arguments after the shell's own.
    pub(crate) trailing: Vec<String>,
    /// Variables that the shell gets on top of the environment it inherits.
    pub(crate) variables: Vec<(String, String)>,
}

/// The startup files of zsh, bash and fish, each with its path in the folder of the startup
/// files that `IntegrationStart::for_shell` takes. Windows shells need none.
#[cfg(unix)]
pub(crate) const STARTUP_FILES: [(&str, &str); 3] = [
    (ZSH_STARTUP_FILE, include_str!("start/ruta.zsh")),
    (BASH_STARTUP_FILE, include_str!("start/ruta.bash")),
    (FISH_STARTUP_FILE, include_str!("start/ruta.fish")),
];

/// The folder of the startup files that zsh gets as `ZDOTDIR`.
const ZSH_FOLDER: &str = "zsh";
/// The file in `ZSH_FOLDER` that zsh reads first.
#[cfg(unix)]
const ZSH_STARTUP_FILE: &str = "zsh/.zshenv";
/// The file that bash in POSIX mode gets as `ENV`.
const BASH_STARTUP_FILE: &str = "bash/ruta.bash";
/// The file that fish reads with the vendor configuration of each folder in `XDG_DATA_DIRS`.
#[cfg(unix)]
const FISH_STARTUP_FILE: &str = "fish/vendor_conf.d/ruta.fish";
/// The folders that `XDG_DATA_DIRS` stands for when it is unset or empty (the XDG Base
/// Directory Specification).
const XDG_DATA_DIRS_DEFAULT: &str = "/usr/local/share:/usr/share";

impl IntegrationStart {
    /// The script that PowerShell runs after the profile, with `-NoExit` so that it stays open.
    /// It wraps the prompt function so that each prompt prints, before the user's prompt,
    /// `OSC 133 ; D` with the exit code of the command that ran since the last prompt, then
    /// `OSC 133 ; A`, then its folder in OSC 9;9. A provider path that isn't a folder, such as
    /// `HKCU:\`, prints no folder. A prompt after an empty line prints no `D` mark, which
    /// `Get-History` tells. The exit code is 0 when `$?` holds, 1 for an error of PowerShell's
    /// own, and else `$LASTEXITCODE`, which only a program sets (`docs/facts.md`, PowerShell).
    /// The wrapper reads `$?` first and sets it back before the user's prompt runs, because
    /// prompt tools such as oh-my-posh read it, and it leaves `$LASTEXITCODE` alone. Where
    /// `PSReadLine` reads the command line, `OSC 133 ; C` follows a line that isn't blank.
    ///
    /// A line in the variable `POWERSHELL_FIRST_LINE` is the shell's first command line, in
    /// place of one that Ruta would type: pwsh shows its first prompt before `PSReadLine`
    /// reads keys, and a line typed in between doesn't run (`docs/facts.md`, PowerShell). The
    /// script takes the variable out of the environment, so no program that the shell starts
    /// gets it. The first read of a line shows the line after the prompt and returns it
    /// without reading keys. `PSReadLine` has no history until its first read, so the script
    /// appends the line to `PSReadLine`'s history file, which that first read loads. With
    /// `HistorySaveStyle` set to `SaveNothing` it writes nothing, because `PSReadLine` then
    /// loads the shell's own history, which holds the line. Without `PSReadLine` the first read is the script's own, and it removes itself
    /// once it has returned the line, so pwsh reads the next line itself.
    ///
    /// The script has no double quotes, so the quoting of its argument can't break it.
    const POWERSHELL_SCRIPT: &str = "$global:RutaPrompt = $function:prompt; \
         $global:RutaHistory = -1; \
         $global:RutaError = $Error | Select-Object -First 1; \
         $global:RutaFirstLine = $env:RUTA_FIRST_LINE; \
         Remove-Item env:RUTA_FIRST_LINE -ErrorAction Ignore; \
         $global:RutaReadLine = $function:PSConsoleHostReadLine; \
         if ($global:RutaReadLine -or $global:RutaFirstLine) { \
         function global:PSConsoleHostReadLine { \
         if ($global:RutaFirstLine) { \
         $line = $global:RutaFirstLine; \
         $global:RutaFirstLine = $null; \
         [Console]::WriteLine($line); \
         $options = if (Get-Module PSReadLine) { Get-PSReadLineOption }; \
         if ($options -and $options.HistorySaveStyle -ne 'SaveNothing') { \
         $null = New-Item -ItemType Directory -Force -ErrorAction Ignore \
         -Path (Split-Path $options.HistorySavePath); \
         Add-Content -LiteralPath $options.HistorySavePath -Value $line -ErrorAction Ignore }; \
         if (-not $global:RutaReadLine) { Remove-Item function:PSConsoleHostReadLine } } \
         else { $line = & $global:RutaReadLine }; \
         if ($line -match '\\S') { [Console]::Write('{0}]133;C{0}\\' -f [char]27) }; \
         $line } }; \
         function global:prompt { \
         $ok = $global:?; \
         Set-StrictMode -Off; \
         $exit = $global:LASTEXITCODE; \
         $history = Get-History -Count 1 | ForEach-Object Id; \
         $marks = ''; \
         if ($global:RutaHistory -ne -1 -and $history -ne $global:RutaHistory) { \
         $last = $Error[0]; \
         $code = if ($ok) { 0 } \
         elseif ($null -ne $last -and -not [object]::ReferenceEquals($last, $global:RutaError) \
         -and $last.FullyQualifiedErrorId -notlike 'NativeCommandError*' \
         -and $last.FullyQualifiedErrorId -ne 'ProgramExitedWithNonZeroCode') { 1 } \
         elseif ($exit -is [int] -and $exit -ne 0) { $exit } else { 1 }; \
         $marks = '{0}]133;D;{1}{0}\\' -f [char]27, $code }; \
         $global:RutaHistory = $history; \
         $marks += '{0}]133;A{0}\\' -f [char]27; \
         $location = $executionContext.SessionState.Path.CurrentLocation; \
         if ($location.Provider.Name -eq 'FileSystem') { \
         $marks += '{0}]9;9;{1}{2}{1}{0}\\' -f [char]27, [char]34, $location.ProviderPath }; \
         if (-not $ok) { Write-Error 'failed' -ErrorAction Ignore }; \
         $prompt = & $global:RutaPrompt; \
         $global:RutaError = $Error[0]; \
         $marks + $prompt }";

    /// The variable whose line pwsh and powershell with integration run as their first command
    /// line. `POWERSHELL_SCRIPT` names it.
    pub(crate) const POWERSHELL_FIRST_LINE: &str = "RUTA_FIRST_LINE";

    /// Whether the shell that `program` starts with `arguments` runs `POWERSHELL_SCRIPT` when
    /// it has shell integration: PowerShell whose arguments don't run a command or a file of
    /// the user's, which take the rest of the command line.
    pub(crate) fn runs_powershell_script(program: &str, arguments: &[String]) -> bool {
        ShellName::of_program(program) == ShellName::PowerShell && !runs_users_own(arguments)
    }

    /// The variable that holds cmd's prompt.
    const CMD_PROMPT: &str = "PROMPT";

    /// The prompt that cmd shows when the `PROMPT` variable is unset.
    const CMD_DEFAULT_PROMPT: &str = "$P$G";

    /// The integration of the shell that `program` starts with `arguments` on `platform`,
    /// picked from the program's file name as its quoting is. `variable` gives a variable of the environment
    /// that the shell would otherwise get, such as cmd's `PROMPT` or zsh's `ZDOTDIR`.
    /// `startup_files` is the folder that holds `STARTUP_FILES`, and zsh, bash and fish get
    /// no integration without it. PowerShell whose arguments run a command or a file of the
    /// user's gets none (`runs_powershell_script`).
    pub(crate) fn for_shell(
        program: &str,
        arguments: &[String],
        startup_files: Option<&Path>,
        platform: Platform,
        variable: impl Fn(&str) -> Option<String>,
    ) -> IntegrationStart {
        let shell = ShellName::of_program(program);
        let startup_files = startup_files.and_then(Path::to_str);
        match (shell, startup_files) {
            (ShellName::PowerShell, _)
                if !IntegrationStart::runs_powershell_script(program, arguments) =>
            {
                IntegrationStart::default()
            }
            (ShellName::PowerShell, _) => IntegrationStart {
                trailing: vec![
                    "-NoExit".into(),
                    "-Command".into(),
                    IntegrationStart::POWERSHELL_SCRIPT.into(),
                ],
                ..IntegrationStart::default()
            },
            (ShellName::Cmd, _) => {
                let user_prompt = variable(IntegrationStart::CMD_PROMPT)
                    .filter(|prompt| !prompt.is_empty())
                    .unwrap_or_else(|| IntegrationStart::CMD_DEFAULT_PROMPT.into());
                IntegrationStart::with_variables([(
                    IntegrationStart::CMD_PROMPT.into(),
                    format!("$e]9;9;$P$e\\{user_prompt}"),
                )])
            }
            (ShellName::Zsh, Some(folder)) if !has_option(arguments, 'f', &ZSH_NO_RCS) => {
                IntegrationStart::with_variables(
                    std::iter::once(("ZDOTDIR".into(), format!("{folder}/{ZSH_FOLDER}"))).chain(
                        variable("ZDOTDIR").map(|zdotdir| ("RUTA_ZSH_ZDOTDIR".into(), zdotdir)),
                    ),
                )
            }
            (ShellName::Bash, Some(folder)) if !is_bash_of_macos(program, platform) => {
                BashStart::of(arguments)
                    .map_or_default(|start| start.integration(folder, &variable))
            }
            (ShellName::Fish, Some(folder)) if !has_option(arguments, 'N', &FISH_NO_CONFIG) => {
                let user_folders = variable("XDG_DATA_DIRS");
                let rest = user_folders
                    .as_deref()
                    .filter(|folders| !folders.is_empty())
                    .unwrap_or(XDG_DATA_DIRS_DEFAULT);
                IntegrationStart::with_variables(
                    std::iter::once(("XDG_DATA_DIRS".into(), format!("{folder}:{rest}"))).chain(
                        user_folders.map(|folders| ("RUTA_FISH_XDG_DATA_DIRS".into(), folders)),
                    ),
                )
            }
            (ShellName::Zsh | ShellName::Bash | ShellName::Fish | ShellName::Other, _) => {
                IntegrationStart::default()
            }
        }
    }

    /// An integration that only sets `variables`.
    fn with_variables(variables: impl IntoIterator<Item = (String, String)>) -> IntegrationStart {
        IntegrationStart {
            variables: variables.into_iter().collect(),
            ..IntegrationStart::default()
        }
    }
}

/// The long forms of zsh's `-f`, which reads no startup file but `/etc/zshenv`. zsh turns the
/// `-` in a long option into `_`, and ignores `_` in an option's name.
const ZSH_NO_RCS: [&str; 3] = ["--no-rcs", "--norcs", "--no_rcs"];

/// The long form of fish's `-N`, which reads no configuration file.
const FISH_NO_CONFIG: [&str; 1] = ["--no-config"];

/// Whether `arguments` have the short option `letter`, alone or in a group such as `-lf`, or
/// one of the long options `long`. A shell that reads no startup file reads none of Ruta's
/// either, so the variables that lead the shell to Ruta's file would stay set for each
/// program that it starts.
fn has_option(arguments: &[String], letter: char, long: &[&str]) -> bool {
    arguments.iter().any(|argument| {
        long.contains(&argument.as_str())
            || argument
                .strip_prefix('-')
                .is_some_and(|letters| !letters.starts_with('-') && letters.contains(letter))
    })
}

/// Whether `program` on `platform` may be macOS's own bash, which is bash 3.2. bash 3.2 in
/// POSIX mode reads its usual startup files and not the file that `ENV` names, so it would
/// stay in POSIX mode without integration. A bash named without a folder may be that one.
fn is_bash_of_macos(program: &str, platform: Platform) -> bool {
    platform == Platform::MacOs && (program == "/bin/bash" || !program.contains('/'))
}

/// What the bash startup file must know of bash's arguments to read the startup files that
/// bash would have read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct BashStart<'a> {
    /// `--norc`: no bashrc.
    norc: bool,
    /// `--noprofile`: no profile at a login.
    noprofile: bool,
    /// The file of `--rcfile` or `--init-file`, which bash reads in place of `~/.bashrc`.
    rcfile: Option<&'a str>,
}

impl<'a> BashStart<'a> {
    /// What bash started with `arguments` reads, or `None` when it gets no integration: when
    /// it runs a command (`-c`) or a script, which leaves it without a prompt, or is in POSIX
    /// mode already (`--posix` or `-o posix`).
    fn of(arguments: &'a [String]) -> Option<BashStart<'a>> {
        match arguments {
            [] => Some(BashStart::default()),
            [option, file, rest @ ..] if option == "--rcfile" || option == "--init-file" => {
                BashStart::of(rest).map(|start| BashStart {
                    rcfile: Some(file),
                    ..start
                })
            }
            // `-o posix` puts bash in POSIX mode, as `--posix` does.
            [option, name, ..] if option == "-o" && name == "posix" => None,
            // `-o` and `-O` take the name of an option.
            [option, _, rest @ ..] if matches!(option.as_str(), "-o" | "+o" | "-O" | "+O") => {
                BashStart::of(rest)
            }
            [argument, rest @ ..] => match argument.as_str() {
                "--posix" | "--" => None,
                "--norc" => BashStart::of(rest).map(|start| BashStart {
                    norc: true,
                    ..start
                }),
                "--noprofile" => BashStart::of(rest).map(|start| BashStart {
                    noprofile: true,
                    ..start
                }),
                long if long.starts_with("--") => BashStart::of(rest),
                short if short.starts_with(['-', '+']) && !short.contains('c') => {
                    BashStart::of(rest)
                }
                _ => None,
            },
        }
    }

    /// The integration of bash that reads the startup file in `folder`, where `variable`
    /// gives a variable of bash's environment.
    fn integration(
        &self,
        folder: &str,
        variable: &impl Fn(&str) -> Option<String>,
    ) -> IntegrationStart {
        let flags: Vec<&str> = [
            (variable("HISTFILE").is_none(), "histfile"),
            (self.norc, "norc"),
            (self.noprofile, "noprofile"),
        ]
        .into_iter()
        .filter_map(|(is_set, flag)| is_set.then_some(flag))
        .collect();
        let variables = [
            Some(("ENV".into(), format!("{folder}/{BASH_STARTUP_FILE}"))),
            Some(("RUTA_BASH_INJECT".into(), flags.join(" "))),
            variable("ENV").map(|env| ("RUTA_BASH_ENV".into(), env)),
            self.rcfile
                .map(|rcfile| ("RUTA_BASH_RCFILE".into(), rcfile.into())),
        ];
        IntegrationStart {
            leading: vec!["--posix".into()],
            variables: variables.into_iter().flatten().collect(),
            ..IntegrationStart::default()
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

/// PowerShell's parameters that take a value, each with the shortest prefix that PowerShell
/// reads as it: those of pwsh 7 (`CommandLineParameterParser.cs` in PowerShell's source), and
/// `-PSConsoleFile` and `-Version` of Windows PowerShell 5.1. pwsh 7's `-Version` takes none,
/// but it prints the version and exits, so its integration doesn't matter.
const TAKES_A_VALUE: [(&str, &str); 17] = [
    ("configurationfile", "configurationfile"),
    ("configurationname", "config"),
    ("custompipename", "cus"),
    ("windowstyle", "w"),
    ("outputformat", "o"),
    ("of", "of"),
    ("inputformat", "inp"),
    ("if", "if"),
    ("executionpolicy", "ex"),
    ("ep", "ep"),
    ("encodedarguments", "encodeda"),
    ("ea", "ea"),
    ("settingsfile", "settings"),
    ("workingdirectory", "wo"),
    ("wd", "wd"),
    ("psconsolefile", "psc"),
    ("version", "v"),
];

/// Whether PowerShell started with `arguments` runs a command or a file of the user's, which
/// takes the rest of the command line: with one of `RUNS_USERS_OWN`, or with a first argument
/// that is no parameter, which pwsh 7 runs as `-File` and Windows PowerShell 5.1 as
/// `-Command`. The value of a parameter of `TAKES_A_VALUE` is no first argument.
fn runs_users_own(arguments: &[String]) -> bool {
    let Some((argument, rest)) = arguments.split_first() else {
        return false;
    };
    match parameter_name(argument) {
        None => true,
        Some(name) if is_one_of(name, &RUNS_USERS_OWN) => true,
        Some(name) if is_one_of(name, &TAKES_A_VALUE) => {
            runs_users_own(rest.get(1..).unwrap_or_default())
        }
        Some(_) => runs_users_own(rest),
    }
}

/// Whether the parameter `name` is one of `parameters`, in any case, as PowerShell reads it.
fn is_one_of(name: &str, parameters: &[(&str, &str)]) -> bool {
    parameters.iter().any(|(parameter, shortest)| {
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
