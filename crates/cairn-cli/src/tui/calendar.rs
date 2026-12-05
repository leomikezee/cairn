//! The places of the days of a calendar on the screen: the month grid and
//! the year grid of the Agenda tab. `cairn_core::calendar` gives the days of
//! a month and of a year. This module gives the size of a day on the screen,
//! the day at a place of the screen, and the kinds of line in a day. It
//! does not draw.

use cairn_core::calendar::{Month, Year};
use cairn_core::Date;

/// One line of a day of a grid. The theme gives each kind its style, and
/// the state of the Agenda tab gives each kind its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DayItem {
    /// The number of tasks that are due.
    Due(usize),
    /// The number of tasks that were completed on the day.
    Done(usize),
    /// The name of a project of the tasks of the day.
    Project(String),
    /// The text of the journal note of the day.
    Journal(String),
    /// The number of finished pomodoro work sessions.
    Pomodoros(usize),
}

/// The number of columns of the screen that one day of the small Gregorian
/// grid takes: two digits, one mark, and one space. The name of a weekday
/// has three letters, and it fits above a day.
const CELL_WIDTH: u16 = 4;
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
const MONTH_BORDER: u16 = 1;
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

    /// Returns the largest grid for a month that fits a part of the screen.
    /// Without room for a large grid, a 干支 month gets the small 干支 grid,
    /// which shows the day pillar of each day, and a Gregorian month gets
    /// the small Gregorian grid.
    pub fn for_month(month: &Month, width: u16, height: u16) -> Grid {
        let compact = if month.is_ganzhi() {
            Grid::COMPACT_GANZHI
        } else {
            Grid::COMPACT
        };
        Grid::fit(width, height, month.weeks().len(), compact)
    }

    /// Returns the largest grid that fits a part of the screen, for a month
    /// with this number of weeks. Returns the small grid `compact` if a day
    /// would be too narrow or too low for a line of text below its number.
    fn fit(width: u16, height: u16, weeks: usize, compact: Grid) -> Grid {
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
    /// Returns the places of the months for a part of the screen.
    /// `selected` is the position of the selected month in the year, from 0
    /// for the first month.
    pub fn fit(width: u16, height: u16, selected: usize) -> YearGrid {
        let columns = (width / MONTH_WIDTH).clamp(1, MAX_YEAR_COLUMNS);
        let visible = (height / MONTH_HEIGHT).max(1);
        let row = u16::try_from(selected).unwrap_or(u16::MAX) / columns;
        YearGrid {
            columns,
            first_row: row.saturating_add(1).saturating_sub(visible),
        }
    }

    /// Returns the column and the row of the top left corner of the border
    /// of a month, from the top left corner of the part of the screen.
    /// Returns `None` for a month above the first row that shows. `index`
    /// is the position of the month in the year, from 0.
    pub fn origin(&self, index: usize) -> Option<(u16, u16)> {
        let index = u16::try_from(index).ok()?;
        let row = (index / self.columns).checked_sub(self.first_row)?;
        Some((
            (index % self.columns) * MONTH_WIDTH,
            row.saturating_mul(MONTH_HEIGHT),
        ))
    }

    /// Returns the month at a place of the year, with the place inside the
    /// border of the month. The month is its position in the year, from 0,
    /// and it can be past the last month of the year. `column` and `row`
    /// count from the top left corner of the part of the screen.
    fn cell_at(&self, column: u16, row: u16) -> Option<(usize, u16, u16)> {
        let across = column / MONTH_WIDTH;
        if across >= self.columns {
            return None;
        }
        let down = row / MONTH_HEIGHT + self.first_row;
        let index = usize::from(down) * usize::from(self.columns) + usize::from(across);
        // The place inside the border of the month. A place on the border
        // is no day.
        let inside = (column % MONTH_WIDTH).checked_sub(MONTH_BORDER)?;
        let below = (row % MONTH_HEIGHT).checked_sub(MONTH_BORDER)?;
        if inside >= Grid::COMPACT.width() || below >= MONTH_INNER_ROWS {
            return None;
        }
        Some((index, inside, below))
    }
}

