//! A calendar date without a time zone. The todo.txt format writes a date as
//! `YYYY-MM-DD`.
//!
//! [`Date`] wraps [`jiff::civil::Date`], because [`Date::parse`] is strict:
//! a date always prints back as the text that it was parsed from.
//!
//! `cairn-core` does not read the clock. The caller passes the current date
//! as an argument, or a [`Clock`] that it read.

use std::fmt;
use std::str::FromStr;

use jiff::Span;
use jiff::civil;
use serde::{Serialize, Serializer};

use crate::error::Error;

pub use jiff::civil::Weekday;

/// The character between the year, the month, and the day of a date.
pub const DATE_SEPARATOR: char = '-';
/// The length of a date in the form `YYYY-MM-DD`, in bytes.
pub const DATE_LEN: usize = 10;
/// The number of days in a week.
pub const DAYS_IN_WEEK: i64 = 7;
/// The number of months in a Gregorian year.
pub const MONTHS_IN_YEAR: i64 = 12;
/// The number of hours in a day.
pub const HOURS_IN_DAY: u32 = 24;
/// The number of minutes in an hour.
pub const MINUTES_IN_HOUR: u32 = 60;
/// The character between the hour and the minute of a time of day.
pub const TIME_SEPARATOR: char = ':';
/// The character between a date and a time of day, as in
/// `2026-11-27 10:30`.
pub const DATE_TIME_SEPARATOR: char = ' ';

/// The unit of a step through the calendar, and of the interval of a
/// repeating task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(civil::Date);

impl Date {
    /// Builds a date. Returns `None` if the date does not exist.
    ///
    /// The year must be in `0..=9999`, so every date prints as 10 characters.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let year = i16::try_from(year).ok()?;
        let month = i8::try_from(month).ok()?;
        let day = i8::try_from(day).ok()?;
        civil::Date::new(year, month, day)
            .ok()
            .and_then(Date::checked)
    }

    /// Parses a date in the exact form `YYYY-MM-DD`. Returns `None` for any
    /// other text.
    ///
    /// This function checks the form itself. A general ISO 8601 parser also
    /// accepts forms that do not print back unchanged.
    pub fn parse(text: &str) -> Option<Date> {
        let bytes = text.as_bytes();
        let separator = DATE_SEPARATOR as u8;
        if bytes.len() != DATE_LEN || bytes[4] != separator || bytes[7] != separator {
            return None;
        }
        let year = digits(&bytes[0..4])?;
        let month = digits(&bytes[5..7])?;
        let day = digits(&bytes[8..10])?;
        Date::new(year as i32, month, day)
    }

    pub fn year(&self) -> i32 {
        i32::from(self.0.year())
    }

    pub fn month(&self) -> u32 {
        self.0.month() as u32
    }

    pub fn day(&self) -> u32 {
        self.0.day() as u32
    }

    pub fn weekday(&self) -> Weekday {
        self.0.weekday()
    }

    /// Returns the position of the weekday in a week, from 0 for Monday to
    /// 6 for Sunday. In every calendar of Cairn, a week starts on Monday.
    pub fn weekday_index(&self) -> usize {
        usize::try_from(self.weekday().to_monday_zero_offset()).unwrap_or(0)
    }

    /// Returns the Monday of the week of the date. Returns `None` if that
    /// day is outside the supported years.
    pub fn week_start(&self) -> Option<Date> {
        let back = i64::try_from(self.weekday_index()).unwrap_or(0);
        self.add_days(-back)
    }

    /// Returns the first day of the month of the date.
    pub fn month_start(&self) -> Date {
        Date(self.0.first_of_month())
    }

    /// Returns the days of the month of the date, from the first day.
    pub fn month_days(&self) -> Vec<Date> {
        let first = self.month_start();
        (0..i64::from(self.0.days_in_month()))
            .filter_map(|offset| first.add_days(offset))
            .collect()
    }

    /// Formats the date with a `strftime` pattern of the `jiff` crate, such
    /// as `%B %-Y` for `November 2026`.
    pub fn format(&self, pattern: &str) -> String {
        self.0.strftime(pattern).to_string()
    }

    /// Returns the date `days` days later. A negative number gives an
    /// earlier date. Returns `None` if the result is outside the supported
    /// years.
    pub fn add_days(&self, days: i64) -> Option<Date> {
        let span = Span::new().try_days(days).ok()?;
        self.0.checked_add(span).ok().and_then(Date::checked)
    }

    /// Returns the date `months` months later. A negative number gives an
    /// earlier date. If the day does not exist in the new month, the result
    /// is the last day of that month. For example, January 31 plus one month
    /// is the last day of February. Returns `None` if the result is outside
    /// the supported years.
    pub fn add_months(&self, months: i64) -> Option<Date> {
        let span = Span::new().try_months(months).ok()?;
        self.0.checked_add(span).ok().and_then(Date::checked)
    }

    /// Returns the date `count` periods later. A negative number gives an
    /// earlier date. A step of a month or a year keeps the day of the month,
    /// or uses the last day of a shorter month, as [`Date::add_months`] does.
    /// Returns `None` if the result is outside
    /// the supported years.
    pub fn add_periods(&self, period: Period, count: i64) -> Option<Date> {
        match period {
            Period::Day => self.add_days(count),
            Period::Week => self.add_days(count.saturating_mul(DAYS_IN_WEEK)),
            Period::Month => self.add_months(count),
            Period::Year => self.add_months(count.saturating_mul(MONTHS_IN_YEAR)),
        }
    }

    /// Returns the number of days from this date to `other`. The number is
    /// negative if `other` is earlier.
    pub fn days_until(&self, other: Date) -> i64 {
        // `jiff` measures the span between two calendar dates in days. The
        // span between any two supported dates is in range.
        self.0
            .until(other.0)
            .map(|span| i64::from(span.get_days()))
            .expect("the span between two valid dates is representable")
    }

    fn checked(date: civil::Date) -> Option<Date> {
        if (0..=9999).contains(&date.year()) {
            Some(Date(date))
        } else {
            None
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}{DATE_SEPARATOR}{:02}{DATE_SEPARATOR}{:02}",
            self.0.year(),
            self.0.month(),
            self.0.day()
        )
    }
}

