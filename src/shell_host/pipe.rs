//! The named pipe between a window and the shell host on Windows, with the calls of a Unix
//! socket that the shell host makes: connect, accept, read with a time limit, write, clone and
//! shut down. Only the current user can open the pipe, and a window talks only to a pipe that
//! a process of the current user made (ADR 0008). This module is in the edge layer.
//!
//! The pipe runs in overlapped mode, because Windows queues the reads and writes of a pipe in
//! synchronous mode one after the other, so a reader that waits would hold up every write.

use std::cell::Cell;
use std::ffi::OsStr;
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::socket::pipe_security;

/// The bytes the system keeps in each direction of a pipe.
const BUFFER: u32 = 64 * 1024;

/// How long a connect waits for the shell host to make the next instance of a busy pipe.
const BUSY_WAIT_MILLISECONDS: u32 = 5_000;

/// One end of a connection over the pipe. A clone shares the handle, and the handle closes
/// with the last clone.
pub(crate) struct Stream {
    shared: Arc<Shared>,
    /// The longest a read waits, or `None` to wait until bytes come.
    read_timeout: Cell<Option<Duration>>,
}

struct Shared {
    handle: OwnedHandle,
    /// Set by `shutdown`. Every read and write after it ends at once.
    shut: AtomicBool,
}

/// The shell host's end of the pipe: the instance that waits for the next window.
pub(crate) struct Listener {
    name: Vec<u16>,
    security: Security,
    next: Mutex<OwnedHandle>,
}

/// A security descriptor that the system allocated.
pub(super) struct Security(*mut std::ffi::c_void);

// SAFETY: the descriptor is memory of this process that nothing else frees or changes, and
// the system only reads it.
unsafe impl Send for Security {}
// SAFETY: as for `Send`. The calls that take it only read it.
unsafe impl Sync for Security {}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: the system allocated the descriptor with LocalAlloc, and nothing else frees
        // it. A failed free leaks a few bytes once per shell host.
        unsafe { LocalFree(self.0) };
    }
}

impl Stream {
    fn new(handle: OwnedHandle) -> Stream {
        Stream {
            shared: Arc::new(Shared {
                handle,
                shut: AtomicBool::new(false),
            }),
            read_timeout: Cell::new(None),
        }
    }

    /// Connects to the pipe `pipe`, waiting while every instance of it is busy.
    ///
    /// # Errors
    ///
    /// Returns the system's error, such as `NotFound` when no shell host has the pipe, or
    /// `PermissionDenied` when a process of another user made the pipe.
    pub(crate) fn connect(pipe: &Path) -> io::Result<Stream> {
        let name = wide(pipe.as_os_str());
        loop {
            // SAFETY: `name` ends in a NUL, the other arguments are plain values, and the call
            // returns INVALID_HANDLE_VALUE when it fails, checked below. SECURITY_IDENTIFICATION
            // lets the pipe's owner learn who connects but not act as them.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    std::ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                // SAFETY: the handle is open, checked above, and nothing else owns it.
                let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
                check_server_user(handle.as_raw_handle())?;
                return Ok(Stream::new(handle));
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_PIPE_BUSY as i32) {
                return Err(error);
            }
            // SAFETY: `name` ends in a NUL, and the timeout is a plain value.
            if unsafe { WaitNamedPipeW(name.as_ptr(), BUSY_WAIT_MILLISECONDS) } == 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }

    /// A second handle on the same connection, for another thread.
    ///
    /// # Errors
    ///
    /// Never fails. It returns a `Result` as `UnixStream::try_clone` does.
    #[expect(clippy::unnecessary_wraps, reason = "the Unix socket's clone can fail")]
    pub(crate) fn try_clone(&self) -> io::Result<Stream> {
        Ok(Stream {
            shared: Arc::clone(&self.shared),
            read_timeout: Cell::new(None),
        })
    }

