//! These tests read config files from a scratch folder.

use super::*;

#[test]
fn a_missing_file_gives_the_defaults() {
    let path = std::env::temp_dir().join(format!("ruta-missing-{}.toml", std::process::id()));
    assert_eq!(
        load(&path, Platform::MacOs),
        Ok(Config::defaults(Platform::MacOs))
    );
}

#[test]
fn a_file_is_read_from_disk() {
    let path = std::env::temp_dir().join(format!("ruta-load-{}.toml", std::process::id()));
    std::fs::write(&path, "[grid]\ncolumns = 30\n").unwrap();
    assert_eq!(load(&path, Platform::MacOs).unwrap().grid.columns(), 30);
    std::fs::write(&path, "[grid]\ncolumns = 3\n").unwrap();
    assert!(load(&path, Platform::MacOs).is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_shell_program_is_found_by_its_path_or_in_a_folder_on_path() {
    let folder = std::env::temp_dir().join(format!("ruta-programs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("myshell");
    std::fs::write(&program, "").unwrap();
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
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_shell_program_on_windows_is_found_without_its_exe_ending() {
    let folder = std::env::temp_dir().join(format!("ruta-exe-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("myshell.exe"), "").unwrap();

    assert!(is_program("myshell", folder.as_os_str(), Platform::Windows));
    assert!(is_program(
        folder.join("myshell").to_str().unwrap(),
        folder.as_os_str(),
        Platform::Windows
    ));
    assert!(!is_program("myshell", folder.as_os_str(), Platform::MacOs));
    std::fs::remove_dir_all(&folder).unwrap();
}
