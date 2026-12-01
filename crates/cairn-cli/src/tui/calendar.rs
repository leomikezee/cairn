//! The grids of days of the Agenda tab: the month grid and the year grid.
//! This module knows the days of a month, their places in a grid, and the
//! names of the weekdays and of the months. It does not draw.
//!
//! The month and the year are either Gregorian or 干支. A 干支 month runs
//! from a 节 to the day before the next 节, and a 干支 year runs from 立春
//! to the day before the next 立春. [`month`] and [`year`] choose the one
//! that the config asks for. A date outside the years of the 干支
//! calendar falls back to the Gregorian calendar.

use cairn_core::ganzhi::{GanZhiMonth, GanZhiYear};
use cairn_core::Date;

/// The number of days in a week.
const WEEK: usize = 7;
/// The number of columns of the screen that one day of the small Gregorian
/// grid takes: two digits, one mark, and one space. The name of a weekday
/// has three letters, and it fits above a day.
pub const CELL_WIDTH: u16 = 4;
/// The number of columns of one day of the small 干支 grid: two digits,
/// one mark, and the two characters of the day pillar. The days sit next
/// to each other, so that the grid still fits a narrow terminal.
pub const GANZHI_CELL_WIDTH: u16 = 7;
/// The number of days in a week, as a number of columns.
const DAYS: u16 = 7;
/// A day of a large grid is at least this wide. A narrower day has no room
/// for a useful part of a task.
const MIN_LARGE_WIDTH: u16 = 12;
/// A day of a large grid has its number in its top border and at least
/// one line of text below it. The bottom border is the top border of the
/// next week.
const MIN_LARGE_HEIGHT: u16 = 2;
/// The number of columns and of rows of the border that two days share in
/// a large grid.
pub const SHARED_BORDER: u16 = 1;
/// A day of the grid is at most this wide, so that the grid stays readable
/// on a wide screen.
const MAX_CELL_WIDTH: u16 = 28;
/// A day of the grid is at most this high.
const MAX_CELL_HEIGHT: u16 = 7;
/// The number of columns and of rows that the border of a month of the
/// year takes on each side.
pub const MONTH_BORDER: u16 = 1;
/// The number of columns of one month of the year: the 7 days of the small
/// Gregorian grid inside a border. The year view keeps the small Gregorian
/// grid, and its month titles name the 干支 months.
pub const MONTH_WIDTH: u16 = CELL_WIDTH * DAYS + 2 * MONTH_BORDER;
/// The number of rows of one month of the year inside its border: the
/// names of the weekdays and up to 6 weeks. The name of the month is in
/// the top border.
const MONTH_INNER_ROWS: u16 = 1 + 6;
/// The number of rows of one month of the year, with its border.
pub const MONTH_HEIGHT: u16 = MONTH_INNER_ROWS + 2 * MONTH_BORDER;
/// The largest number of months in one row of the year.
const MAX_YEAR_COLUMNS: u16 = 4;
/// The rows of the grid above the first week: the title and the names of
/// the weekdays.
pub const HEADER_ROWS: u16 = 2;
/// The names of the weekdays at the top of the grid. The week starts on
/// Monday.
pub const WEEKDAY_LABELS: [&str; WEEK] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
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

/// The size of one day of the grid on the screen. The grid grows with the
/// screen. A small grid shows a number and a mark for each day. A large
/// grid has a border around each day, with room for the contents of the
/// day inside.
///
/// In a large grid, two days that are next to each other share one line of
/// their borders. So the size of a day is the distance from its border to
/// the border of the next day, and the box of a day is one column wider and
/// one row higher than this size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// The number of columns from one day to the next day.
    pub cell_width: u16,
    /// The number of rows from one week to the next week.
    pub cell_height: u16,
}

impl Grid {
    /// The small Gregorian grid: two digits and a mark for each day, and
    /// one row for each week.
    pub const COMPACT: Grid = Grid {
        cell_width: CELL_WIDTH,
        cell_height: 1,
    };

    /// The small 干支 grid: two digits, a mark, the day pillar, and a
    /// space for each day, and one row for each week.
    pub const COMPACT_GANZHI: Grid = Grid {
        cell_width: GANZHI_CELL_WIDTH,
        cell_height: 1,
    };