    /// Sets the longest a read of this handle waits, as `UnixStream::set_read_timeout` does.
    ///
    /// # Errors
    ///
    /// Never fails. It returns a `Result` as the Unix socket's call does.
    #[expect(clippy::unnecessary_wraps, reason = "the Unix socket's call can fail")]
    pub(crate) fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.read_timeout.set(timeout);
        Ok(())
    }

    /// Ends every read and write of the connection, in every clone. The pipe closes once the
    /// last clone is dropped.
    ///
    /// # Errors
    ///
    /// Never fails. It returns a `Result` as `UnixStream::shutdown` does.
    #[expect(clippy::unnecessary_wraps, reason = "the Unix socket's call can fail")]
    pub(crate) fn shutdown(&self, _: Shutdown) -> io::Result<()> {
        self.shared.shut.store(true, Ordering::SeqCst);
        // SAFETY: the handle is open while `shared` lives. A null OVERLAPPED cancels every
        // operation on the handle. It fails only when none waits, and then nothing needs it.
        unsafe { CancelIoEx(self.raw(), std::ptr::null()) };
        Ok(())
    }

    fn raw(&self) -> HANDLE {
        self.shared.handle.as_raw_handle()
    }

    /// Runs the read or write that `start` begins on `overlapped`, and waits up to `timeout`
    /// for it. Returns the bytes it moved, or `Ok(0)` once the connection is shut or the other
    /// end has closed.
    fn transfer(
        &self,
        timeout: Option<Duration>,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let shut = || self.shared.shut.load(Ordering::SeqCst);
        if shut() {
            return Ok(0);
        }
        match overlapped(self.raw(), timeout, shut, start) {
            Err(error)
                if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32)
                    || (error.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32) && shut()) =>
            {
                Ok(0)
            }
            moved => moved,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let pointer = buffer.as_mut_ptr();
        self.transfer(self.read_timeout.get(), |handle, overlapped| {
            // SAFETY: `pointer` is `buffer`, at least `length` bytes long, and `transfer`
            // returns only once the read has ended, so the buffer outlives it.
            unsafe { ReadFile(handle, pointer, length, std::ptr::null_mut(), overlapped) }
        })
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        self.transfer(None, |handle, overlapped| {
            // SAFETY: as for the read: `bytes` is at least `length` long and outlives the
            // write.
            unsafe {
                WriteFile(
                    handle,
                    bytes.as_ptr(),
                    length,
                    std::ptr::null_mut(),
                    overlapped,
                )
            }
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Listener {
    /// Makes the first instance of the pipe `pipe`, which only the current user can open, or
    /// returns `None` when another process already has the pipe.
    ///
    /// # Errors
    ///
    /// Returns the system's error when the user or the pipe can't be read or made.
    pub(crate) fn bind(pipe: &Path) -> io::Result<Option<Listener>> {
        let name = wide(pipe.as_os_str());
        let security = only_current_user()?;
        match instance(&name, &security, true) {
            Ok(first) => Ok(Some(Listener {
                name,
                security,
                next: Mutex::new(first),
            })),
            Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The connections of the windows, one at a time, as `UnixListener::incoming` gives them.
    pub(crate) fn incoming(&self) -> impl Iterator<Item = io::Result<Stream>> + '_ {
        std::iter::repeat_with(|| self.accept())
    }

    /// Waits for a window to connect to the waiting instance, and makes the next one.
    fn accept(&self) -> io::Result<Stream> {
        let mut next = crate::locking::lock(&self.next);
        let connected = overlapped(
            next.as_raw_handle(),
            None,
            || false,
            |handle, overlapped| {
                // SAFETY: the handle is an instance of the pipe, and `overlapped` outlives the
                // wait in `overlapped`.
                unsafe { ConnectNamedPipe(handle, overlapped) }
            },
        );
        // A window that connected between the instance's start and this call is connected.
        let connected = match connected {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => Ok(0),
            other => other,
        };
        // A failed instance is replaced too, so the next window finds one that waits.
        let fresh = instance(&self.name, &self.security, false)?;
        let instance = std::mem::replace(&mut *next, fresh);
        connected.map(|_| Stream::new(instance))
    }
}

/// Makes an instance of the pipe `name`. The first one fails with `ERROR_ACCESS_DENIED` when
/// another process has the pipe.
fn instance(name: &[u16], security: &Security, first: bool) -> io::Result<OwnedHandle> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0,
        bInheritHandle: 0,
    };
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    // SAFETY: `name` ends in a NUL, `attributes` points to a descriptor that lives as long as
    // `security`, and the call returns INVALID_HANDLE_VALUE when it fails, checked below.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &raw const attributes,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open, checked above, and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// Begins the operation that `start` starts on `handle` with an `OVERLAPPED` of its own, and
/// waits up to `timeout` for it to end. Once `cancel` says so, the operation is cancelled,
/// which closes the gap between a check of the caller's flag and the start. Returns the bytes
/// the operation moved.
fn overlapped(
    handle: HANDLE,
    timeout: Option<Duration>,
    cancel: impl Fn() -> bool,
    start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> i32,
) -> io::Result<usize> {
    // SAFETY: the call takes plain values, and returns null when it fails, checked below. The
    // event is manual-reset, as an OVERLAPPED needs.
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open, checked above, and nothing else owns it.
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    let mut overlapped = OVERLAPPED {
        hEvent: event.as_raw_handle(),
        ..OVERLAPPED::default()
    };
    if start(handle, &raw mut overlapped) == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(error);
        }
    }
    if cancel() {
        // SAFETY: the operation of `overlapped` was started on `handle`. A cancel of an
        // operation that has ended fails and changes nothing.
        unsafe { CancelIoEx(handle, &raw const overlapped) };
    }
    let milliseconds = timeout.map_or(INFINITE, |timeout| {
        u32::try_from(timeout.as_millis()).map_or(INFINITE - 1, |ms| ms.min(INFINITE - 1))
    });
    let mut moved = 0;
    // SAFETY: `overlapped` and `moved` live until the call returns, and the call doesn't keep
    // them.
    let ended = unsafe {
        GetOverlappedResultEx(
            handle,
            &raw const overlapped,
            &raw mut moved,
            milliseconds,
            0,
        )
    };
    if ended != 0 {
        return Ok(moved as usize);
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(WAIT_TIMEOUT as i32) {
        return Err(error);
    }
    // The operation must end before `overlapped` and the caller's buffer go away. Bytes that
    // arrived before the cancel are kept.
    // SAFETY: as for the cancel and the wait above. The wait returns once the cancel ended it.
    let ended = unsafe {
        CancelIoEx(handle, &raw const overlapped);
        GetOverlappedResult(handle, &raw const overlapped, &raw mut moved, 1)
    };
    match ended {
        0 if moved == 0 => Err(io::Error::new(
            ErrorKind::TimedOut,
            "the pipe read timed out",
        )),
        _ => Ok(moved as usize),
    }
}

/// A security descriptor that lets only the user of this process open the pipe.
fn only_current_user() -> io::Result<Security> {
    Security::from_text(&pipe_security(&current_user_sid()?))
}

impl Security {
    /// The security descriptor that `text`, in the system's SDDL, describes.
    pub(super) fn from_text(text: &str) -> io::Result<Security> {
        let text = wide(OsStr::new(text));
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: the text ends in a NUL, and the call writes a pointer to a descriptor it
        // allocated into `descriptor` when it succeeds, checked below.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Security(descriptor))
    }

    /// The descriptor, for the system's calls, which only read it.
    pub(super) fn as_ptr(&self) -> *mut std::ffi::c_void {
        self.0
    }
}

/// Refuses the pipe `handle` unless the process that made it runs as the user of this process.
/// Every user shares the namespace of pipes, so another user can make a pipe of the name
/// first, and a window that connected to it would send that user every key typed into a
/// shell.
fn check_server_user(handle: HANDLE) -> io::Result<()> {
    let mut server = 0;
    // SAFETY: the handle is an open pipe, and the call writes the process id into `server`
    // when it succeeds, checked below.
    if unsafe { GetNamedPipeServerProcessId(handle, &raw mut server) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call takes plain values, and returns null when it fails, checked below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, server) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open, checked above, and nothing else owns it.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    if user_sid(process.as_raw_handle())? == current_user_sid()? {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "a process of another user made the shell host's named pipe",
        ))
    }
}

