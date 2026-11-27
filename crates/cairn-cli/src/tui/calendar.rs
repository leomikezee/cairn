//! The month grid of the calendar view. This module knows the days of a
//! month and their places in the grid. It does not draw.

use cairn_core::Date;

/// The number of days in a week.
const WEEK: usize = 7;
/// The number of columns of the screen that one day of the grid takes: two
/// digits and one mark.
pub const CELL_WIDTH: u16 = 3;
/// The number of days in a week, as a number of columns.
const DAYS: u16 = 7;
/// A day of a large grid is at least this wide. A narrower day has no room
/// for a useful part of a task.
const MIN_LARGE_WIDTH: u16 = 12;
/// A day of a large grid has at least its number and one line of text.
const MIN_LARGE_HEIGHT: u16 = 2;
/// A day of the grid is at most this wide, so that the grid stays readable
/// on a very wide screen.
const MAX_CELL_WIDTH: u16 = 28;
/// A day of the grid is at most this high.
const MAX_CELL_HEIGHT: u16 = 7;
/// The number of columns of one month of the year: the 7 days of the small
/// grid and 2 columns before the next month.
pub const MONTH_WIDTH: u16 = CELL_WIDTH * DAYS + 2;
/// The number of rows of one month of the year: the title, the names of
/// the weekdays, up to 6 weeks, and 1 row before the next month.
pub const MONTH_HEIGHT: u16 = HEADER_ROWS + 6 + 1;
/// The largest number of months in one row of the year.
const MAX_YEAR_COLUMNS: u16 = 4;
/// The rows of the grid above the first week: the title and the names of
/// the weekdays.
pub const HEADER_ROWS: u16 = 2;
/// The names of the weekdays at the top of the grid. The week starts on
/// Monday.
pub const WEEKDAY_LABELS: [&str; WEEK] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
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
/// grid has room for the tasks and the notes of each day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// The number of columns of one day.
    pub cell_width: u16,
    /// The number of rows of one day.
    pub cell_height: u16,
}

impl Grid {
    /// The small grid: two digits and a mark for each day, and one row for
    /// each week.
    pub const COMPACT: Grid = Grid {
        cell_width: CELL_WIDTH,
        cell_height: 1,
    };

    /// Returns the largest grid that fits a part of the screen, for a month
    /// with this number of weeks. Returns the small grid if a day would be
    /// too narrow or too low for a line of text below its number.
    pub fn fit(width: u16, height: u16, weeks: usize) -> Grid {
        let weeks = u16::try_from(weeks.max(1)).unwrap_or(u16::MAX);
        let cell_width = (width / DAYS).min(MAX_CELL_WIDTH);
        let cell_height = (height.saturating_sub(HEADER_ROWS) / weeks).min(MAX_CELL_HEIGHT);
        if cell_width < MIN_LARGE_WIDTH || cell_height < MIN_LARGE_HEIGHT {
            return Grid::COMPACT;
        }
        Grid {
            cell_width,
            cell_height,
        }
    }

    /// Returns true for the small grid.
    pub fn is_compact(self) -> bool {
        self == Grid::COMPACT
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
    /// is the selected month, from 1 for January.
    pub fn fit(width: u16, height: u16, month: u32) -> YearGrid {
        let columns = (width / MONTH_WIDTH).clamp(1, MAX_YEAR_COLUMNS);
        let visible = (height / MONTH_HEIGHT).max(1);
        let selected = month_index(month) / columns;
        YearGrid {
            columns,
            first_row: (selected + 1).saturating_sub(visible),
        }
    }

    /// Returns the column and the row of the top left corner of a month,
    /// from the top left corner of the part of the screen. Returns `None`
    /// for a month above the first row that shows. `month` counts from 1.
    pub fn origin(&self, month: u32) -> Option<(u16, u16)> {
        let index = month_index(month);
        let row = (index / self.columns).checked_sub(self.first_row)?;
        Some((
            (index % self.columns) * MONTH_WIDTH,
            row.saturating_mul(MONTH_HEIGHT),
        ))
    }

    /// Returns the day at a place of the year. `column` and `row` count
    /// from the top left corner of the part of the screen.
    pub fn date_at(&self, year: i32, column: u16, row: u16) -> Option<Date> {
        let across = column / MONTH_WIDTH;
        if across >= self.columns {
            return None;
        }
        let down = row / MONTH_HEIGHT + self.first_row;
        let number = u32::from(down * self.columns + across) + 1;
        let month = Month::of(Date::new(year, number, 1)?)?;
        month.date_at(column % MONTH_WIDTH, row % MONTH_HEIGHT, Grid::COMPACT)
    }
}

/// Returns the position of a month in the year, from 0 for January.
fn month_index(month: u32) -> u16 {
    u16::try_from(month.clamp(1, 12) - 1).unwrap_or(0)
}

/// Returns the Monday of the week of a date.
pub fn week_start(date: Date) -> Option<Date> {
    let back = i64::try_from(weekday_index(date)).unwrap_or(0);
    date.add_days(-back)
}

/// One week of the grid, from Monday to Sunday. A place before the first
/// day or after the last day of the month is `None`.
pub type Week = [Option<Date>; WEEK];

/// One month of the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    /// The first day of the month.
    first: Date,
}

impl Month {
    /// Returns the month of a date.
    pub fn of(date: Date) -> Option<Month> {
        let first = Date::new(date.year(), date.month(), 1)?;
        Some(Month { first })
    }

    /// Returns the title of the grid, such as `November 2026`.
    pub fn title(&self) -> String {
        format!("{} {}", month_name(self.first), self.first.year())
    }

