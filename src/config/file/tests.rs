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