/// The SID of the user of this process as text, such as `S-1-5-21-…-1001`.
///
/// # Errors
///
/// Returns the system's error when the process's token can't be read.
pub(crate) fn current_user_sid() -> io::Result<String> {
    // SAFETY: the pseudo handle of this process is always open and needs no closing.
    user_sid(unsafe { GetCurrentProcess() })
}

/// The SID of the user that the process `process` runs as, as text.
fn user_sid(process: HANDLE) -> io::Result<String> {
    let mut token = std::ptr::null_mut();
    // SAFETY: the process handle is open, and the call writes an open token into `token` when
    // it succeeds, checked below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the token is open, checked above, and nothing else owns it.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut length = 0;
    // SAFETY: a call with no buffer only writes the length it needs into `length`, and fails.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &raw mut length,
        )
    };
    // `u64`s keep the TOKEN_USER that the call writes aligned.
    let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
    // SAFETY: `buffer` is at least `length` bytes long, and the call writes at most that many.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &raw mut length,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call filled the buffer with a TOKEN_USER, checked above, and `buffer` is
    // aligned for it.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    // SAFETY: the SID points into `buffer`, which lives until the end of this function.
    unsafe { sid_text(user.User.Sid) }
}

/// The SID `sid` as text, such as `S-1-5-21-…`.
///
/// # Safety
///
/// `sid` must point at a valid SID for the length of the call.
unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = std::ptr::null_mut();
    // SAFETY: the caller keeps `sid` valid, and the call writes a NUL-ended string that it
    // allocated into `text` when it succeeds.
    if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut length = 0;
    // SAFETY: `text` is a string that ends in a NUL, checked above, so each unit up to the NUL
    // can be read.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: the `length` units before the NUL belong to the string.
    let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    // SAFETY: the system allocated `text` with LocalAlloc, and nothing else frees it. A failed
    // free leaks a few bytes once per shell host.
    unsafe { LocalFree(text.cast()) };
    Ok(sid)
}

/// The SID that the trustee `trustee` of an access list names, in the form `sid_text` gives.
/// Windows writes the SIDs that have an alias in an access list's text as the alias, such as
/// `LA` for the built-in Administrator account that GitHub's Windows runners run as.
#[cfg(test)]
pub(crate) fn sid_of(trustee: &str) -> io::Result<String> {
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    let trustee = wide(OsStr::new(trustee));
    let mut sid = std::ptr::null_mut();
    // SAFETY: `trustee` ends in a NUL, and the call writes a SID that it allocated into `sid`
    // when it succeeds.
    if unsafe { ConvertStringSidToSidW(trustee.as_ptr(), &raw mut sid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call above made `sid`, which stays valid until the free below.
    let text = unsafe { sid_text(sid) };
    // SAFETY: the system allocated `sid` with LocalAlloc, and nothing else frees it.
    unsafe { LocalFree(sid) };
    text
}

/// `text` as UTF-16 that ends in a NUL, for the system's calls.
pub(super) fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}
