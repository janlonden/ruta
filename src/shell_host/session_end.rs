//! The signal of a logout or a shutdown, at which the shell host writes every terminal
//! (`docs/facts.md`, "The end of a session"): SIGTERM or SIGHUP on macOS and Linux, and
//! `WM_QUERYENDSESSION` and `WM_ENDSESSION` to a hidden window on Windows, because a process
//! that loads `user32.dll` gets no console event of a logout. This module is in the edge layer.

#[cfg(unix)]
use std::io::Read;
#[cfg(unix)]
use std::os::fd::IntoRawFd;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::sync::atomic::{AtomicI32, Ordering};

use super::serve::SessionEnd;

/// The socket that the signal handler writes a byte to, which the thread of `watch` reads.
#[cfg(unix)]
static SIGNALED: AtomicI32 = AtomicI32::new(-1);

/// Starts the thread that waits for SIGTERM or SIGHUP, then has `session_end` write every
/// terminal, and exits. Linux sends SIGTERM and then SIGHUP to every process of a session at a
/// logout, and macOS and Linux send SIGTERM to every process at a shutdown. The handler only
/// writes to a socket, because a handler may call little else. It leaves the signal mask as
/// it was, which the shells inherit, and `exec` gives a shell the default handlers.
#[cfg(unix)]
pub(crate) fn watch(session_end: SessionEnd) {
    // Each failure below returns before the handlers are set, so a signal ends the shell host
    // at once, and each file keeps its terminal's last timed write, as after a power loss. The
    // shell host has no window to tell.
    let Ok((mut reader, writer)) = UnixStream::pair() else {
        return;
    };
    SIGNALED.store(writer.into_raw_fd(), Ordering::Relaxed);
    let started = std::thread::Builder::new()
        .name("session end".into())
        .spawn(move || {
            let mut byte = [0];
            while reader.read_exact(&mut byte).is_err() {}
            session_end.write_every_terminal();
            std::process::exit(0);
        });
    if started.is_err() {
        return;
    }
    for signal in [libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the action is zeroed and then filled in, and `on_signal` calls only
        // `write`, which a signal handler may call. A failed call leaves the default action,
        // which ends the shell host as before.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, std::ptr::null_mut());
        }
    }
}

/// Tells the thread of `watch` that a signal came.
#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    let byte = 0_u8;
    // SAFETY: the socket stays open for the life of the process, and `write` reads one byte
    // of `byte`. A failed write leaves the shell host running, as a second signal would find
    // it.
    unsafe {
        libc::write(
            SIGNALED.load(Ordering::Relaxed),
            (&raw const byte).cast(),
            1,
        )
    };
}

/// Starts the thread of a hidden window that writes every terminal when Windows asks whether
/// the session may end and when it ends. Windows gives a process without a visible window 5
/// seconds after `WM_ENDSESSION` (`docs/facts.md`, "The end of a session").
#[cfg(windows)]
pub(crate) fn watch(session_end: SessionEnd) {
    // The shell host calls `watch` once, so the cell is empty and the set can't fail.
    if window::SESSION_END.set(session_end).is_err() {
        return;
    }
    // Without the thread, or without its window below, Windows tells the shell host nothing
    // before it ends, and each file keeps its terminal's last timed write, as after a power
    // loss. The shell host has no window to tell.
    let _ = std::thread::Builder::new()
        .name("session end".into())
        .spawn(window::run);
}

#[cfg(windows)]
mod window {
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
        WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
    };

    use super::SessionEnd;

    /// What the window's procedure tells, which can't carry a value of its own.
    pub(super) static SESSION_END: OnceLock<SessionEnd> = OnceLock::new();

    /// Makes the hidden window and hands it its messages until the process ends. Windows sends
    /// the messages of the end of a session to top-level windows, and not to message-only
    /// ones.
    pub(super) fn run() {
        let class: Vec<u16> = "ruta-shell-host-session-end"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: a null name asks for the module of the program, which is loaded while the
        // program runs.
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let description = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..WNDCLASSW::default()
        };
        // SAFETY: the description and the class name that it points to live until the end of
        // this function, which outlives the window.
        if unsafe { RegisterClassW(&raw const description) } == 0 {
            // See the failed spawn in `watch`.
            return;
        }
        // SAFETY: the class is registered above, and the other arguments are plain values or
        // null. A window without the style `WS_VISIBLE` stays hidden.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if window.is_null() {
            // See the failed spawn in `watch`.
            return;
        }
        let mut message = MSG::default();
        // SAFETY: `message` lives on this stack, and `GetMessageW` fills it before
        // `DispatchMessageW` reads it. `GetMessageW` returns -1 for an error and 0 at the end.
        while unsafe { GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            // SAFETY: `GetMessageW` filled `message`, checked above.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }

    /// Writes every terminal when Windows asks whether the session may end, which comes first,
    /// and again when it ends, and lets it end.
    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_QUERYENDSESSION => {
                if let Some(session_end) = SESSION_END.get() {
                    session_end.write_every_terminal();
                }
                1
            }
            WM_ENDSESSION => {
                if let Some(session_end) = SESSION_END.get() {
                    // A `wparam` of 0 says that another program kept the session from ending.
                    if wparam == 0 {
                        session_end.go_on();
                    } else {
                        session_end.write_every_terminal();
                    }
                }
                0
            }
            // SAFETY: the arguments are those that Windows handed this procedure.
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }
}
