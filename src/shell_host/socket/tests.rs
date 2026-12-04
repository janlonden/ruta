//! Tests of the socket's path.

use super::*;

#[test]
fn the_socket_lies_in_a_folder_of_its_own_in_the_folder_of_the_saved_windows() {
    let socket = path(
        Path::new("/home/jan/.local/state/ruta"),
        Path::new("/usr/bin/ruta"),
    );
    assert_eq!(
        socket.parent(),
        Some(Path::new("/home/jan/.local/state/ruta/shell-hosts"))
    );
}

#[test]
fn each_program_path_has_its_own_socket() {
    let saved = Path::new("/state");
    let installed = path(
        saved,
        Path::new("/Applications/Ruta.app/Contents/MacOS/ruta"),
    );
    let built = path(saved, Path::new("/Users/jan/code/ruta/target/release/ruta"));
    assert_ne!(installed, built);
    assert_eq!(
        installed,
        path(
            saved,
            Path::new("/Applications/Ruta.app/Contents/MacOS/ruta")
        )
    );
}

#[test]
fn the_name_is_the_fnv_1a_hash_of_the_program_path_so_every_build_finds_it() {
    // The published FNV-1a test vector for "a".
    assert_eq!(
        path(Path::new("/state"), Path::new("a")),
        Path::new("/state/shell-hosts/af63dc4c8601ec8c")
    );
}

#[test]
fn the_pipe_of_a_program_path_has_the_hash_of_its_socket() {
    assert_eq!(
        pipe(Path::new("a")),
        Path::new(r"\\.\pipe\ruta-shell-host-af63dc4c8601ec8c")
    );
    assert_ne!(
        pipe(Path::new(
            r"C:\Users\jan\AppData\Local\Programs\Ruta\ruta.exe"
        )),
        pipe(Path::new(r"C:\Users\jan\code\ruta\target\release\ruta.exe"))
    );
}

#[test]
fn only_the_given_user_may_open_the_pipe() {
    assert_eq!(
        pipe_security("S-1-5-21-1004336348-1177238915-682003330-1001"),
        "D:P(A;;GA;;;S-1-5-21-1004336348-1177238915-682003330-1001)"
    );
}
