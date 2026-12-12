//! These tests read config files from a scratch folder.

use super::*;
use crate::testing;

#[test]
fn a_missing_file_gives_the_defaults() {
    let path = testing::folder("missing").join("ruta.toml");
    assert_eq!(
        load(&path, Platform::MacOs),
        Ok(Config::defaults(Platform::MacOs))
    );
}

#[test]
fn a_file_is_read_from_disk() {
    let folder = testing::folder("load");
    let path = folder.join("ruta.toml");
    testing::write(&folder, "ruta.toml", "[grid]\ncolumns = 30\n");
    assert_eq!(load(&path, Platform::MacOs).unwrap().grid.columns(), 30);
    testing::write(&folder, "ruta.toml", "[grid]\ncolumns = 3\n");
    assert!(load(&path, Platform::MacOs).is_err());
}

#[test]
fn a_shell_program_is_found_by_its_path_or_in_a_folder_on_path() {
    let folder = testing::folder("programs");
    let program = testing::write_with_mode(&folder, "myshell", "", 0o755);
    let path = std::env::join_paths([Path::new("/nowhere"), &folder]).unwrap();

    assert!(is_program(
        program.to_str().unwrap(),
        &path,
        Platform::MacOs
    ));
    assert!(is_program("myshell", &path, Platform::MacOs));
    assert!(!is_program("othershell", &path, Platform::MacOs));
    assert!(!is_program(
        folder.to_str().unwrap(),
        &path,
        Platform::MacOs
    ));
    assert!(!is_program(
        folder.join("missing").to_str().unwrap(),
        &path,
        Platform::MacOs
    ));
}

#[test]
fn a_shell_program_on_windows_is_found_without_its_exe_ending() {
    let folder = testing::folder("exe");
    testing::write_with_mode(&folder, "myshell.exe", "", 0o755);

    assert!(is_program("myshell", folder.as_os_str(), Platform::Windows));
    assert!(is_program(
        folder.join("myshell").to_str().unwrap(),
        folder.as_os_str(),
        Platform::Windows
    ));
    assert!(!is_program("myshell", folder.as_os_str(), Platform::MacOs));
}

#[cfg(unix)]
#[test]
fn a_shell_program_without_the_execute_bit_is_a_problem_of_the_file() {
    let folder = testing::folder("not-executable");
    let program = testing::write_with_mode(&folder, "notes", "", 0o644);
    testing::write(
        &folder,
        "config.toml",
        &format!("shell = [\"{}\"]\n", program.display()),
    );
    let path = folder.join("config.toml");

    assert_eq!(
        load(&path, Platform::MacOs).map_err(|error| error.problems),
        Err(vec![format!(
            "shell: {} is neither a file that can run nor a program on PATH",
            program.display()
        )])
    );
}

#[test]
fn the_theme_files_are_read_from_the_themes_folder_next_to_the_file() {
    let folder = testing::folder("theme-files");
    let path = folder.join("config.toml");
    testing::write(&folder, "config.toml", "[theme]\nlight = \"paper\"\n");
    testing::write(
        &folder,
        "themes/paper.toml",
        "[light]\naccent = \"#ff0000\"\n",
    );
    testing::write(&folder, "themes/notes.txt", "not a theme");
    let accent = load(&path, Platform::MacOs).unwrap().light.accent;
    assert_eq!((accent.r, accent.g, accent.b), (255, 0, 0));
}

#[test]
fn a_theme_file_with_a_problem_is_a_problem_without_a_config_file() {
    let folder = testing::folder("theme-file-problem");
    testing::write(&folder, "themes/ember.toml", "[dark]\naccent = \"red\"\n");
    assert_eq!(
        load(&folder.join("config.toml"), Platform::MacOs).map_err(|error| error.problems),
        Err(vec![
            "themes/ember.toml: dark.accent: red is not a color like #4271ae".to_string()
        ])
    );
}

#[test]
fn a_written_setting_makes_the_missing_file_and_its_folder() {
    let path = testing::folder("write-missing")
        .join("ruta")
        .join("config.toml");
    write(&path, "theme-mode", "dark".into()).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "theme-mode = \"dark\"\n"
    );
}

#[cfg(unix)]
#[test]
fn a_written_setting_goes_through_a_link_to_the_file() {
    let folder = testing::folder("write-link");
    testing::write(
        &folder,
        "dotfiles/config.toml",
        "# mine\nscrollback = 1000\n",
    );
    let path = folder.join("config.toml");
    std::os::unix::fs::symlink(folder.join("dotfiles/config.toml"), &path).unwrap();

    write(&path, "scrollback", 2000.into()).unwrap();
    assert!(path.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(
        std::fs::read_to_string(folder.join("dotfiles/config.toml")).unwrap(),
        "# mine\nscrollback = 2000\n"
    );
}

#[test]
fn a_file_that_isnt_valid_toml_stays_as_it_is_and_the_write_says_why() {
    let folder = testing::folder("write-invalid");
    testing::write(&folder, "config.toml", "[font\nsize = 13\n");
    let path = folder.join("config.toml");

    let error = write(&path, "font.size", 14.0.into()).unwrap_err();
    assert_eq!(format!("{error:#}"), "the file isn't valid TOML");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[font\nsize = 13\n"
    );
}

/// Loads the config file with `text` from a scratch folder, with the app's PATH `app_path` and
/// the home folder `home`.
fn load_shell_config(text: &str, app_path: &Path, home: &Path) -> Result<Config, ConfigError> {
    let folder = testing::folder("shell-config");
    testing::write(&folder, "config.toml", text);
    load_with(
        &folder.join("config.toml"),
        Platform::MacOs,
        app_path.as_os_str(),
        Some(home.as_os_str()),
    )
}

#[cfg(unix)]
#[test]
fn a_shell_program_in_local_bin_is_found_though_the_apps_path_lacks_it() {
    let home = testing::folder("shell-home");
    testing::write_with_mode(&home, ".local/bin/myshell", "", 0o755);
    let text = "shell = [\"myshell\"]\n";

    assert!(load_shell_config(text, Path::new("/nowhere"), &home).is_ok());
}

#[test]
fn a_shell_program_is_looked_for_on_the_path_of_the_env_table() {
    let home = testing::folder("shell-home-without-local-bin");
    let folder = testing::folder("shell-on-path");
    testing::write_with_mode(&folder, "myshell", "", 0o755);
    let on_table_path = format!(
        "shell = [\"myshell\"]\n[env]\nPATH = '{}'\n",
        folder.display()
    );
    let off_table_path = "shell = [\"myshell\"]\n[env]\nPATH = '/nowhere'\n";

    assert!(load_shell_config(&on_table_path, Path::new("/nowhere"), &home).is_ok());
    assert_eq!(
        load_shell_config(off_table_path, &folder, &home).map_err(|error| error.problems),
        Err(vec![
            "shell: myshell is neither a file that can run nor a program on PATH".to_string()
        ])
    );
}
