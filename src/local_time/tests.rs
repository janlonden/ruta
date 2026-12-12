//! Tests of the local time on Windows, in a time zone of the test's own, because the time zone
//! of the CI runner is UTC, which has no daylight saving time.

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::Time::TIME_ZONE_INFORMATION;

use super::*;

/// Central European Time: UTC+1, and UTC+2 from the last Sunday of March at 02:00 to the last
/// Sunday of October at 03:00.
fn central_european_time() -> TIME_ZONE_INFORMATION {
    // A `wDay` of 5 is the last such weekday of the month, and a `wYear` of 0 makes the rule
    // hold in every year.
    let last_sunday = |month, hour| SYSTEMTIME {
        wMonth: month,
        wDayOfWeek: 0,
        wDay: 5,
        wHour: hour,
        ..SYSTEMTIME::default()
    };
    TIME_ZONE_INFORMATION {
        Bias: -60,
        StandardDate: last_sunday(10, 3),
        StandardBias: 0,
        DaylightDate: last_sunday(3, 2),
        DaylightBias: -60,
        ..TIME_ZONE_INFORMATION::default()
    }
}

#[test]
fn a_time_in_summer_and_a_time_in_winter_each_take_the_offset_of_their_own_date() {
    let zone = central_european_time();
    // 2026-07-01 12:00 UTC
    assert_eq!(utc_offset_in(Some(&zone), 1_782_907_200), 2 * 3600);
    // 2026-01-15 12:00 UTC
    assert_eq!(utc_offset_in(Some(&zone), 1_768_478_400), 3600);
}
