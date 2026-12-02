use super::*;

#[test]
fn powershell_gets_a_script_that_wraps_its_prompt_after_the_profile() {
    let expected = Integration::Arguments(vec![
        "-NoExit".into(),
        "-Command".into(),
        Integration::POWERSHELL_SCRIPT.into(),
    ]);
    for program in [
        "pwsh.exe",
        "powershell.exe",
        r"C:\Program Files\PowerShell\7\pwsh.exe",
        "PowerShell.EXE",
        "pwsh",
    ] {
        assert_eq!(
            Integration::for_shell(program, &["-NoLogo".into()], None),
            expected,
            "{program}"
        );
    }
}

#[test]
fn cmd_gets_a_prompt_that_reports_the_folder_before_the_users_prompt() {
    assert_eq!(
        Integration::for_shell(r"C:\Windows\System32\CMD.EXE", &[], Some("$T $P$G")),
        Integration::Prompt("$e]9;9;$P$e\\$T $P$G".into())
    );
}

#[test]
fn cmd_without_a_prompt_of_the_users_gets_the_default_one_after_the_report() {
    for prompt in [None, Some("")] {
        assert_eq!(
            Integration::for_shell("cmd", &[], prompt),
            Integration::Prompt("$e]9;9;$P$e\\$P$G".into())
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
            Integration::for_shell(program, &[], Some("$P$G")),
            Integration::None,
            "{program}"
        );
    }
}

/// The integration of pwsh started with `arguments`.
fn pwsh_with(arguments: &[&str]) -> Integration {
    let arguments: Vec<String> = arguments.iter().map(|&argument| argument.into()).collect();
    Integration::for_shell("pwsh.exe", &arguments, None)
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
        assert_eq!(pwsh_with(arguments), Integration::None, "{arguments:?}");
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
        assert_eq!(pwsh_with(arguments), Integration::None, "{arguments:?}");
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
        &["-commandw", "Get-Date"],
        &["-commands", "Get-Date"],
        &["-ecx", "Get-Date"],
        &["-"],
        &["command"],
    ] {
        assert_ne!(pwsh_with(arguments), Integration::None, "{arguments:?}");
    }
}