/// Returns the day at a place of the grid of a month. `column` and `row`
/// count from the top left corner of the grid, where the title starts.
pub fn month_date_at(month: &Month, column: u16, row: u16, grid: Grid) -> Option<Date> {
    let week = usize::from(row.checked_sub(HEADER_ROWS)? / grid.cell_height);
    let day = usize::from(column / grid.cell_width);
    *month.weeks().get(week)?.get(day)?
}

/// Returns the day at a place of the year. `column` and `row` count from
/// the top left corner of the part of the screen.
pub fn year_date_at(year: &Year, layout: YearGrid, column: u16, row: u16) -> Option<Date> {
    let (index, inside, below) = layout.cell_at(column, row)?;
    // A place after the last month is no day.
    let month = year.months().get(index)?;
    // Inside the border, the names of the weekdays are the only row above
    // the weeks. The small grid of the month view has one row more, for its
    // title.
    month_date_at(month, inside, below + (HEADER_ROWS - 1), Grid::COMPACT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn a_place_of_the_grid_gives_its_day() {
        let month = Month::gregorian(date(2026, 11, 27)).unwrap();
        // The title and the weekday names are not days.
        assert_eq!(month_date_at(&month, 0, 0, Grid::COMPACT), None);
        assert_eq!(month_date_at(&month, 0, 1, Grid::COMPACT), None);
        // The first week has only the Sunday.
        assert_eq!(month_date_at(&month, 0, 2, Grid::COMPACT), None);
        assert_eq!(
            month_date_at(&month, 24, 2, Grid::COMPACT),
            Some(date(2026, 11, 1))
        );
        assert_eq!(
            month_date_at(&month, 27, 2, Grid::COMPACT),
            Some(date(2026, 11, 1))
        );
        // Friday the 27th is in the fifth week.
        assert_eq!(
            month_date_at(&month, 16, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month_date_at(&month, 19, 6, Grid::COMPACT),
            Some(date(2026, 11, 27))
        );
        assert_eq!(
            month_date_at(&month, 20, 6, Grid::COMPACT),
            Some(date(2026, 11, 28))
        );
        // Places after the grid are not days.
        assert_eq!(month_date_at(&month, 28, 6, Grid::COMPACT), None);
        assert_eq!(month_date_at(&month, 0, 8, Grid::COMPACT), None);
    }

    #[test]
    fn the_grid_grows_with_the_screen() {
        // A small part of the screen gets the small grid.
        assert_eq!(Grid::fit(60, 20, 6, Grid::COMPACT), Grid::COMPACT);
        assert_eq!(Grid::fit(200, 8, 6, Grid::COMPACT), Grid::COMPACT);
        assert!(Grid::COMPACT.is_compact());
        assert_eq!(Grid::COMPACT.width(), 28);
        // The small 干支 grid has room for the day pillar.
        let ganzhi = Month::ganzhi(date(2026, 11, 27)).unwrap();
        assert_eq!(Grid::for_month(&ganzhi, 200, 8), Grid::COMPACT_GANZHI);
        assert_eq!(Grid::COMPACT_GANZHI.width(), 49);

        // The days share their borders. 106 columns give 15 for each day
        // and 1 for the last border. 27 rows give 4 for each of the 6
        // weeks, 2 for the header, and 1 for the last border.
        let grid = Grid::fit(106, 27, 6, Grid::COMPACT);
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
        assert_eq!(Grid::fit(106, 27, 4, Grid::COMPACT).cell_height, 6);
        // A large screen does not stretch the days without limit.
        assert_eq!(
            Grid::fit(400, 100, 5, Grid::COMPACT),
            Grid {
                cell_width: 28,
                cell_height: 7
            }
        );
    }

    #[test]
    fn a_place_of_a_large_grid_gives_its_day() {
        let month = Month::gregorian(date(2026, 11, 27)).unwrap();
        let grid = Grid {
            cell_width: 15,
            cell_height: 4,
        };
        // Friday the 27th is the fifth day of the fifth week.
        for (column, row) in [(60, 18), (74, 18), (60, 21), (74, 21)] {
            assert_eq!(
                month_date_at(&month, column, row, grid),
                Some(date(2026, 11, 27)),
                "{column} {row}"
            );
        }
        assert_eq!(
            month_date_at(&month, 75, 18, grid),
            Some(date(2026, 11, 28))
        );
        assert_eq!(month_date_at(&month, 60, 22, grid), None);
        assert_eq!(
            month_date_at(&month, 60, 17, grid),
            Some(date(2026, 11, 20))
        );
        assert_eq!(month_date_at(&month, 105, 18, grid), None);
        assert_eq!(month_date_at(&month, 60, 1, grid), None);
    }

    #[test]
    fn the_months_of_a_year_fit_the_screen() {
        // 130 columns have room for 4 months of 30 columns, and 40 rows
        // for the 3 rows of months of 9 rows.
        // November is the month at position 10.
        let grid = YearGrid::fit(130, 40, 10);
        assert_eq!(
            grid,
            YearGrid {
                columns: 4,
                first_row: 0
            }
        );
        assert_eq!(grid.origin(0), Some((0, 0)));
        assert_eq!(grid.origin(3), Some((90, 0)));
        assert_eq!(grid.origin(4), Some((0, 9)));
        assert_eq!(grid.origin(10), Some((60, 18)));

        // A narrow and low part of the screen shows one row of 2 months,
        // and it scrolls to the selected month.
        let small = YearGrid::fit(65, 10, 10);
        assert_eq!(
            small,
            YearGrid {
                columns: 2,
                first_row: 5
            }
        );
        assert_eq!(small.origin(10), Some((0, 0)));
        assert_eq!(small.origin(11), Some((30, 0)));
        assert_eq!(small.origin(9), None);
        assert_eq!(YearGrid::fit(65, 10, 0).first_row, 0);
        // A part that is too narrow for one month still shows one column.
        assert_eq!(YearGrid::fit(10, 5, 2).columns, 1);
    }

    #[test]
    fn a_place_of_the_year_gives_its_day() {
        let year = Year::gregorian(date(2026, 11, 27)).unwrap();
        let grid = YearGrid::fit(130, 40, year.selected_index());
        // November is the third month of the third row. Its border starts
        // at column 60 and row 18. Inside the border, the names of the
        // weekdays are the first row. The 27th is the fifth day of the
        // fifth week.
        assert_eq!(
            year_date_at(&year, grid, 60 + 1 + 16, 18 + 1 + 1 + 4),
            Some(date(2026, 11, 27))
        );
        // The first of January 2026 is a Thursday.
        assert_eq!(year_date_at(&year, grid, 1 + 12, 2), Some(date(2026, 1, 1)));
        // The border of a month, the names of the weekdays, and a place at
        // the right of the last month are not days.
        assert_eq!(year_date_at(&year, grid, 13, 0), None);
        assert_eq!(year_date_at(&year, grid, 13, 1), None);
        assert_eq!(year_date_at(&year, grid, 0, 2), None);
        assert_eq!(year_date_at(&year, grid, 29, 2), None);
        assert_eq!(year_date_at(&year, grid, 13, 8), None);
        assert_eq!(year_date_at(&year, grid, 125, 2), None);
        // In a year that scrolls, the first row that shows is not January.
        let small = YearGrid::fit(65, 10, year.selected_index());
        assert_eq!(
            year_date_at(&year, small, 1 + 16, 6),
            Some(date(2026, 11, 27))
        );

        // A 干支 year uses the same places for its 12 干支 months. The
        // 10th month starts on Saturday 2026-11-07, which is the sixth day
        // of the first week of that month.
        let ganzhi = Year::ganzhi(date(2026, 11, 27)).unwrap();
        let grid = YearGrid::fit(130, 40, ganzhi.selected_index());
        assert_eq!(
            year_date_at(&ganzhi, grid, 30 + 1 + 20, 18 + 1 + 1),
            Some(date(2026, 11, 7))
        );
    }
}
