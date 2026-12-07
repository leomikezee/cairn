//! The date of the server. `cairn-core` does not read the clock, so the
//! server reads it and passes the date to every view.

use cairn_core::Date;

/// Returns the date of today in the time zone of the server. Returns `None`
/// if the clock has a date that Cairn does not support.
pub fn today() -> Option<Date> {
    let now = jiff::ZonedDateTime::now();
    Date::new(i32::from(now.year()), now.month() as u32, now.day() as u32)
}
