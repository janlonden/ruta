//! These tests ask the operating system about real child processes.

use super::*;

#[test]
fn the_working_directory_of_a_child_is_the_folder_it_started_in() {
    let folder = std::env::temp_dir().join(format!("ruta-process-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let mut child = std::process::Command::new("sleep")
        .arg("5")
        .current_dir(&folder)
        .spawn()
        .unwrap();
    let found = working_directory(child.id());
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(found, Some(folder));
}

#[test]
fn a_process_that_is_gone_has_no_working_directory() {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    assert_eq!(working_directory(pid), None);
}
