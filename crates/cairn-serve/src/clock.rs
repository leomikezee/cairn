//! The date and the time of the server. `cairn-core` does not read the
//! clock, so the server reads it and passes the date or the time to
//! `cairn-core`.

use std::time::{SystemTime, UNIX_EPOCH};

use cairn_core::Date;
use cairn_core::date::LocalTime;

/// Returns the time in seconds after 1970-01-01 00:00 UTC. A clock before
/// 1970 gives 0: the timer then shows a wrong time, and nothing fails.
pub fn seconds() -> i64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

/// Returns the date and the time of day in the time zone of the server.
/// Returns `None` if the clock has a date that Cairn does not support.
pub fn now() -> Option<LocalTime> {
    let now = jiff::ZonedDateTime::now();
    let date = Date::new(i32::from(now.year()), now.month() as u32, now.day() as u32)?;
    LocalTime::new(date, now.hour() as u32, now.minute() as u32)
}
