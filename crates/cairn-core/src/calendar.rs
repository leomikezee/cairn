//! The months and the years that a calendar shows, and the steps between
//! them. Every front end draws its calendar from these values, so the
//! terminal, the web app, and the phone apps show the same days.
//!
//! A month and a year are either Gregorian or 干支. A 干支 month runs from
//! a 节 to the day before the next 节, and a 干支 year runs from 立春 to
//! the day before the next 立春. [`month`] and [`year`] choose the one that
//! the settings ask for. A date outside the years of the 干支 calendar falls
//! back to the Gregorian calendar.
//!
//! The week starts on Monday. This module does not know the size of a
//! screen.

use crate::agenda::DAYS_IN_WEEK;
use crate::date::Date;
use crate::ganzhi::{GanZhiMonth, GanZhiYear};

/// The number of days in a week, as the length of a [`Week`].
const WEEK: usize = 7;
/// The number of months in a year.
const MONTHS_IN_YEAR: i64 = 12;
/// The short names of the weekdays, from Monday, for the top of a grid.
pub const WEEKDAY_SHORT_NAMES: [&str; WEEK] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// The names of the weekdays, from Monday.
const WEEKDAY_NAMES: [&str; WEEK] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
/// The names of the months, from January.
const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// One week of a month, from Monday to Sunday. A place before the first
/// day or after the last day of the month is `None`.
pub type Week = [Option<Date>; WEEK];

/// One month of the calendar: a Gregorian month, or a 干支 month that runs
/// from one 节 to the day before the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Month {
    /// The first day of the month.
    first: Date,
    /// The last day of the month.
    last: Date,
    /// Every day of the month, from the first day.
    days: Vec<Date>,
    /// The title of the month, such as `November 2026` or
    /// `丙午年 己亥月 · 2026-11-07 – 2026-12-06`.
    title: String,
    /// The short title of the month, for a month of a year: `November
    /// 2026`, or `己亥月`.
    short_title: String,
    /// True for a 干支 month.
    ganzhi: bool,
}

impl Month {
    /// Returns the Gregorian month of a date.
    pub fn gregorian(date: Date) -> Option<Month> {
        let first = date.month_start()?;
        let days = first.month_days();
        let last = *days.last()?;
        let title = format!("{} {}", month_name(first), first.year());
        Some(Month {
            first,
            last,
            days,
            short_title: title.clone(),
            title,
            ganzhi: false,
        })
    }

    /// Returns the 干支 month of a date. Returns `None` outside the years
    /// of the 干支 calendar.
    pub fn ganzhi(date: Date) -> Option<Month> {
        GanZhiMonth::of(date).map(|month| Month::from_ganzhi(&month))
    }

    fn from_ganzhi(month: &GanZhiMonth) -> Month {
        let title = format!("{} · {} – {}", month.title(), month.first, month.last);
        Month {
            first: month.first,
            last: month.last,
            days: month.days.clone(),
            title,
            short_title: month.short_title(),
            ganzhi: true,
        }
    }

    /// Returns true for a 干支 month.
    pub fn is_ganzhi(&self) -> bool {
        self.ganzhi
    }

    /// Returns the first day of the month.
    pub fn first(&self) -> Date {
        self.first
    }

    /// Returns the last day of the month.
    pub fn last(&self) -> Date {
        self.last
    }

    /// Returns the title of the month, such as `November 2026`.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the short title of the month, for a month of a year.
    pub fn short_title(&self) -> &str {
        &self.short_title
    }

    /// Returns the days of the month, from the first day.
    pub fn days(&self) -> &[Date] {
        &self.days
    }

    /// Returns the weeks of the month, from the week of the first day.
    pub fn weeks(&self) -> Vec<Week> {
        let mut weeks: Vec<Week> = Vec::new();
        for &date in &self.days {
            let column = date.weekday_index();
            if column == 0 || weeks.is_empty() {
                weeks.push([None; WEEK]);
            }
            if let Some(week) = weeks.last_mut() {
                week[column] = Some(date);
            }
        }
        weeks
    }
}

/// One year of the calendar: a Gregorian year, or a 干支 year that runs
/// from 立春 to the day before the next 立春.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Year {
    /// The months of the year, in order.
    months: Vec<Month>,
    /// The position of the month of the date that made the year, from 0.
    selected: usize,
}

impl Year {
    /// Returns the Gregorian year of a date.
    pub fn gregorian(date: Date) -> Option<Year> {
        let year = date.year();
        let months: Vec<Month> = (1..=12)
            .filter_map(|month| Date::new(year, month, 1).and_then(Month::gregorian))
            .collect();
        if months.len() != MONTH_NAMES.len() {
            return None;
        }
        let selected = usize::try_from(date.month().saturating_sub(1)).ok()?;
        Some(Year { months, selected })
    }

