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
/// when the system can't say.
#[cfg(windows)]
pub(crate) fn utc_offset(at: u64) -> i64 {
    utc_offset_in(None, at)
}

/// The seconds that the local time of `zone`, or of the system's time zone for `None`, was
/// ahead of UTC at `at` seconds since the Unix epoch, or 0 when the system can't say. The rule
/// for daylight saving time of `at`'s date applies, as `localtime_r` applies it on macOS and
/// Linux, so a time saved before a change of the clocks shows as the clocks read then.
#[cfg(windows)]
fn utc_offset_in(
    zone: Option<&windows_sys::Win32::System::Time::TIME_ZONE_INFORMATION>,
    at: u64,
) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };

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
    let zone = zone.map_or(std::ptr::null(), std::ptr::from_ref);
    let mut utc_parts = SYSTEMTIME::default();
    let mut local_parts = SYSTEMTIME::default();
    let mut local = FILETIME::default();
    // SAFETY: every pointer is valid for the calls, and each call writes only to its last
    // argument. A null `zone` asks for the system's time zone. A call that fails, such as for
    // a year past 30827, stops the chain.
    let converted = unsafe {
        FileTimeToSystemTime(&raw const utc, &raw mut utc_parts) != 0
            && SystemTimeToTzSpecificLocalTime(zone, &raw const utc_parts, &raw mut local_parts)
                != 0
            && SystemTimeToFileTime(&raw const local_parts, &raw mut local) != 0
    };
    if !converted {
        return 0;
    }
    let local_ticks = (i64::from(local.dwHighDateTime) << 32) | i64::from(local.dwLowDateTime);
    (local_ticks - ticks) / TICKS_PER_SECOND
}

#[cfg(all(test, windows))]
mod tests;