    /// Returns the largest grid that fits a part of the screen, for a month
    /// with this number of weeks. Returns the small Gregorian grid if a day
    /// would be too narrow or too low for a line of text below its number.
    pub fn fit(width: u16, height: u16, weeks: usize) -> Grid {
        Grid::fit_with(width, height, weeks, Grid::COMPACT)
    }

    /// Returns the largest grid for the 干支 calendar. Without room for a
    /// large grid, the days show their day pillar in the small grid.
    pub fn fit_ganzhi(width: u16, height: u16, weeks: usize) -> Grid {
        Grid::fit_with(width, height, weeks, Grid::COMPACT_GANZHI)
    }

    fn fit_with(width: u16, height: u16, weeks: usize, compact: Grid) -> Grid {
        let weeks = u16::try_from(weeks.max(1)).unwrap_or(u16::MAX);
        // The last day of a week and the last week have a border of their
        // own at the far side, which takes one column and one row.
        let cell_width = (width.saturating_sub(SHARED_BORDER) / DAYS).min(MAX_CELL_WIDTH);
        let rows = height
            .saturating_sub(HEADER_ROWS)
            .saturating_sub(SHARED_BORDER);
        let cell_height = (rows / weeks).min(MAX_CELL_HEIGHT);
        if cell_width < MIN_LARGE_WIDTH || cell_height < MIN_LARGE_HEIGHT {
            return compact;
        }
        Grid {
            cell_width,
            cell_height,
        }
    }

    /// Returns true for a small grid.
    pub fn is_compact(self) -> bool {
        self.cell_height == 1
    }

    /// Returns the number of columns of the whole grid.
    pub fn width(self) -> u16 {
        self.cell_width * DAYS
    }
}

/// The places of the 12 months of a year on the screen. Each month is a
/// small grid. The months go from left to right and then down, in as many
/// columns as fit. If the months do not all fit, the rows of months scroll
/// so that the selected month shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearGrid {
    /// The number of months in one row.
    pub columns: u16,
    /// The first row of months that shows, from 0.
    pub first_row: u16,
}

impl YearGrid {
    /// Returns the places of the months for a part of the screen. `month`
    /// is the selected month, from 1 for the first month of the year.
    pub fn fit(width: u16, height: u16, month: u32) -> YearGrid {
        let columns = (width / MONTH_WIDTH).clamp(1, MAX_YEAR_COLUMNS);
        let visible = (height / MONTH_HEIGHT).max(1);
        let selected = month_index(month) / columns;
        YearGrid {
            columns,
            first_row: (selected + 1).saturating_sub(visible),
        }
    }

    /// Returns the column and the row of the top left corner of the border
    /// of a month, from the top left corner of the part of the screen.
    /// Returns `None` for a month above the first row that shows. `month`
    /// counts from 1.
    pub fn origin(&self, month: u32) -> Option<(u16, u16)> {
        let index = month_index(month);
        let row = (index / self.columns).checked_sub(self.first_row)?;
        Some((
            (index % self.columns) * MONTH_WIDTH,
            row.saturating_mul(MONTH_HEIGHT),
        ))
    }

    /// Returns the month at a place of the year, with the place inside the
    /// border of the month. The month counts from 0 from the first month
    /// of the year. `column` and `row` count from the top left corner of
    /// the part of the screen.
    pub fn cell_at(&self, column: u16, row: u16) -> Option<(usize, u16, u16)> {
        let across = column / MONTH_WIDTH;
        if across >= self.columns {
            return None;
        }
        let down = row / MONTH_HEIGHT + self.first_row;
        let number = u32::from(down) * u32::from(self.columns) + u32::from(across);
        if number >= 12 {
            return None;
        }
        // The place inside the border of the month. A place on the border
        // is no day.
        let inside = (column % MONTH_WIDTH).checked_sub(MONTH_BORDER)?;
        let below = (row % MONTH_HEIGHT).checked_sub(MONTH_BORDER)?;
        if inside >= Grid::COMPACT.width() || below >= MONTH_INNER_ROWS {
            return None;
        }
        Some((usize::try_from(number).ok()?, inside, below))
    }
}

/// Returns the position of a month in the year, from 0 for the first month.
fn month_index(month: u32) -> u16 {
    u16::try_from(month.clamp(1, 12) - 1).unwrap_or(0)
}