    /// Returns the 干支 year of a date. Returns `None` outside the years of
    /// the 干支 calendar.
    pub fn ganzhi(date: Date) -> Option<Year> {
        let year = GanZhiYear::of(date)?;
        let months: Vec<Month> = year.months.iter().map(Month::from_ganzhi).collect();
        let selected = year.month_index(date)?;
        Some(Year { months, selected })
    }

    /// Returns the months of the year, in order.
    pub fn months(&self) -> &[Month] {
        &self.months
    }

    /// Returns the first day of the year.
    pub fn first(&self) -> Option<Date> {
        self.months.first().map(Month::first)
    }

    /// Returns the last day of the year.
    pub fn last(&self) -> Option<Date> {
        self.months.last().map(Month::last)
    }

    /// Returns the position of the month of the date that made the year,
    /// from 0.
    pub fn selected_index(&self) -> usize {
        self.selected
    }

    /// Returns the position of the month of the date that made the year,
    /// from 1.
    pub fn selected_number(&self) -> u32 {
        u32::try_from(self.selected + 1).unwrap_or(1)
    }
}

/// Returns the month of a day, Gregorian or 干支. A date outside the years
/// of the 干支 calendar gives the Gregorian month.
pub fn month(ganzhi: bool, date: Date) -> Option<Month> {
    if ganzhi {
        Month::ganzhi(date).or_else(|| Month::gregorian(date))
    } else {
        Month::gregorian(date)
    }
}

/// Returns the year of a day, Gregorian or 干支. A date outside the years
/// of the 干支 calendar gives the Gregorian year.
pub fn year(ganzhi: bool, date: Date) -> Option<Year> {
    if ganzhi {
        Year::ganzhi(date).or_else(|| Year::gregorian(date))
    } else {
        Year::gregorian(date)
    }
}

/// The unit of a step through the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day,
    Week,
    Month,
    Year,
}

/// Returns the day a number of periods after `day`, or before it for a
/// negative number. Returns `None` outside the supported years.
///
/// A step of a month or a year keeps the place of the day in its month. A
/// day that the new month does not have becomes its last day. With
/// `ganzhi`, a month is a 干支 month and a year is a 干支 year. A date
/// outside the years of the 干支 calendar steps by Gregorian months.
pub fn shift(day: Date, period: Period, steps: i64, ganzhi: bool) -> Option<Date> {
    match period {
        Period::Day => day.add_days(steps),
        Period::Week => day.add_days(steps.saturating_mul(DAYS_IN_WEEK)),
        Period::Month => ganzhi
            .then(|| ganzhi_month_shift(day, steps))
            .flatten()
            .or_else(|| day.add_months(steps)),
        Period::Year => ganzhi
            .then(|| ganzhi_year_shift(day, steps))
            .flatten()
            .or_else(|| day.add_months(steps.saturating_mul(MONTHS_IN_YEAR))),
    }
}

/// Returns the same place in another 干支 month. Returns `None` outside the
/// years of the 干支 calendar.
fn ganzhi_month_shift(day: Date, steps: i64) -> Option<Date> {
    let month = GanZhiMonth::of(day)?;
    let target = month.shift(steps)?;
    let offset = month.first.days_until(day);
    let last = i64::try_from(target.days.len().saturating_sub(1)).ok()?;
    target.first.add_days(offset.min(last))
}

/// Returns the same place in the same month of another 干支 year. Returns
/// `None` outside the years of the 干支 calendar.
fn ganzhi_year_shift(day: Date, steps: i64) -> Option<Date> {
    let year = GanZhiYear::of(day)?;
    let index = year.month_index(day)?;
    let target_year = year.shift(steps)?;
    let month = year.months.get(index)?;
    let target = target_year.months.get(index)?;
    let offset = month.first.days_until(day);
    let last = i64::try_from(target.days.len().saturating_sub(1)).ok()?;
    target.first.add_days(offset.min(last))
}

fn month_name(date: Date) -> &'static str {
    let index = usize::try_from(date.month().saturating_sub(1)).unwrap_or(0);
    MONTH_NAMES.get(index).copied().unwrap_or_default()
}