impl FromStr for Date {
    type Err = Error;

    /// Parses a date that a person typed, in the form `YYYY-MM-DD`.
    fn from_str(text: &str) -> Result<Date, Error> {
        Date::parse(text).ok_or_else(|| Error::BadDate(text.to_string()))
    }
}

/// A date is its text `YYYY-MM-DD` in JSON, also as the key of a map.
impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// A date and a time of day in the time zone of the user. The hour and the
/// minute are always in range, because [`LocalTime::new`] checks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    date: Date,
    hour: u32,
    minute: u32,
}

impl LocalTime {
    /// Returns `None` if the hour or the minute is out of range.
    pub fn new(date: Date, hour: u32, minute: u32) -> Option<LocalTime> {
        (hour < HOURS_IN_DAY && minute < MINUTES_IN_HOUR).then_some(LocalTime {
            date,
            hour,
            minute,
        })
    }

    /// Parses a time of day in the form `HH:MM` on a date.
    pub fn parse_time(date: Date, time: &str) -> Option<LocalTime> {
        let (hour, minute) = time.split_once(TIME_SEPARATOR)?;
        if hour.len() != 2 || minute.len() != 2 {
            return None;
        }
        LocalTime::new(date, hour.parse().ok()?, minute.parse().ok()?)
    }

    pub fn date(self) -> Date {
        self.date
    }

    pub fn hour(self) -> u32 {
        self.hour
    }

    pub fn minute(self) -> u32 {
        self.minute
    }

    /// Returns the minutes after midnight.
    pub fn minute_of_day(self) -> u32 {
        self.hour * MINUTES_IN_HOUR + self.minute
    }

    /// Returns the time of day in the form `HH:MM`.
    pub fn time(self) -> String {
        format!("{:02}{TIME_SEPARATOR}{:02}", self.hour, self.minute)
    }
}

/// Writes the date and the time of day as `YYYY-MM-DD HH:MM`. The log of
/// the pomodoro sessions and a stored timer have a start in this form.
impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{DATE_TIME_SEPARATOR}{}", self.date, self.time())
    }
}

/// One reading of a clock, in the local time zone. `cairn-core` does not
/// read the clock. A front end reads it one time for one command or one
/// request, and passes this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// The date and the time of day.
    pub local: LocalTime,
    /// The time in seconds after 1970-01-01 00:00 UTC. The pomodoro timer
    /// measures with it.
    pub now: i64,
}

impl Clock {
    /// Returns the date of the reading.
    pub fn today(&self) -> Date {
        self.local.date()
    }
}

