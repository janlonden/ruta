//! The shell host's folders and files that only the current user can open: the folder of its
//! socket, and the folder `terminals` with the file of each terminal, whose text can hold a
//! secret that a program printed (`docs/adr/0010-terminal-text-is-saved-for-a-restart.md`).
//! This module is in the edge layer.

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::terminal_file::TerminalFile;

/// Makes `folder` and its parents, and lets only the current user open `folder`.
///
/// # Errors
///
/// Returns the error of the file system when the folder can't be made or closed to others.
#[cfg(unix)]
pub(crate) fn make_private_folder(folder: &Path) -> anyhow::Result<()> {
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("making the folder {}", parent.display()))?;
    }
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => {
            return Err(error).with_context(|| format!("making the folder {}", folder.display()));
        }
    }
    // A folder from before, or one that someone else made, may be open to others.
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
        .with_context(|| format!("closing the folder {} to other users", folder.display()))
}

/// Makes `folder` and its parents, and gives `folder` an access list with only the current
/// user's account, which the files made in it inherit.
///
/// # Errors
///
/// Returns the error of the file system when the folder can't be made, or the system's error
/// when its access list can't be set.
#[cfg(windows)]
pub(crate) fn make_private_folder(folder: &Path) -> anyhow::Result<()> {
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SetFileSecurityW,
    };
    std::fs::create_dir_all(folder)
        .with_context(|| format!("making the folder {}", folder.display()))?;
    let sid = super::pipe::current_user_sid().context("finding the current user")?;
    let security = super::pipe::Security::from_text(&super::socket::folder_security(&sid))
        .context("making the access list of a private folder")?;
    let path = super::pipe::wide(folder.as_os_str());
    // SAFETY: the path ends in a NUL, and the descriptor is one that the system made, which
    // lives until the end of this function. The call only reads both.
    let set = unsafe {
        SetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            security.as_ptr(),
        )
    };
    if set == 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("closing the folder {} to other users", folder.display()));
    }
    Ok(())
}

/// The access list of `path` in the text form of Windows, such as `D:P(A;OICI;FA;;;S-1-…)`.
#[cfg(all(windows, test))]
pub(crate) fn access_list(path: &Path) -> std::io::Result<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, GetFileSecurityW};
    let path = super::pipe::wide(path.as_os_str());
    let mut length = 0;
    // SAFETY: a call with no buffer only writes the length it needs into `length`, and fails.
    unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &raw mut length,
        )
    };
    // `u64`s keep the descriptor that the call writes aligned.
    let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
    // SAFETY: `buffer` is at least `length` bytes long, and the call writes at most that many.
    let read = unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            buffer.as_mut_ptr().cast(),
            length,
            &raw mut length,
        )
    };
    if read == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut text = std::ptr::null_mut();
    // SAFETY: the buffer holds a descriptor, checked above, and the call writes a NUL-ended
    // string that it allocated into `text` when it succeeds.
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            buffer.as_mut_ptr().cast(),
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &raw mut text,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut length = 0;
    // SAFETY: `text` ends in a NUL, checked above, so each unit up to the NUL can be read.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: the `length` units before the NUL belong to the string.
    let list = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    // SAFETY: the system allocated `text` with LocalAlloc, and nothing else frees it.
    unsafe { LocalFree(text.cast()) };
    Ok(list)
}

/// Writes `file` to `name` in the private folder `folder`, through a temporary file that it
/// renames over the old one, so a crash during the write leaves the old file whole, as the
/// saved windows are written.
///
/// # Errors
///
/// Returns the error of the file system when the folder can't be made private, or the file
/// can't be written or renamed.
pub(crate) fn write_terminal(folder: &Path, name: &str, file: &TerminalFile) -> anyhow::Result<()> {
    make_private_folder(folder)?;
    let path = folder.join(name);
    let partial = partial_path(&path);
    write_private(&partial, &file.encode())
        .with_context(|| format!("writing {}", partial.display()))?;
    std::fs::rename(&partial, &path)
        .with_context(|| format!("renaming {} to {}", partial.display(), path.display()))
}

/// Removes the file `name` from `folder`, when it is there.
///
/// # Errors
///
/// Returns the error of the file system when the file is there and can't be removed.
pub(crate) fn remove_terminal(folder: &Path, name: &str) -> anyhow::Result<()> {
    let path = folder.join(name);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("removing {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// The temporary file that `write_terminal` writes before it renames it over `path`.
fn partial_path(path: &Path) -> PathBuf {
    path.with_extension(super::terminal_file::PARTIAL)
}

/// Writes `bytes` to the file at `path`, which only the current user can open.
#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // A file left from before keeps the mode it was made with.
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

/// Writes `bytes` to the file at `path`, which takes the access list of its private folder.
#[cfg(windows)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}
