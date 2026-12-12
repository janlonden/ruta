use super::*;

/// The integration of `program` started with `arguments` on Linux, in an environment of
/// `variables`, without the startup files of zsh, bash and fish.
fn for_shell(program: &str, arguments: &[&str], variables: &[(&str, &str)]) -> IntegrationStart {
    integration(program, arguments, variables, None, Platform::Linux)
}

/// The folder of the startup files in the tests that have them.
const STARTUP_FILES_FOLDER: &str = "/state/shell-hosts/0f.shell-integration";

/// The integration of `program` started with `arguments` on Linux, in an environment of
/// `variables`, with the startup files in `STARTUP_FILES_FOLDER`.
fn with_startup_files(
    program: &str,
    arguments: &[&str],
    variables: &[(&str, &str)],
) -> IntegrationStart {
    with_startup_files_on(Platform::Linux, program, arguments, variables)
}

/// Like `with_startup_files`, on `platform`.
fn with_startup_files_on(
    platform: Platform,
    program: &str,
    arguments: &[&str],
    variables: &[(&str, &str)],
) -> IntegrationStart {
    integration(
        program,
        arguments,
        variables,
        Some(Path::new(STARTUP_FILES_FOLDER)),
        platform,
    )
}

fn integration(
    program: &str,
    arguments: &[&str],
    variables: &[(&str, &str)],
    startup_files: Option<&Path>,
    platform: Platform,
) -> IntegrationStart {
    let arguments: Vec<String> = arguments.iter().map(|&argument| argument.into()).collect();
    IntegrationStart::for_shell(program, &arguments, startup_files, platform, |name| {
        variables
            .iter()
            .find(|(variable, _)| *variable == name)
            .map(|(_, value)| (*value).into())
    })
}

/// The integration that sets cmd's `PROMPT` to `value`.
fn prompt(value: &str) -> IntegrationStart {
    IntegrationStart::with_variables([("PROMPT".into(), value.into())])
}

#[test]
fn powershell_gets_a_script_that_wraps_its_prompt_after_the_profile() {
    let expected = IntegrationStart {
        trailing: vec![
            "-NoExit".into(),
            "-Command".into(),
            IntegrationStart::POWERSHELL_SCRIPT.into(),
        ],
        ..IntegrationStart::default()
    };
    for program in [
        "pwsh.exe",
        "powershell.exe",
        r"C:\Program Files\PowerShell\7\pwsh.exe",
        "PowerShell.EXE",
        "pwsh",
    ] {
        assert_eq!(for_shell(program, &["-NoLogo"], &[]), expected, "{program}");
    }
}

#[test]
fn the_powershell_script_prints_the_folder_and_the_osc_133_marks_and_has_no_double_quotes() {
    let script = IntegrationStart::POWERSHELL_SCRIPT;
    for sequence in ["]9;9;", "]133;A", "]133;C", "]133;D;"] {
        assert!(script.contains(sequence), "{sequence}");
    }
    assert!(!script.contains('"'));
}

#[test]
fn the_powershell_script_reads_its_first_line_from_the_variable_and_takes_it_out() {
    let script = IntegrationStart::POWERSHELL_SCRIPT;
    let variable = IntegrationStart::POWERSHELL_FIRST_LINE;
    assert!(script.contains(&format!("$env:{variable};")));
    assert!(script.contains(&format!("Remove-Item env:{variable} ")));
}

#[test]
fn cmd_gets_a_prompt_that_reports_the_folder_before_the_users_prompt() {
    assert_eq!(
        for_shell(
            r"C:\Windows\System32\CMD.EXE",
            &[],
            &[("PROMPT", "$T $P$G")]
        ),
        prompt("$e]9;9;$P$e\\$T $P$G")
    );
}

#[test]
fn cmd_without_a_prompt_of_the_users_gets_the_default_one_after_the_report() {
    for variables in [&[][..], &[("PROMPT", "")]] {
        assert_eq!(
            for_shell("cmd", &[], variables),
            prompt("$e]9;9;$P$e\\$P$G")
        );
    }
}

#[test]
fn other_shells_get_no_integration() {
    for program in [
        r"C:\Program Files\Git\bin\bash.exe",
        "nu.exe",
        "/bin/zsh",
        "cmdx.exe",
    ] {
        assert_eq!(
            for_shell(program, &[], &[("PROMPT", "$P$G")]),
            IntegrationStart::default(),
            "{program}"
        );
    }
}

/// The integration of pwsh started with `arguments`.
fn pwsh_with(arguments: &[&str]) -> IntegrationStart {
    for_shell("pwsh.exe", arguments, &[])
}