/// One week of the grid, from Monday to Sunday. A place before the first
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
    /// The short title of the month, for the border of a month of the
    /// year: `November 2026`, or `己亥月`.
    short_title: String,
    /// True for a 干支 month.
    ganzhi: bool,
}

impl Month {
    /// Returns the Gregorian month of a date.
    pub fn of(date: Date) -> Option<Month> {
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

    /// Returns the title of the grid, such as `November 2026`.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Returns the short title of the month, for the year grid.
    pub fn short_title(&self) -> &str {
        &self.short_title
    }

    /// Returns the days of the month, from the first day.
    pub fn days(&self) -> &[Date] {
        &self.days
    }

    /// Returns the weeks of the grid, from the week of the first day.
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

    /// Returns the day at a place of the grid. `column` and `row` count
    /// from the top left corner of the grid, where the title starts.
    pub fn date_at(&self, column: u16, row: u16, grid: Grid) -> Option<Date> {
        let week = usize::from(row.checked_sub(HEADER_ROWS)? / grid.cell_height);
        let day = usize::from(column / grid.cell_width);
        *self.weeks().get(week)?.get(day)?
    }
}

/// One year of the calendar: a Gregorian year, or a 干支 year that runs
/// from 立春 to the day before the next 立春.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Year {
    /// The months of the year, in order.
    months: Vec<Month>,
    /// The position of the selected month, from 0.
    selected: usize,
}

impl Year {
    /// Returns the Gregorian year of a date.
    pub fn of(date: Date) -> Option<Year> {
        Year::gregorian(date)
    }

    /// Returns the Gregorian year of a date.
    pub fn gregorian(date: Date) -> Option<Year> {
        let year = date.year();
        let months: Vec<Month> = (1..=12)
            .filter_map(|month| Date::new(year, month, 1).and_then(Month::of))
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

    /// Returns the position of the selected month, from 0.
    pub fn selected_index(&self) -> usize {
        self.selected
    }

    /// Returns the position of the selected month as a month of the year,
    /// from 1. The year grid uses the number.
    pub fn selected_number(&self) -> u32 {
        u32::try_from(self.selected + 1).unwrap_or(1)
    }

    /// Returns the day at a place of the year. `column` and `row` count
    /// from the top left corner of the part of the screen.
    pub fn date_at(&self, layout: YearGrid, column: u16, row: u16) -> Option<Date> {
        let (index, inside, below) = layout.cell_at(column, row)?;
        let month = self.months.get(index)?;
        // Inside the border, the names of the weekdays are the only row
        // above the weeks. The small grid of the month view has one row
        // more, for its title.
        month.date_at(inside, below + (HEADER_ROWS - 1), Grid::COMPACT)
    }
}

/// Returns the month of a day, Gregorian or 干支. A date outside the years
/// of the 干支 calendar shows the Gregorian month.
pub fn month(ganzhi: bool, date: Date) -> Option<Month> {
    if ganzhi {
        Month::ganzhi(date).or_else(|| Month::of(date))
    } else {
        Month::of(date)
    }
}

/// Returns the year of a day, Gregorian or 干支. A date outside the years
/// of the 干支 calendar shows the Gregorian year.
pub fn year(ganzhi: bool, date: Date) -> Option<Year> {
    if ganzhi {
        Year::ganzhi(date).or_else(|| Year::gregorian(date))
    } else {
        Year::of(date)
    }
}

/// Returns the same place in another 干支 month. A day that the new month
/// does not have becomes its last day. Returns `None` outside the years of
/// the 干支 calendar.
pub fn move_month(day: Date, steps: i64) -> Option<Date> {
    let month = GanZhiMonth::of(day)?;
    let target = month.shift(steps)?;
    let offset = month.first.days_until(day);
    let last = i64::try_from(target.days.len().saturating_sub(1)).ok()?;
    target.first.add_days(offset.min(last))
}

/// Returns the same place in another 干支 year. A day that the new month
/// does not have becomes its last day. Returns `None` outside the years of
/// the 干支 calendar.
pub fn move_year(day: Date, steps: i64) -> Option<Date> {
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
        let month = Month::of(date(2026, 11, 27)).unwrap();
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
        let february = Month::of(date(2027, 2, 14)).unwrap();
        assert_eq!(february.weeks().len(), 4);
        assert_eq!(february.days().len(), 28);
        // A leap year has one day more.
        assert_eq!(Month::of(date(2028, 2, 1)).unwrap().days().len(), 29);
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
        let gregorian = Month::of(date(2026, 11, 27)).unwrap();
        assert!(!gregorian.is_ganzhi());
        assert_eq!(gregorian.first(), date(2026, 11, 1));
        assert_eq!(gregorian.last(), date(2026, 11, 30));
        // A date outside the 干支 years falls back to the Gregorian month.
        assert!(Month::ganzhi(date(1582, 1, 1)).is_none());
    }

