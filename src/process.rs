//! Questions about other processes, asked of the operating system, and the start of the
//! programs Ruta runs in the background. This module is in the edge layer.

#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// `program` as a child process with no input and its errors dropped, such as `git` and
/// `curl`. Its output is the caller's to take.
pub(crate) fn background_command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    // ruta.exe has no console, so Windows would open one for each program it starts.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
}

/// Starts `command` outside the console, the process group and, where the system allows it,
/// the job of Ruta, so that the shell host outlives Ruta and a Ctrl+C in the terminal that ran
/// `cargo run` doesn't reach it (`docs/facts.md`, Windows). A job that kills its processes when
/// it closes would end the shell host and every shell with Ruta.
///
/// # Errors
///
/// Returns the system's error when the program can't start.
#[cfg(windows)]
pub(crate) fn start_detached(command: &mut Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
    };
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    match command
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        // A job that doesn't allow breaking away refuses the flag.
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            command.creation_flags(flags).spawn()
        }
        started => started,
    }
}

/// Starts `command`. The shell host takes itself out of Ruta's session when it starts
/// (`start_session`).
///
/// # Errors
///
/// Returns the system's error when the program can't start.
#[cfg(unix)]
pub(crate) fn start_detached(command: &mut Command) -> std::io::Result<std::process::Child> {
    command.spawn()
}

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

/// The process group in the foreground of the terminal of process `pid`, or `None` once the
/// process is gone or has no terminal. A process of the same user can ask, without the PTY's
/// file (`docs/facts.md`, macOS).
#[cfg(target_os = "macos")]
pub(crate) fn foreground_group(pid: u32) -> Option<i32> {
    // SAFETY: `proc_bsdinfo` is plain C data, for which all zero bytes are a valid value.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    // SAFETY: the buffer is `info`, which is `size` bytes long, and proc_pidinfo writes at
    // most `size` bytes into it.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    let group = info.e_tpgid as i32;
    (written == size && group > 0).then_some(group)
}

/// The process group in the foreground of the terminal of process `pid`, field 8 (`tpgid`) of
/// `/proc/<pid>/stat`, or `None` once the process is gone or has no terminal
/// (`docs/facts.md`, Linux).
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn foreground_group(pid: u32) -> Option<i32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The fields after the name in parentheses: state, ppid, pgrp, session, tty_nr, tpgid.
    let close = stat.rfind(')')?;
    let group: i32 = stat[close + 1..].split_whitespace().nth(5)?.parse().ok()?;
    (group > 0).then_some(group)
}

/// Sends SIGWINCH to the process group `group`, which makes a program draw its whole screen
/// again. A group that is gone or of another user ignores it.
#[cfg(unix)]
pub(crate) fn signal_window_change(group: i32) {
    // SAFETY: kill takes plain numbers and touches no memory of this process. A negative pid
    // names the group. It fails only for a group that is gone or not this user's, and then
    // nothing waits for the repaint.
    let _ = unsafe { libc::kill(-group, libc::SIGWINCH) };
}

/// Takes this process out of the session and the process group it started in, so that
/// neither a Ctrl+C in the terminal that ran `cargo run` nor the close of that terminal reaches
/// the shell host.
#[cfg(unix)]
pub(crate) fn start_session() {
    // SAFETY: setsid takes no arguments and changes only this process's session. It fails
    // only when the process already leads a process group, and then it keeps the session it
    // has, which is all a failure can do.
    let _ = unsafe { libc::setsid() };
}

/// The program file of process `pid` with its links resolved, or `None` when the process is
/// gone or belongs to another user.
#[cfg(target_os = "macos")]
pub(crate) fn program_path(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    let mut path = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is `path`, whose length in bytes is passed, and proc_pidpath writes
    // at most that many bytes into it.
    let length = unsafe {
        libc::proc_pidpath(
            pid as i32,
            path.as_mut_ptr().cast(),
            std::mem::size_of_val(&path) as u32,
        )
    };
    let length = usize::try_from(length).ok().filter(|&length| length > 0)?;
    Some(std::ffi::OsStr::from_bytes(&path[..length.min(path.len())]).into())
}