#[test]
fn powershell_that_runs_the_users_own_command_or_file_gets_no_integration() {
    for arguments in [
        &["-NoLogo", "-Command", "Import-Module posh-git"][..],
        &["-NoExit", "-command", "cd ~"],
        &["-c", "Get-Date"],
        &["-NoProfile", "-File", r"C:\Users\jan\start.ps1"],
        &["-f", "start.ps1", "-Verbose"],
    ] {
        assert_eq!(
            pwsh_with(arguments),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

#[test]
fn powershell_whose_first_argument_is_no_parameter_runs_it_and_gets_no_integration() {
    for arguments in [
        &["-NoLogo", r"C:\s\start.ps1"][..],
        &[r"C:\s\start.ps1", "-Verbose"],
        &["command"],
        &["-WorkingDirectory", r"C:\Users\jan", "start.ps1"],
        &["-ExecutionPolicy", "Bypass", "-NoProfile", "Get-Date"],
    ] {
        assert_eq!(
            pwsh_with(arguments),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

#[test]
fn powershell_reads_any_prefix_of_a_parameter_from_its_shortest_unambiguous_one() {
    for arguments in [
        &["-com", "Get-Date"][..],
        &["-COMMAN", "Get-Date"],
        &["-fil", "start.ps1"],
        &["-e", "RwBlAHQALQBEAGEAdABlAA=="],
        &["-ec", "RwBlAHQALQBEAGEAdABlAA=="],
        &["-Encoded", "RwBlAHQALQBEAGEAdABlAA=="],
        &["-EncodedCommand", "RwBlAHQALQBEAGEAdABlAA=="],
        &["-cwa", "Write-Output $args", "one"],
        &["-CommandWithArgs", "Write-Output $args", "one"],
        &["--command", "Get-Date"],
        &["/Command", "Get-Date"],
    ] {
        assert_eq!(
            pwsh_with(arguments),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

#[test]
fn powershell_with_other_parameters_gets_its_integration() {
    for arguments in [
        &["-NoLogo", "-NoProfile"][..],
        &["-ExecutionPolicy", "Bypass"],
        &["-ex", "Bypass"],
        &["-ep", "Bypass"],
        &["-wd", r"C:\Users\jan"],
        &["-WorkingDirectory", r"C:\Users\jan", "-NoLogo"],
        &["-wo", r"C:\Users\jan"],
        &["-WindowStyle", "Maximized"],
        &["-o", "Text", "-inp", "Text"],
        &["-ConfigurationName", "Restricted"],
        &["-SettingsFile", r"C:\Users\jan\settings.json"],
        &["-CustomPipeName", "ruta"],
        &["-PSConsoleFile", r"C:\Users\jan\console.psc1"],
        &["-Version", "5.1"],
        &["-commandw"],
        &["-commands"],
        &["-ecx"],
        &["-"],
    ] {
        assert_ne!(
            pwsh_with(arguments),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

/// An integration that sets only `variables`.
fn variables(variables: &[(&str, &str)]) -> IntegrationStart {
    IntegrationStart::with_variables(
        variables
            .iter()
            .map(|&(name, value)| (name.into(), value.into())),
    )
}

#[test]
fn zsh_reads_ruta_s_folder_as_zdotdir_and_gets_the_users_zdotdir_back() {
    assert_eq!(
        with_startup_files("/bin/zsh", &["-l"], &[("ZDOTDIR", "/home/jan/.config/zsh")]),
        variables(&[
            ("ZDOTDIR", "/state/shell-hosts/0f.shell-integration/zsh"),
            ("RUTA_ZSH_ZDOTDIR", "/home/jan/.config/zsh"),
        ])
    );
}

#[test]
fn zsh_without_a_zdotdir_of_the_users_gets_none_to_restore() {
    assert_eq!(
        with_startup_files("/opt/homebrew/bin/zsh", &[], &[]),
        variables(&[("ZDOTDIR", "/state/shell-hosts/0f.shell-integration/zsh")])
    );
}

#[test]
fn zsh_that_reads_no_startup_files_and_fish_without_its_config_get_no_integration() {
    for (program, arguments) in [
        ("/bin/zsh", &["-f"][..]),
        ("/bin/zsh", &["--no-rcs"]),
        ("/bin/zsh", &["--norcs"]),
        ("/bin/zsh", &["-lf"]),
        ("fish", &["--no-config"]),
        ("fish", &["-N"]),
        ("/usr/bin/fish", &["-l", "-N"]),
    ] {
        assert_eq!(
            with_startup_files(program, arguments, &[]),
            IntegrationStart::default(),
            "{program} {arguments:?}"
        );
    }
}

#[test]
fn zsh_bash_and_fish_get_no_integration_without_the_startup_files() {
    for program in ["/bin/zsh", "/bin/bash", "/usr/bin/fish"] {
        assert_eq!(
            for_shell(program, &[], &[]),
            IntegrationStart::default(),
            "{program}"
        );
    }
}

/// The integration of bash in POSIX mode with `variables` after `ENV`.
fn bash_in_posix_mode(variables: &[(&str, &str)]) -> IntegrationStart {
    IntegrationStart {
        leading: vec!["--posix".into()],
        variables: std::iter::once((
            "ENV",
            "/state/shell-hosts/0f.shell-integration/bash/ruta.bash",
        ))
        .chain(variables.iter().copied())
        .map(|(name, value)| (name.into(), value.into()))
        .collect(),
        ..IntegrationStart::default()
    }
}

#[test]
fn bash_starts_in_posix_mode_to_read_ruta_s_file_and_learns_that_no_history_file_was_set() {
    assert_eq!(
        with_startup_files("/bin/bash", &["-l"], &[]),
        bash_in_posix_mode(&[("RUTA_BASH_INJECT", "histfile")])
    );
}

#[test]
fn bash_s_startup_file_learns_the_arguments_and_variables_that_change_what_bash_reads() {
    assert_eq!(
        with_startup_files(
            "/usr/local/bin/bash",
            &["--norc", "--noprofile", "--rcfile", "/home/jan/rc", "-i"],
            &[
                ("HISTFILE", "/home/jan/.history"),
                ("ENV", "/home/jan/.env")
            ],
        ),
        bash_in_posix_mode(&[
            ("RUTA_BASH_INJECT", "norc noprofile"),
            ("RUTA_BASH_ENV", "/home/jan/.env"),
            ("RUTA_BASH_RCFILE", "/home/jan/rc"),
        ])
    );
}

#[test]
fn bash_with_other_options_gets_its_integration() {
    for arguments in [
        &["--login"][..],
        &["-il"],
        &["-O", "extglob", "-l"],
        &["+O", "histappend"],
        &["-o", "vi"],
        &["--noediting", "-x"],
        &["--init-file", "/home/jan/rc"],
    ] {
        assert_ne!(
            with_startup_files("/usr/bin/bash", arguments, &[("HISTFILE", "h")]),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

#[test]
fn bash_that_runs_a_command_or_a_script_or_is_in_posix_mode_already_gets_no_integration() {
    for arguments in [
        &["-c", "echo hi"][..],
        &["-lc", "echo hi"],
        &["-l", "start.sh"],
        &["--posix"],
        &["-o", "posix"],
        &["-l", "-o", "posix"],
        &["--", "start.sh"],
    ] {
        assert_eq!(
            with_startup_files("/usr/bin/bash", arguments, &[]),
            IntegrationStart::default(),
            "{arguments:?}"
        );
    }
}

#[test]
fn the_bash_of_macos_gets_no_integration_and_another_bash_on_macos_does() {
    for program in ["/bin/bash", "bash"] {
        assert_eq!(
            with_startup_files_on(Platform::MacOs, program, &["-l"], &[]),
            IntegrationStart::default(),
            "{program}"
        );
    }
    assert_eq!(
        with_startup_files_on(Platform::MacOs, "/opt/homebrew/bin/bash", &["-l"], &[]),
        bash_in_posix_mode(&[("RUTA_BASH_INJECT", "histfile")])
    );
}

#[test]
fn fish_finds_ruta_s_file_through_the_first_data_folder_and_gets_the_users_folders_back() {
    assert_eq!(
        with_startup_files(
            "/usr/bin/fish",
            &["-l"],
            &[("XDG_DATA_DIRS", "/usr/share:/opt/share")]
        ),
        variables(&[
            (
                "XDG_DATA_DIRS",
                "/state/shell-hosts/0f.shell-integration:/usr/share:/opt/share"
            ),
            ("RUTA_FISH_XDG_DATA_DIRS", "/usr/share:/opt/share"),
        ])
    );
}

#[test]
fn fish_without_data_folders_of_the_users_keeps_the_default_ones_after_ruta_s() {
    assert_eq!(
        with_startup_files("fish", &[], &[]),
        variables(&[(
            "XDG_DATA_DIRS",
            "/state/shell-hosts/0f.shell-integration:/usr/local/share:/usr/share"
        )])
    );
    assert_eq!(
        with_startup_files("fish", &[], &[("XDG_DATA_DIRS", "")]),
        variables(&[
            (
                "XDG_DATA_DIRS",
                "/state/shell-hosts/0f.shell-integration:/usr/local/share:/usr/share"
            ),
            ("RUTA_FISH_XDG_DATA_DIRS", ""),
        ])
    );
}
