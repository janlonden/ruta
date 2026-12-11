//! Tests of the reading and deleting of the files that transmissions by file name.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::*;
use crate::testing;

/// A request for the whole temporary file at `path`.
fn temporary(path: PathBuf) -> FileRequest {
    FileRequest {
        path,
        temporary: true,
        offset: 0,
        size: 0,
    }
}

/// The path of `path` from `folder`, climbing out of `folder` with `..`.
fn climbing_out_of(folder: &Path, path: &Path) -> PathBuf {
    let up: PathBuf = folder.components().skip(1).map(|_| "..").collect();
    folder.join(up).join(path.strip_prefix("/").unwrap())
}

#[test]
fn a_temporary_file_that_a_path_reaches_out_of_the_temporary_folder_stays() {
    let temporary_folder = testing::folder("temporary");
    let elsewhere = testing::folder("elsewhere");
    let file = elsewhere.join("tty-graphics-protocol-x.png");
    symlink(&elsewhere, temporary_folder.join("link")).unwrap();
    for path in [
        climbing_out_of(&temporary_folder, &file),
        temporary_folder.join("link/tty-graphics-protocol-x.png"),
    ] {
        std::fs::write(&file, b"image").unwrap();

        let bytes = read_with(
            &temporary(path.clone()),
            std::slice::from_ref(&temporary_folder),
        );

        assert_eq!(bytes.as_deref(), Some(&b"image"[..]), "{}", path.display());
        assert!(file.exists(), "{}", path.display());
    }
}

#[test]
fn a_temporary_file_in_a_temporary_folder_named_through_a_link_goes_once_read() {
    let folder = testing::folder("temporary");
    let link = testing::folder("link").join("tmp");
    symlink(&folder, &link).unwrap();
    std::fs::write(folder.join("tty-graphics-protocol-x.png"), b"image").unwrap();

    let path = link.join("tty-graphics-protocol-x.png");
    let bytes = read_with(&temporary(path), &[link]);

    assert_eq!(bytes.as_deref(), Some(&b"image"[..]));
    assert!(!folder.join("tty-graphics-protocol-x.png").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_of_proc_that_a_path_reaches_through_a_temporary_folder_is_refused() {
    let request = FileRequest {
        temporary: false,
        ..temporary("/tmp/../proc/self/status".into())
    };

    assert_eq!(read(&request), None);
}