/// The program file of process `pid` with its links resolved, or `None` when the process is
/// gone or the system won't say.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn program_path(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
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

/// The file name of the program of the newest live child of each of the processes `shells`,
/// in their order, such as `PING.EXE`. An entry is `None` when its shell has no child or the
/// system won't list the processes. One snapshot of the system's processes answers for all
/// the shells.
#[cfg(windows)]
pub(crate) fn newest_child_names(shells: &[u32]) -> Vec<Option<String>> {
    let Some(processes) = children_of(shells) else {
        return vec![None; shells.len()];
    };
    let shells: Vec<_> = shells
        .iter()
        .map(|&pid| children::ShellProcess {
            pid,
            started: started(pid),
        })
        .collect();
    children::newest_live_children(&shells, &processes)
        .into_iter()
        .map(|child| child.map(|child| child.name.clone()))
        .collect()
}

/// The processes whose parent is one of `parents`, in one snapshot of the system's processes,
/// or `None` when the system won't take the snapshot.
#[cfg(windows)]
fn children_of(parents: &[u32]) -> Option<Vec<children::Process>> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: CreateToolhelp32Snapshot takes plain integers, and returns INVALID_HANDLE_VALUE
    // when it fails, checked below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: the handle is open, checked above, and nothing else owns it.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    // SAFETY: `PROCESSENTRY32W` is plain C data, for which all zero bytes are a valid value.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: `snapshot` is open, and `entry` is a PROCESSENTRY32W whose `dwSize` holds its
    // size, as the call requires. The same holds for Process32NextW below.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &raw mut entry) } != 0;
    let entries = std::iter::from_fn(|| {
        if !more {
            return None;
        }
        let current = entry;
        // SAFETY: as for Process32FirstW above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &raw mut entry) } != 0;
        Some(current)
    });
    // Only the shells' children are asked when they started, because each answer opens the
    // process.
    let children = entries
        .filter(|entry| parents.contains(&entry.th32ParentProcessID))
        .map(|entry| {
            let name = &entry.szExeFile;
            let len = name
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(name.len());
            children::Process {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                child: children::Child {
                    threads: entry.cntThreads,
                    started: started(entry.th32ProcessID),
                    name: String::from_utf16_lossy(&name[..len]),
                },
            }
        })
        .collect();
    Some(children)
}

/// Lets the shells that Ruta starts from now on, and their commands, take Ctrl+C. A process
/// takes over from its parent whether it ignores Ctrl+C, and a parent may ignore it, such as
/// one that started Ruta in a new process group. Then every program in a terminal would
/// ignore the Ctrl+C that the pseudo console sends it.
#[cfg(windows)]
pub(crate) fn pass_ctrl_c_to_children() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // The call needs no console. Should it fail, the shells ignore Ctrl+C as Ruta's parent
    // did, and the terminals work otherwise.
    // SAFETY: with no handler routine the call takes plain values and only clears the flag
    // of this process that ignores Ctrl+C.
    let _ = unsafe { SetConsoleCtrlHandler(None, 0) };
}

/// The children of the process `pid` as a snapshot lists them, for a test that tells what it
/// saw when it fails.
#[cfg(all(test, windows))]
pub(crate) fn listed_children(pid: u32) -> String {
    format!("{:?}", children_of(&[pid]))
}

/// When the process `pid` started, in the system's ticks of 100 nanoseconds, or `None` when
/// it is gone or the system won't say.
#[cfg(windows)]
fn started(pid: u32) -> Option<u64> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: OpenProcess takes plain integers, and returns null when it fails, checked
    // below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    // SAFETY: the handle is open, checked above, and nothing else owns it.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `process` is open with the access the call needs, and each pointer is to a
    // FILETIME that the call fills.
    let read = unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    } != 0;
    read.then(|| u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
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

#[cfg(any(windows, test))]
mod children;
#[cfg(all(test, unix))]
mod tests;
