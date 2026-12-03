use super::*;

/// The answer to GitHub's latest-release request, with the fields Ruta reads.
fn release(tag: &str) -> String {
    format!(
        r#"{{"tag_name": "{tag}", "html_url": "https://github.com/janlonden/ruta/releases/tag/{tag}", "draft": false}}"#
    )
}

#[test]
fn a_newer_tag_is_an_update_with_its_version_and_page() {
    assert_eq!(update(&release("v0.4.0"), "0.3.0"), Some(Update::example()));
}

#[test]
fn the_running_version_is_no_update() {
    assert_eq!(update(&release("v0.3.0"), "0.3.0"), None);
}

#[test]
fn an_older_tag_is_no_update() {
    assert_eq!(update(&release("v0.2.9"), "0.3.0"), None);
    assert_eq!(update(&release("v0.3.0"), "1.0.0"), None);
}

#[test]
fn the_versions_compare_part_by_part_as_numbers() {
    assert!(update(&release("v0.10.0"), "0.9.0").is_some());
    assert!(update(&release("v0.3.10"), "0.3.9").is_some());
    assert!(update(&release("v1.0.0"), "0.99.99").is_some());
    assert_eq!(update(&release("v0.9.0"), "0.10.0"), None);
}

#[test]
fn a_tag_without_a_v_names_the_same_version() {
    assert_eq!(
        update(&release("0.4.0"), "0.3.0").map(|update| update.version),
        Some("0.4.0".into())
    );
    assert_eq!(update(&release("0.3.0"), "0.3.0"), None);
}

#[test]
fn a_tag_with_a_prerelease_suffix_or_other_text_is_no_update() {
    for tag in [
        "v0.4.0-beta.1",
        "v0.4.0+build",
        "v0.4",
        "v0.4.0.1",
        "v0..4",
        "v0.+4.0",
        "v 0.4.0",
        "release-0.4.0",
        "latest",
        "",
    ] {
        assert_eq!(update(&release(tag), "0.3.0"), None, "{tag}");
    }
}

#[test]
fn an_answer_without_a_tag_is_no_update() {
    for json in [
        r#"{"html_url": "https://github.com/janlonden/ruta/releases/tag/v0.4.0"}"#,
        r#"{"message": "Not Found", "documentation_url": "https://docs.github.com/rest"}"#,
        r#"{"tag_name": null, "html_url": "https://github.com/janlonden/ruta/releases/tag/v0.4.0"}"#,
        r#"{"tag_name": "v0.4.0"}"#,
        "",
        "<html>",
    ] {
        assert_eq!(update(json, "0.3.0"), None, "{json}");
    }
}

#[test]
fn a_running_version_that_does_not_parse_has_no_update() {
    assert_eq!(update(&release("v0.4.0"), "0.4.0-dev"), None);
}

#[test]
fn only_an_installed_ruta_with_the_key_on_checks() {
    assert_eq!(Build::Installed.checks(true), Checks::On);
    assert_eq!(Build::Installed.checks(false), Checks::Off);
    assert_eq!(Build::FromSource.checks(true), Checks::FromSource);
    assert_eq!(Build::FromSource.checks(false), Checks::Off);
}

#[test]
fn a_reload_that_turns_the_checks_on_checks_at_once() {
    assert_eq!(Checks::On.reload(false), Reload::StartChecks);
}

#[test]
fn a_reload_that_keeps_the_checks_on_leaves_them_running() {
    assert_eq!(Checks::On.reload(true), Reload::Keep);
}

#[test]
fn a_reload_that_turns_the_checks_off_stops_them_and_takes_away_the_update() {
    assert_eq!(Checks::Off.reload(true), Reload::TurnOff);
    assert_eq!(Checks::Off.reload(false), Reload::TurnOff);
}

#[test]
fn a_reload_of_a_build_from_source_never_starts_the_checks() {
    assert_eq!(Checks::FromSource.reload(false), Reload::Keep);
}

#[test]
fn only_an_installed_ruta_watches_its_program_file() {
    assert!(Build::Installed.watches_program_file());
    assert!(!Build::FromSource.watches_program_file());
}

#[test]
fn a_build_without_the_release_flag_is_from_source() {
    // The tests build without the flag that `.github/workflows/release.yml` sets.
    assert_eq!(Build::CURRENT, Build::FromSource);
}

#[test]
fn the_about_dialog_names_the_running_version_and_an_update() {
    assert_eq!(about("0.3.0", None), "Version 0.3.0");
    let update = update(&release("v0.4.0"), "0.3.0");
    assert_eq!(
        about("0.3.0", update.as_ref()),
        "Version 0.3.0\n\nRuta 0.4.0 is available."
    );
}

#[test]
fn the_update_pill_names_the_updates_version() {
    let update = update(&release("v0.4.0"), "0.3.0").unwrap();
    assert_eq!(update.pill_label(), "Update 0.4.0");
}

/// The program file at launch in the tests of the comparison.
fn at_launch() -> ProgramFile {
    ProgramFile {
        modified: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000),
        size: 4_000,
    }
}

