//! The offset of the local time from UTC, which the standard library doesn't give, for the
//! dim line of a restored terminal (`docs/design.md`, Windows and quitting). This module is in
//! the edge layer.

/// The seconds that the local time was ahead of UTC at `at` seconds since the Unix epoch, or 0
/// when the system can't say.
#[cfg(unix)]
pub(crate) fn utc_offset(at: u64) -> i64 {
    let seconds = at as libc::time_t;
    let mut local = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both pointers are valid for the call, and `localtime_r` writes only to `local`,
    // which a `tm` of zeros already makes valid.
    let filled = unsafe { libc::localtime_r(&raw const seconds, local.as_mut_ptr()) };
    if filled.is_null() {
        return 0;
    }
    // SAFETY: `local` was zeroed, and `localtime_r` filled it.
    unsafe { local.assume_init() }.tm_gmtoff
}

/// The seconds that the local time was ahead of UTC at `at` seconds since the Unix epoch, or 0
/// when the system can't say. Windows converts with the time zone's current rule for daylight
/// saving time, so a time saved before a change of the clocks is an hour off.
#[cfg(windows)]
pub(crate) fn utc_offset(at: u64) -> i64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;

    /// 100-nanosecond ticks from 1601-01-01, where a `FILETIME` counts from, to 1970-01-01.
    const EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    const TICKS_PER_SECOND: i64 = 10_000_000;
    // A damaged terminal file can hold a time past the range of a `FILETIME`.
    let Some(ticks) = i64::try_from(at)
        .ok()
        .and_then(|at| at.checked_mul(TICKS_PER_SECOND))
        .and_then(|ticks| ticks.checked_add(EPOCH_TICKS))
    else {
        return 0;
    };
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: both pointers are valid for the call, which writes only to `local`.
    if unsafe { FileTimeToLocalFileTime(&raw const utc, &raw mut local) } == 0 {
        return 0;
    }
    let local_ticks = (i64::from(local.dwHighDateTime) << 32) | i64::from(local.dwLowDateTime);
    (local_ticks - ticks) / TICKS_PER_SECOND
}
