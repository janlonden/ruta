//! Questions about other processes, asked of the operating system. This module is in the
//! edge layer.

use std::path::PathBuf;

/// The working directory of a process, or `None` when the process is gone or belongs to
/// another user.
#[cfg(target_os = "macos")]
pub(crate) fn working_directory(pid: u32) -> Option<PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;

    // SAFETY: `proc_vnodepathinfo` is plain C data, for which all zero bytes are a valid
    // value.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    // SAFETY: the buffer is `info`, which is `size` bytes long, and proc_pidinfo writes at
    // most `size` bytes into it.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: proc_pidinfo filled the whole struct, checked above, and the kernel ends
    // `vip_path` with a NUL inside its bytes.
    let path = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr().cast()) };
    Some(std::ffi::OsStr::from_bytes(path.to_bytes()).into())
}

/// The working directory of process `pid`, or `None` when it is gone or the system won't say.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn working_directory(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

/// `None`, because PowerShell's `Set-Location` doesn't change the working directory of its
/// process. On Windows the shell reports its folder itself (ADR 0005).
#[cfg(windows)]
pub(crate) fn working_directory(_pid: u32) -> Option<PathBuf> {
    None
}

/// The command name of a live process in a process group: the group leader's, or another
/// member's once the leader has exited. The name is the executable's file name, cut to 15
/// bytes by the kernel. `None` when the group has no live process.
#[cfg(target_os = "macos")]
pub(crate) fn group_command_name(group: i32) -> Option<String> {
    if let Some(name) = live_member_name(group, group) {
        return Some(name);
    }
    let mut pids = [0 as libc::pid_t; 64];
    // SAFETY: the buffer is `pids`, whose length in bytes is passed, and the call writes at
    // most that many bytes into it.
    let count = unsafe {
        libc::proc_listpgrppids(
            group,
            pids.as_mut_ptr().cast(),
            std::mem::size_of_val(&pids) as i32,
        )
    };
    let count = usize::try_from(count).ok()?.min(pids.len());
    pids[..count]
        .iter()
        .find_map(|pid| live_member_name(*pid, group))
}

/// The name of a process that is in the group and is not a zombie. `PROC_PIDT_SHORTBSDINFO`
/// also answers for processes of other users, such as `sudo`.
#[cfg(target_os = "macos")]
fn live_member_name(pid: libc::pid_t, group: i32) -> Option<String> {
    const ZOMBIE: u32 = 5;
    // SAFETY: `proc_bsdshortinfo` is plain C data, for which all zero bytes are a valid
    // value.
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    // SAFETY: the buffer is `info`, which is `size` bytes long, and proc_pidinfo writes at
    // most `size` bytes into it.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if written != size || info.pbsi_pgid != group as u32 || info.pbsi_status == ZOMBIE {
        return None;
    }
    // SAFETY: proc_pidinfo filled the whole struct, checked above, and the kernel ends
    // `pbsi_comm` with a NUL inside its bytes.
    let name = unsafe { std::ffi::CStr::from_ptr(info.pbsi_comm.as_ptr()) };
    Some(name.to_string_lossy().into_owned())
}

/// The name of the command that a process group runs: its leader's, or a living member's once
/// the leader is gone.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn group_command_name(group: i32) -> Option<String> {
    if let Some(name) = live_member_name(&group.to_string(), group) {
        return Some(name);
    }
    std::fs::read_dir("/proc")
        .ok()?
        .filter_map(Result::ok)
        .find_map(|entry| live_member_name(entry.file_name().to_str()?, group))
}

/// Reads `/proc/<pid>/stat`, whose second field is the name in parentheses. The name may
/// itself contain spaces and parentheses, so the fields after it start after the last `)`.
#[cfg(all(unix, not(target_os = "macos")))]
fn live_member_name(pid: &str, group: i32) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let mut fields = stat[close + 1..].split_whitespace();
    let state = fields.next()?;
    let _parent = fields.next()?;
    let process_group: i32 = fields.next()?.parse().ok()?;
    (process_group == group && state != "Z").then(|| stat[open + 1..close].to_string())
}

/// Whether the process `pid` still exists. Tests wait on it.
#[cfg(all(test, unix))]
pub(crate) fn exists(pid: i32) -> bool {
    // SAFETY: kill with signal 0 sends nothing. It takes plain integers and only checks
    // that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Sends SIGTERM to every process in the process group `group`. Tests use it to end a
/// command as a user would.
#[cfg(all(test, unix))]
pub(crate) fn terminate_group(group: i32) {
    // SAFETY: kill takes plain integers and touches no memory of this process.
    unsafe { libc::kill(-group, libc::SIGTERM) };
}

#[cfg(all(test, unix))]
mod tests;
