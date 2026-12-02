use super::*;

fn scanned(reads: &[&[u8]]) -> Option<PathBuf> {
    let mut scanner = FolderScanner::default();
    reads
        .iter()
        .fold(None, |last, read| scanner.scan(read).or(last))
}

#[test]
fn an_osc_9_9_sequence_reports_the_windows_folder_in_its_quotes() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;\"C:\\Users\\jan\\code\"\x1b\\PS C:\\Users\\jan\\code> "]),
        Some(PathBuf::from(r"C:\Users\jan\code"))
    );
}

#[test]
fn an_osc_9_9_sequence_reports_a_folder_without_quotes() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;C:\\Windows\x1b\\C:\\Windows>"]),
        Some(PathBuf::from(r"C:\Windows"))
    );
}

#[test]
fn an_osc_7_sequence_reports_its_path_percent_decoded() {
    assert_eq!(
        scanned(&[b"\x1b]7;file://studio.local/Users/jan/My%20Code/%C3%A5r\x07$ "]),
        Some(PathBuf::from("/Users/jan/My Code/år"))
    );
}

#[test]
fn an_osc_7_path_that_starts_with_a_drive_reports_the_drive_first() {
    assert_eq!(
        scanned(&[b"\x1b]7;file://desktop/C:/Users/jan\x1b\\"]),
        Some(PathBuf::from("C:/Users/jan"))
    );
}

#[test]
fn a_sequence_split_across_two_reads_reports_its_folder_wherever_the_split_falls() {
    let output: &[u8] =
        b"text\x1b]9;9;\"C:\\Users\\jan\"\x1b\\PS> \x1b]7;file:///tmp/a%20b\x1b\\$ ";
    for split in 0..=output.len() {
        let (first, second) = output.split_at(split);
        assert_eq!(
            scanned(&[first, second]),
            Some(PathBuf::from("/tmp/a b")),
            "split at {split}"
        );
    }
}

#[test]
fn titles_notifications_other_urls_and_plain_text_report_nothing() {
    assert_eq!(
        scanned(&[
            b"\x1b]0;vim\x07\x1b]9;build done\x07\x1b]7;https://example.com/\x07",
            b"\x1b]9;9;\"\"\x1b\\\x1b[1mbold ] 9;9;C:\\ \x1b]7;file://host\x07",
        ]),
        None
    );
}

#[test]
fn a_sequence_that_an_escape_cuts_off_reports_nothing_and_the_next_one_still_reports() {
    assert_eq!(
        scanned(&[b"\x1b]9;9;C:\\cut\x1b[0m\x1b]9;9;C:\\cut\x1b]9;9;D:\\work\x07"]),
        Some(PathBuf::from(r"D:\work"))
    );
}

#[test]
fn a_sequence_longer_than_any_path_reports_nothing_and_the_next_one_still_reports() {
    let long = format!("\x1b]9;9;C:\\{}\x07", "a".repeat(100_000));
    assert_eq!(scanned(&[long.as_bytes()]), None);
    assert_eq!(
        scanned(&[long.as_bytes(), b"\x1b]9;9;C:\\short\x07"]),
        Some(PathBuf::from(r"C:\short"))
    );
}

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