fn digits(bytes: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(b - b'0');
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn parses_and_prints_the_same_text() {
        for text in ["2026-11-27", "2024-02-29", "0001-01-01", "9999-12-31"] {
            assert_eq!(d(text).to_string(), text);
        }
    }

    #[test]
    fn rejects_malformed_and_impossible_dates() {
        for text in [
            "2026-13-01",
            "2026-02-30",
            "2025-02-29",
            "2026-00-10",
            "2026-1-01",
            "2026/11/27",
            "2026-11-27 ",
            "abcd-ef-gh",
            "",
        ] {
            assert_eq!(Date::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_typed_date_parses_or_says_the_form() {
        assert_eq!("2026-11-27".parse(), Ok(d("2026-11-27")));
        let error = "tomorrow".parse::<Date>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "\"tomorrow\" is not a date. Write YYYY-MM-DD, such as 2026-11-27."
        );
    }

    #[test]
    fn a_local_time_prints_its_date_and_its_time_of_day() {
        let morning = LocalTime::new(d("2026-11-27"), 9, 5).unwrap();
        assert_eq!(morning.to_string(), "2026-11-27 09:05");
        assert_eq!(morning.time(), "09:05");
        let clock = Clock {
            local: morning,
            now: 0,
        };
        assert_eq!(clock.today(), d("2026-11-27"));
    }

    #[test]
    fn adds_days_across_month_and_year_ends() {
        assert_eq!(d("2026-12-31").add_days(1), Some(d("2027-01-01")));
        assert_eq!(d("2024-02-28").add_days(1), Some(d("2024-02-29")));
        assert_eq!(d("2026-03-01").add_days(-1), Some(d("2026-02-28")));
        assert_eq!(d("9999-12-31").add_days(1), None);
    }

    #[test]
    fn adds_months_and_clamps_the_day() {
        assert_eq!(d("2026-01-31").add_months(1), Some(d("2026-02-28")));
        assert_eq!(d("2024-01-31").add_months(1), Some(d("2024-02-29")));
        assert_eq!(d("2026-11-27").add_months(2), Some(d("2027-01-27")));
        assert_eq!(d("2026-01-15").add_months(-1), Some(d("2025-12-15")));
        assert_eq!(d("2024-02-29").add_months(12), Some(d("2025-02-28")));
    }

    #[test]
    fn counts_days_between_dates() {
        assert_eq!(d("2026-11-27").days_until(d("2026-12-01")), 4);
        assert_eq!(d("2026-12-01").days_until(d("2026-11-27")), -4);
        assert_eq!(d("2026-11-27").days_until(d("2026-11-27")), 0);
        assert_eq!(d("2026-01-01").days_until(d("2027-01-01")), 365);
    }

    #[test]
    fn a_week_starts_on_monday() {
        // 2026-11-27 is a Friday.
        assert_eq!(d("2026-11-27").weekday_index(), 4);
        assert_eq!(d("2026-11-23").weekday_index(), 0);
        assert_eq!(d("2026-11-29").weekday_index(), 6);
        assert_eq!(d("2026-11-27").week_start(), Some(d("2026-11-23")));
        assert_eq!(d("2026-11-23").week_start(), Some(d("2026-11-23")));
        // The week of the first day of a month can start in the month
        // before.
        assert_eq!(d("2026-11-01").week_start(), Some(d("2026-10-26")));
    }

    #[test]
    fn a_month_has_its_days() {
        assert_eq!(d("2026-11-27").month_start(), d("2026-11-01"));
        let november = d("2026-11-27").month_days();
        assert_eq!(november.len(), 30);
        assert_eq!(november.first(), Some(&d("2026-11-01")));
        assert_eq!(november.last(), Some(&d("2026-11-30")));
        // February has 29 days in a leap year.
        assert_eq!(d("2028-02-10").month_days().len(), 29);
        assert_eq!(d("2027-02-10").month_days().len(), 28);
        // The last month of the supported years has all its days.
        assert_eq!(d("9999-12-05").month_days().len(), 31);
    }

    #[test]
    fn knows_the_weekday() {
        assert_eq!(d("2026-11-27").weekday(), Weekday::Friday);
        assert_eq!(d("2024-02-29").weekday(), Weekday::Thursday);
    }

    #[test]
    fn orders_chronologically() {
        assert!(d("2026-11-27") < d("2026-12-01"));
        assert!(d("2025-12-31") < d("2026-01-01"));
    }
}