/// Returns a date in words, such as `Friday 27 November 2026`.
pub fn long_date(date: Date) -> String {
    format!(
        "{} {} {} {}",
        WEEKDAY_NAMES[date.weekday_index()],
        date.day(),
        month_name(date),
        date.year()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn a_month_has_its_days_in_weeks_from_monday() {
        // November 2026 starts on a Sunday and has 30 days.
        let month = Month::gregorian(date(2026, 11, 27)).unwrap();
        assert_eq!(month.title(), "November 2026");
        assert_eq!(month.days().len(), 30);
        let weeks = month.weeks();
        assert_eq!(weeks.len(), 6);
        assert_eq!(weeks[0][6], Some(date(2026, 11, 1)));
        assert!(weeks[0][..6].iter().all(Option::is_none));
        assert_eq!(weeks[1][0], Some(date(2026, 11, 2)));
        assert_eq!(weeks[4][4], Some(date(2026, 11, 27)));
        assert_eq!(weeks[5][0], Some(date(2026, 11, 30)));
        assert!(weeks[5][1..].iter().all(Option::is_none));

        // February 2027 starts on a Monday and has 28 days.
        let february = Month::gregorian(date(2027, 2, 14)).unwrap();
        assert_eq!(february.weeks().len(), 4);
        assert_eq!(february.days().len(), 28);
        // A leap year has one day more.
        assert_eq!(Month::gregorian(date(2028, 2, 1)).unwrap().days().len(), 29);
    }

    #[test]
    fn a_ganzhi_month_runs_from_one_jie_to_the_day_before_the_next() {
        let month = Month::ganzhi(date(2026, 11, 27)).unwrap();
        assert!(month.is_ganzhi());
        assert_eq!(month.short_title(), "己亥月");
        assert_eq!(month.title(), "丙午年 己亥月 · 2026-11-07 – 2026-12-06");
        assert_eq!(month.first(), date(2026, 11, 7));
        assert_eq!(month.last(), date(2026, 12, 6));
        assert_eq!(month.days().len(), 30);
        assert!(month.days().contains(&date(2026, 11, 7)));
        assert!(month.days().contains(&date(2026, 12, 6)));
        assert!(!month.days().contains(&date(2026, 11, 6)));
        // A Gregorian month of the same date has other days.
        let gregorian = Month::gregorian(date(2026, 11, 27)).unwrap();
        assert!(!gregorian.is_ganzhi());
        assert_eq!(gregorian.first(), date(2026, 11, 1));
        assert_eq!(gregorian.last(), date(2026, 11, 30));
        // A date outside the 干支 years has no 干支 month, and `month`
        // falls back to the Gregorian month.
        assert!(Month::ganzhi(date(1582, 1, 1)).is_none());
        assert!(!super::month(true, date(1582, 1, 1)).unwrap().is_ganzhi());
    }

    #[test]
    fn a_ganzhi_year_has_its_twelve_jie_months() {
        let year = Year::ganzhi(date(2026, 11, 27)).unwrap();
        assert!(year.months()[0].is_ganzhi());
        assert_eq!(year.first(), Some(date(2026, 2, 4)));
        assert_eq!(year.last(), Some(date(2027, 2, 3)));
        assert_eq!(year.months().len(), 12);
        assert_eq!(year.months()[0].short_title(), "庚寅月");
        assert_eq!(year.months()[9].short_title(), "己亥月");
        assert_eq!(year.months()[11].short_title(), "辛丑月");
        assert_eq!(year.selected_index(), 9);
        assert_eq!(year.selected_number(), 10);
        assert!(Year::ganzhi(date(1582, 1, 1)).is_none());
        // A Gregorian year starts in January.
        let gregorian = super::year(false, date(2026, 11, 27)).unwrap();
        assert_eq!(gregorian.first(), Some(date(2026, 1, 1)));
        assert_eq!(gregorian.selected_number(), 11);
    }

    #[test]
    fn a_step_keeps_the_place_in_a_month_or_a_year() {
        let day = date(2026, 11, 27);
        let step = |period, steps, ganzhi| shift(day, period, steps, ganzhi);
        assert_eq!(step(Period::Day, 1, false), Some(date(2026, 11, 28)));
        assert_eq!(step(Period::Week, -1, true), Some(date(2026, 11, 20)));
        assert_eq!(step(Period::Month, 1, false), Some(date(2026, 12, 27)));
        assert_eq!(step(Period::Year, 1, false), Some(date(2027, 11, 27)));
        // A day that the new month does not have becomes its last day.
        assert_eq!(
            shift(date(2027, 1, 31), Period::Month, 1, false),
            Some(date(2027, 2, 28))
        );

        // 2026-11-27 is 20 days after the first day of 己亥, which is
        // 2026-11-07. 庚子 starts on 2026-12-07, so the same place is
        // 2026-12-27.
        assert_eq!(step(Period::Month, 1, true), Some(date(2026, 12, 27)));
        assert_eq!(step(Period::Month, -1, true), Some(date(2026, 10, 28)));
        // The 2027 丁未 year has 辛亥 in the same place, and it starts on
        // 2027-11-07.
        assert_eq!(step(Period::Year, 1, true), Some(date(2027, 11, 27)));
        assert_eq!(step(Period::Year, -1, true), Some(date(2025, 11, 27)));
        // Outside the 干支 years, a step is a Gregorian month.
        assert_eq!(
            shift(date(1582, 1, 15), Period::Month, 1, true),
            Some(date(1582, 2, 15))
        );
    }

    #[test]
    fn writes_a_date_in_words() {
        assert_eq!(long_date(date(2026, 11, 27)), "Friday 27 November 2026");
        assert_eq!(long_date(date(2027, 1, 4)), "Monday 4 January 2027");
    }
}