#[test]
fn the_same_time_and_size_are_no_change_of_the_program_file() {
    assert!(!at_launch().has_changed(Some(&at_launch())));
}

#[test]
fn a_different_time_or_size_is_a_change_of_the_program_file() {
    let later = ProgramFile {
        modified: at_launch().modified + std::time::Duration::from_secs(1),
        ..at_launch()
    };
    let larger = ProgramFile {
        size: 4_001,
        ..at_launch()
    };
    assert!(at_launch().has_changed(Some(&later)));
    assert!(at_launch().has_changed(Some(&larger)));
}

#[test]
fn a_missing_program_file_is_no_change_because_an_install_may_be_putting_it_in_place() {
    assert!(!at_launch().has_changed(None));
}

#[test]
fn a_restart_starts_the_app_bundle_that_holds_the_program_file() {
    assert_eq!(
        restart_path(Path::new("/Applications/Ruta.app/Contents/MacOS/ruta")),
        Path::new("/Applications/Ruta.app")
    );
}

#[test]
fn a_restart_outside_an_app_bundle_starts_the_program_file() {
    for program in [
        "/home/jan/.local/bin/ruta",
        "/opt/Contents/MacOS/ruta",
        "/Applications/Ruta.app/Contents/ruta",
    ] {
        assert_eq!(restart_path(Path::new(program)), Path::new(program));
    }
}

#[test]
fn a_changed_program_file_offers_a_restart_in_place_of_the_install() {
    let update = update(&release("v0.4.0"), "0.3.0").unwrap();
    assert_eq!(offer(None, false, Checks::On), None);
    assert_eq!(
        offer(Some(&update), false, Checks::On),
        Some(Offer::Install(&update))
    );
    assert_eq!(offer(None, true, Checks::On), Some(Offer::Restart(None)));
    assert_eq!(
        offer(Some(&update), true, Checks::On),
        Some(Offer::Restart(Some(&update)))
    );
}

#[test]
fn with_the_checks_off_nothing_is_offered_and_no_restart_either() {
    let update = update(&release("v0.4.0"), "0.3.0").unwrap();
    assert_eq!(offer(Some(&update), false, Checks::Off), None);
    assert_eq!(offer(Some(&update), true, Checks::Off), None);
    assert_eq!(offer(None, true, Checks::Off), None);
}

#[test]
fn a_build_from_source_offers_what_the_window_tests_set() {
    let update = update(&release("v0.4.0"), "0.3.0").unwrap();
    assert_eq!(
        offer(Some(&update), false, Checks::FromSource),
        Some(Offer::Install(&update))
    );
    assert_eq!(
        offer(None, true, Checks::FromSource),
        Some(Offer::Restart(None))
    );
}

#[test]
fn the_update_pill_reads_restart_ruta_once_the_program_file_changed() {
    let update = update(&release("v0.4.0"), "0.3.0").unwrap();
    assert_eq!(Offer::Install(&update).pill_label(), "Update 0.4.0");
    assert_eq!(Offer::Restart(Some(&update)).pill_label(), "Restart Ruta");
    assert_eq!(Offer::Restart(None).pill_label(), "Restart Ruta");
}

#[test]
fn the_install_commands_are_the_readmes() {
    let readme = include_str!("../../README.md");
    let unix =
        "curl -fsSL https://github.com/janlonden/ruta/releases/latest/download/install.sh | sh";
    let windows =
        "irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex";
    assert_eq!(install_command(Platform::MacOs), unix);
    assert_eq!(install_command(Platform::Linux), unix);
    assert_eq!(install_command(Platform::Windows), windows);
    for platform in [Platform::MacOs, Platform::Linux, Platform::Windows] {
        let command = install_command(platform);
        assert!(readme.contains(&format!("    {command}\n")), "{command}");
    }
}

#[test]
fn only_windows_runs_the_install_command_in_powershell() {
    assert!(install_runs_powershell(Platform::Windows));
    assert!(!install_runs_powershell(Platform::MacOs));
    assert!(!install_runs_powershell(Platform::Linux));
}

#[test]
fn an_install_runs_the_install_and_a_restart_runs_the_restart() {
    let update = Update::example();
    assert_eq!(Offer::Install(&update).target(), Target::InstallUpdate);
    assert_eq!(Offer::Restart(Some(&update)).target(), Target::Restart);
    assert_eq!(Offer::Restart(None).target(), Target::Restart);
}

/// The wall-clock time of a check in the tests of the next check.
fn checked() -> SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000)
}

#[test]
fn the_next_check_is_due_once_24_hours_of_wall_clock_time_have_passed() {
    let hours = |count: u64| checked() + std::time::Duration::from_secs(count * 60 * 60);
    assert!(!is_check_due(checked(), checked()));
    assert!(!is_check_due(checked(), hours(23)));
    assert!(is_check_due(checked(), hours(24)));
    assert!(is_check_due(checked(), hours(72)));
}

#[test]
fn a_clock_set_back_before_the_last_check_makes_the_next_check_due() {
    let earlier = checked() - std::time::Duration::from_secs(60);
    assert!(is_check_due(checked(), earlier));
}