    #[test]
    fn a_place_of_the_grid_gives_its_day() {
        let month = Month::of(date(2026, 11, 27)).unwrap();
        // The title and the weekday names are not days.
        assert_eq!(month.date_at(0, 0, Grid::COMPACT), None);
        assert_eq!(month.date_at(0, 1, Grid::COMPACT), None);
        // The first week has only the Sunday.
        assert_eq!(month.date_at(0, 2, Grid::COMPACT), None);
        assert_eq!(month.date_at(24, 2, Grid::COMPACT), Some(date(2026, 11, 1)));
        assert_eq!(month.date_at(27, 2, Grid::COMPACT), Some(date(2026, 11, 1)));
        // Friday the 27th is in the fifth week.
        assert_eq!(
            month.date_at(16, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month.date_at(19, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month.date_at(20, 6, Grid::COMPACT),
            Some(date(2026, 11, 28))
        );
        // Places after the grid are not days.
        assert_eq!(month.date_at(28, 6, Grid::COMPACT), None);
        assert_eq!(month.date_at(0, 8, Grid::COMPACT), None);
    }

    #[test]
    fn the_grid_grows_with_the_screen() {
        // A small part of the screen gets the small grid.
        assert_eq!(Grid::fit(60, 20, 6), Grid::COMPACT);
        assert_eq!(Grid::fit(200, 8, 6), Grid::COMPACT);
        assert!(Grid::COMPACT.is_compact());
        assert_eq!(Grid::COMPACT.width(), 28);
        // The small 干支 grid has room for the day pillar.
        assert_eq!(Grid::fit_ganzhi(200, 8, 6), Grid::COMPACT_GANZHI);
        assert_eq!(Grid::COMPACT_GANZHI.width(), 49);

        // The days share their borders. 106 columns give 15 for each day
        // and 1 for the last border. 27 rows give 4 for each of the 6
        // weeks, 2 for the header, and 1 for the last border.
        let grid = Grid::fit(106, 27, 6);
        assert_eq!(
            grid,
            Grid {
                cell_width: 15,
                cell_height: 4
            }
        );
        assert!(!grid.is_compact());
        assert_eq!(grid.width(), 105);
        // A month with fewer weeks has higher days.
        assert_eq!(Grid::fit(106, 27, 4).cell_height, 6);
        // A large screen does not stretch the days without limit.
        assert_eq!(
            Grid::fit(400, 100, 5),
            Grid {
                cell_width: 28,
                cell_height: 7
            }
        );
    }

    #[test]
    fn a_place_of_a_large_grid_gives_its_day() {
        let month = Month::of(date(2026, 11, 27)).unwrap();
        let grid = Grid {
            cell_width: 15,
            cell_height: 4,
        };
        // Friday the 27th is the fifth day of the fifth week.
        for (column, row) in [(60, 18), (74, 18), (60, 21), (74, 21)] {
            assert_eq!(
                month.date_at(column, row, grid),
                Some(date(2026, 11, 27)),
                "{column} {row}"
            );
        }
        assert_eq!(month.date_at(75, 18, grid), Some(date(2026, 11, 28)));
        assert_eq!(month.date_at(60, 22, grid), None);
        assert_eq!(month.date_at(60, 17, grid), Some(date(2026, 11, 20)));
        assert_eq!(month.date_at(105, 18, grid), None);
        assert_eq!(month.date_at(60, 1, grid), None);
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
    }

    #[test]
    fn a_step_keeps_the_place_in_a_ganzhi_month_or_year() {
        // 2026-11-27 is 20 days after the first day of 己亥, which is
        // 2026-11-07. 庚子 starts on 2026-12-07, so the same place is
        // 2026-12-27.
        assert_eq!(move_month(date(2026, 11, 27), 1), Some(date(2026, 12, 27)));
        assert_eq!(move_month(date(2026, 11, 27), -1), Some(date(2026, 10, 28)));
        // The 2027 丁未 year has 辛亥 in the same place, and it starts on
        // 2027-11-07.
        assert_eq!(move_year(date(2026, 11, 27), 1), Some(date(2027, 11, 27)));
        assert_eq!(move_year(date(2026, 11, 27), -1), Some(date(2025, 11, 27)));
        assert_eq!(move_month(date(1582, 1, 15), 1), None);
    }

    #[test]
    fn the_months_of_a_year_fit_the_screen() {
        // 130 columns have room for 4 months of 30 columns, and 40 rows
        // for the 3 rows of months of 9 rows.
        let grid = YearGrid::fit(130, 40, 11);
        assert_eq!(
            grid,
            YearGrid {
                columns: 4,
                first_row: 0
            }
        );
        assert_eq!(grid.origin(1), Some((0, 0)));
        assert_eq!(grid.origin(4), Some((90, 0)));
        assert_eq!(grid.origin(5), Some((0, 9)));
        assert_eq!(grid.origin(11), Some((60, 18)));

        // A narrow and low part of the screen shows one row of 2 months,
        // and it scrolls to the selected month.
        let small = YearGrid::fit(65, 10, 11);
        assert_eq!(
            small,
            YearGrid {
                columns: 2,
                first_row: 5
            }
        );
        assert_eq!(small.origin(11), Some((0, 0)));
        assert_eq!(small.origin(12), Some((30, 0)));
        assert_eq!(small.origin(10), None);
        assert_eq!(YearGrid::fit(65, 10, 1).first_row, 0);
        // A part that is too narrow for one month still shows one column.
        assert_eq!(YearGrid::fit(10, 5, 3).columns, 1);
    }

    #[test]
    fn a_place_of_the_year_gives_its_day() {
        let year = Year::gregorian(date(2026, 11, 27)).unwrap();
        let grid = YearGrid::fit(130, 40, year.selected_number());
        // November is the third month of the third row. Its border starts
        // at column 60 and row 18. Inside the border, the names of the
        // weekdays are the first row. The 27th is the fifth day of the
        // fifth week.
        assert_eq!(
            year.date_at(grid, 60 + 1 + 16, 18 + 1 + 1 + 4),
            Some(date(2026, 11, 27))
        );
        // The first of January 2026 is a Thursday.
        assert_eq!(year.date_at(grid, 1 + 12, 2), Some(date(2026, 1, 1)));
        // The border of a month, the names of the weekdays, and a place at
        // the right of the last month are not days.
        assert_eq!(year.date_at(grid, 13, 0), None);
        assert_eq!(year.date_at(grid, 13, 1), None);
        assert_eq!(year.date_at(grid, 0, 2), None);
        assert_eq!(year.date_at(grid, 29, 2), None);
        assert_eq!(year.date_at(grid, 13, 8), None);
        assert_eq!(year.date_at(grid, 125, 2), None);
        // In a year that scrolls, the first row that shows is not January.
        let small = YearGrid::fit(65, 10, year.selected_number());
        assert_eq!(year.date_at(small, 1 + 16, 6), Some(date(2026, 11, 27)));

        // A 干支 year uses the same places for its 12 干支 months. The
        // 10th month starts on Saturday 2026-11-07, which is the sixth day
        // of the first week of that month.
        let ganzhi = Year::ganzhi(date(2026, 11, 27)).unwrap();
        let grid = YearGrid::fit(130, 40, ganzhi.selected_number());
        assert_eq!(
            ganzhi.date_at(grid, 30 + 1 + 20, 18 + 1 + 1),
            Some(date(2026, 11, 7))
        );
    }

    #[test]
    fn writes_a_date_in_words() {
        assert_eq!(long_date(date(2026, 11, 27)), "Friday 27 November 2026");
        assert_eq!(long_date(date(2027, 1, 4)), "Monday 4 January 2027");
    }
}