    /// Returns the days of the month, from the first day.
    pub fn days(&self) -> Vec<Date> {
        let count = match self.first.add_months(1) {
            Some(next) => self.first.days_until(next),
            // The last month of the supported range has 31 days.
            None => 31,
        };
        (0..count)
            .filter_map(|offset| self.first.add_days(offset))
            .collect()
    }

    /// Returns the weeks of the grid, from the week of the first day.
    pub fn weeks(&self) -> Vec<Week> {
        let mut weeks: Vec<Week> = Vec::new();
        for date in self.days() {
            let column = weekday_index(date);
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

/// Returns the position of the weekday of a date, from 0 for Monday.
pub fn weekday_index(date: Date) -> usize {
    usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0)
}

fn month_name(date: Date) -> &'static str {
    let index = usize::try_from(date.month().saturating_sub(1)).unwrap_or(0);
    MONTH_NAMES.get(index).copied().unwrap_or_default()
}

/// Returns a date in words, such as `Friday 27 November 2026`.
pub fn long_date(date: Date) -> String {
    format!(
        "{} {} {} {}",
        WEEKDAY_NAMES[weekday_index(date)],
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
    fn a_place_of_the_grid_gives_its_day() {
        let month = Month::of(date(2026, 11, 27)).unwrap();
        // The title and the weekday names are not days.
        assert_eq!(month.date_at(0, 0, Grid::COMPACT), None);
        assert_eq!(month.date_at(0, 1, Grid::COMPACT), None);
        // The first week has only the Sunday.
        assert_eq!(month.date_at(0, 2, Grid::COMPACT), None);
        assert_eq!(month.date_at(18, 2, Grid::COMPACT), Some(date(2026, 11, 1)));
        assert_eq!(month.date_at(20, 2, Grid::COMPACT), Some(date(2026, 11, 1)));
        // Friday the 27th is in the fifth week.
        assert_eq!(
            month.date_at(12, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month.date_at(14, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month.date_at(15, 6, Grid::COMPACT),
            Some(date(2026, 11, 28))
        );
        // Places after the grid are not days.
        assert_eq!(month.date_at(21, 6, Grid::COMPACT), None);
        assert_eq!(month.date_at(0, 8, Grid::COMPACT), None);
    }

    #[test]
    fn the_grid_grows_with_the_screen() {
        // A small part of the screen gets the small grid.
        assert_eq!(Grid::fit(60, 20, 6), Grid::COMPACT);
        assert_eq!(Grid::fit(200, 8, 6), Grid::COMPACT);
        assert!(Grid::COMPACT.is_compact());
        assert_eq!(Grid::COMPACT.width(), 21);

        // 105 columns give 15 for each day, and 26 rows give 4 for each of
        // the 6 weeks below the 2 rows of the header.
        let grid = Grid::fit(105, 26, 6);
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
        assert_eq!(Grid::fit(105, 26, 4).cell_height, 6);
        // A very large screen does not stretch the days without limit.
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
    fn the_months_of_a_year_fit_the_screen() {
        // 100 columns have room for 4 months of 23 columns, and 30 rows
        // for 3 rows of months of 9 rows.
        let grid = YearGrid::fit(100, 30, 11);
        assert_eq!(
            grid,
            YearGrid {
                columns: 4,
                first_row: 0
            }
        );
        assert_eq!(grid.origin(1), Some((0, 0)));
        assert_eq!(grid.origin(4), Some((69, 0)));
        assert_eq!(grid.origin(5), Some((0, 9)));
        assert_eq!(grid.origin(11), Some((46, 18)));

        // A narrow and low part of the screen shows one row of 2 months,
        // and it scrolls to the selected month.
        let small = YearGrid::fit(50, 10, 11);
        assert_eq!(
            small,
            YearGrid {
                columns: 2,
                first_row: 5
            }
        );
        assert_eq!(small.origin(11), Some((0, 0)));
        assert_eq!(small.origin(12), Some((23, 0)));
        assert_eq!(small.origin(10), None);
        assert_eq!(YearGrid::fit(50, 10, 1).first_row, 0);
        // A part that is too narrow for one month still shows one column.
        assert_eq!(YearGrid::fit(10, 5, 3).columns, 1);
    }

    #[test]
    fn a_place_of_the_year_gives_its_day() {
        let grid = YearGrid::fit(100, 30, 11);
        // November is the third month of the third row. The 27th is the
        // fifth day of its fifth week.
        assert_eq!(
            grid.date_at(2026, 46 + 12, 18 + 6),
            Some(date(2026, 11, 27))
        );
        // The first of January 2026 is a Thursday.
        assert_eq!(grid.date_at(2026, 9, 2), Some(date(2026, 1, 1)));
        // The title of a month, the gap between two months, and a place at
        // the right of the last month are not days.
        assert_eq!(grid.date_at(2026, 9, 0), None);
        assert_eq!(grid.date_at(2026, 21, 2), None);
        assert_eq!(grid.date_at(2026, 95, 2), None);
        // In a year that scrolls, the first row that shows is not January.
        let small = YearGrid::fit(50, 10, 11);
        assert_eq!(small.date_at(2026, 12, 6), Some(date(2026, 11, 27)));
    }

    #[test]
    fn a_week_starts_on_monday() {
        assert_eq!(week_start(date(2026, 11, 27)), Some(date(2026, 11, 23)));
        assert_eq!(week_start(date(2026, 11, 23)), Some(date(2026, 11, 23)));
        assert_eq!(week_start(date(2026, 11, 1)), Some(date(2026, 10, 26)));
    }

    #[test]
    fn writes_a_date_in_words() {
        assert_eq!(long_date(date(2026, 11, 27)), "Friday 27 November 2026");
        assert_eq!(long_date(date(2027, 1, 4)), "Monday 4 January 2027");
    }
}
