//! These tests read config files from a scratch folder.

use super::*;
use crate::testing;

/// Writes an empty file at `file` that the system can start as a program.
fn write_program(file: &Path) {
    std::fs::write(file, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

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
    let program = folder.join("myshell");
    write_program(&program);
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
    write_program(&folder.join("myshell.exe"));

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
    use std::os::unix::fs::PermissionsExt;
    let folder = testing::folder("not-executable");
    testing::write(&folder, "notes", "");
    let program = folder.join("notes");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o644)).unwrap();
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
