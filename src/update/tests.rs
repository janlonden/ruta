use super::*;

/// The answer to GitHub's latest-release request, with the fields Ruta reads.
fn release(tag: &str) -> String {
    format!(
        r#"{{"tag_name": "{tag}", "html_url": "https://github.com/janlonden/ruta/releases/tag/{tag}", "draft": false}}"#
    )
}

#[test]
fn a_newer_tag_is_an_update_with_its_version_and_page() {
    assert_eq!(
        update(&release("v0.4.0"), "0.3.0"),
        Some(Update {
            version: "0.4.0".into(),
            url: "https://github.com/janlonden/ruta/releases/tag/v0.4.0".into(),
        })
    );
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
    assert!(Build::Installed.checks(true));
    assert!(!Build::Installed.checks(false));
    assert!(!Build::FromSource.checks(true));
    assert!(!Build::FromSource.checks(false));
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
