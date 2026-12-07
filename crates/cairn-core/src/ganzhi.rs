//! The 干支 calendar, written ganzhi in Latin letters, with the 24 solar
//! terms.
//!
//! The module keeps every use of the `tyme4rs` crate here, so the rest of
//! `cairn-core` sees a small, plain API. `tyme4rs` is based on the
//! Shou Xing astronomical calendar, 寿星天文历, and uses China Standard
//! Time for a solar term.
//!
//! A 干支 year starts at 立春, the start of spring. A 干支 month starts at
//! one of the 12 节: 立春, 惊蛰, 清明, 立夏, 芒种, 小暑, 立秋, 白露, 寒露,
//! 立冬, 大雪, and 小寒. A day has a year pillar, a month pillar, and a day
//! pillar. The month pillar changes at the 节, not at the first day of a
//! lunar month.
//!
//! The calculations cover the 干支 years 1583 through 3000. Cairn's
//! [`Date`] is a proleptic Gregorian date. `tyme4rs` uses the Julian
//! calendar before 1582-10-15. The two calendars agree from 1583 on.
//! The `tyme4rs` model is less accurate far from the present, so the range
//! stops where its solar terms still agree with the modern calendar. A date
//! outside the range has no 干支 value, and a front end shows the
//! Gregorian calendar for it.
//!
//! The module does not read the clock, the environment, or the network.

use std::fmt;

use tyme4rs::tyme::Tyme;
use tyme4rs::tyme::lunar::LUNAR_DAY_NAMES;
use tyme4rs::tyme::sixtycycle::{SixtyCycle, SixtyCycleMonth};
use tyme4rs::tyme::solar::SolarDay;

use crate::date::{Date, MONTHS_IN_YEAR};

/// The first 干支 year that the module calculates. It starts at 立春 1583.
const MIN_YEAR: i32 = 1583;
/// The last 干支 year that the module calculates.
const MAX_YEAR: i32 = 3000;
/// The last Gregorian year that can belong to a calculated 干支 year.
/// The last month of a 干支 year runs into the next Gregorian year.
const MAX_DATE_YEAR: i32 = MAX_YEAR + 1;
/// The number of names in the sexagenary cycle.
const CYCLE_LEN: u8 = 60;

/// The ten heavenly stems, from 甲.
const STEMS: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
/// The twelve earthly branches, from 子.
const BRANCHES: [&str; 12] = [
    "子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥",
];
/// The names of the lunar months, from 正月. `tyme4rs` has its own table,
/// `LUNAR_MONTH_NAMES`, but it does not name the last two months 冬月 and
/// 腊月, so Cairn keeps this one.
const LUNAR_MONTHS: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月",
];

/// One pair of a heavenly stem and an earthly branch: a 干支 name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StemBranch {
    /// The position in the sexagenary cycle, from 0 for 甲子.
    cycle: u8,
}

impl StemBranch {
    /// Builds a name from its position in the sexagenary cycle. Returns
    /// `None` for a position of 60 or more.
    pub fn from_cycle(cycle: u8) -> Option<StemBranch> {
        (cycle < CYCLE_LEN).then_some(StemBranch { cycle })
    }
}

/// Writes the name, such as 丙午. The heavenly stem comes first, and the
/// earthly branch comes after it.
impl fmt::Display for StemBranch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cycle = usize::from(self.cycle);
        f.write_str(STEMS[cycle % STEMS.len()])?;
        f.write_str(BRANCHES[cycle % BRANCHES.len()])
    }
}

/// The lunar date of a day. The names are the traditional Chinese names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LunarDate {
    /// The number of the lunar month, from 1 for 正月.
    pub month: u8,
    /// True for a leap month, such as 闰四月.
    pub leap: bool,
    /// The number of the lunar day, from 1 for 初一.
    pub day: u8,
}

impl LunarDate {
    /// Returns the name of the month, such as 十月 or 闰四月.
    pub fn month_name(&self) -> String {
        let index = usize::from(self.month.saturating_sub(1));
        let name = LUNAR_MONTHS.get(index).copied().unwrap_or_default();
        if self.leap {
            format!("闰{name}")
        } else {
            name.to_string()
        }
    }

    /// Returns the name of the day, such as 十九.
    pub fn day_name(&self) -> &'static str {
        let index = usize::from(self.day.saturating_sub(1));
        LUNAR_DAY_NAMES.get(index).copied().unwrap_or_default()
    }

    /// Returns the lunar date as a label, such as `农历十月十九`.
    pub fn label(&self) -> String {
        format!("农历{}{}", self.month_name(), self.day_name())
    }
}

/// The 干支 of a day: its year pillar, month pillar, and day pillar, with
/// its lunar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GanZhi {
    /// The year pillar, such as 丙午.
    pub year: StemBranch,
    /// The month pillar, such as 己亥.
    pub month: StemBranch,
    /// The day pillar, such as 乙巳.
    pub day: StemBranch,
    /// The lunar date of the day.
    pub lunar: LunarDate,
}

impl GanZhi {
    /// Returns the 干支 of a day. Returns `None` for a date outside the
    /// years that the module calculates.
    pub fn of(date: Date) -> Option<GanZhi> {
        let (solar, month, _) = lookup(date)?;
        let lunar = solar.get_lunar_day();
        let lunar_month = lunar.get_lunar_month();
        Some(GanZhi {
            year: stem_branch(month.get_sixty_cycle_year().get_sixty_cycle())?,
            month: stem_branch(month.get_sixty_cycle())?,
            day: stem_branch(solar.get_sixty_cycle_day().get_sixty_cycle())?,
            lunar: LunarDate {
                month: lunar_month.get_month() as u8,
                leap: lunar_month.is_leap(),
                day: lunar.get_day() as u8,
            },
        })
    }

    /// Returns the year pillar as a label, such as `丙午年`.
    pub fn year_label(&self) -> String {
        format!("{}年", self.year)
    }

    /// Returns the day pillar as a label, such as `乙巳日`.
    pub fn day_label(&self) -> String {
        format!("{}日", self.day)
    }
}

impl fmt::Display for GanZhi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}年 {}月 {}日", self.year, self.month, self.day)
    }
}

/// One 干支 month, from its 节 to the day before the next 节.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GanZhiMonth {
    /// The Gregorian year of the 立春 that starts the 干支 year.
    year: i32,
    /// The position of the month in the 干支 year, from 0 for the month of
    /// 立春.
    index: u8,
    /// The year pillar of the 干支 year.
    pub year_pillar: StemBranch,
    /// The pillar of the month.
    pub month_pillar: StemBranch,
    /// Every day of the month, from the first day. A month always has a
    /// day, because [`GanZhiMonth::at`] returns no month without one.
    days: Vec<Date>,
}

impl GanZhiMonth {
    /// Returns the month at a position of a 干支 year. `year` is the
    /// Gregorian year of the 立春 that starts the 干支 year, and `index`
    /// counts from 0 for the month of 立春. Returns `None` for a year that
    /// the module does not calculate or an index of 12 or more.
    pub fn at(year: i32, index: u8) -> Option<GanZhiMonth> {
        if !supported(year) || i64::from(index) >= MONTHS_IN_YEAR {
            return None;
        }
        let month = SixtyCycleMonth::from_index(year as isize, isize::from(index));
        let first = to_date(month.get_first_day().get_solar_day())?;
        let next = to_date(month.next(1).get_first_day().get_solar_day())?;
        let last = next.add_days(-1)?;
        let days: Vec<Date> = (0..=first.days_until(last))
            .filter_map(|offset| first.add_days(offset))
            .collect();
        if days.is_empty() {
            return None;
        }
        Some(GanZhiMonth {
            year,
            index,
            year_pillar: stem_branch(month.get_sixty_cycle_year().get_sixty_cycle())?,
            month_pillar: stem_branch(month.get_sixty_cycle())?,
            days,
        })
    }

    /// Returns the first day of the month, the day of its 节.
    pub fn first(&self) -> Date {
        self.days[0]
    }

    /// Returns the last day of the month, the day before the next 节.
    pub fn last(&self) -> Date {
        self.days[self.days.len() - 1]
    }

    /// Returns every day of the month, from the first day.
    pub fn days(&self) -> &[Date] {
        &self.days
    }

    /// Returns the days of the month and ends the month, so that a caller
    /// keeps the days without a copy.
    pub fn into_days(self) -> Vec<Date> {
        self.days
    }

    /// Returns the 干支 month of a day. Returns `None` for a date outside
    /// the years that the module calculates.
    pub fn of(date: Date) -> Option<GanZhiMonth> {
        let (_, month, year) = lookup(date)?;
        GanZhiMonth::at(year, month.get_index_in_year() as u8)
    }

    /// Returns the month that is a number of months before or after this
    /// one. A negative number gives an earlier month. Returns `None` if that
    /// month is outside the years that the module calculates.
    pub fn shift(&self, months: i64) -> Option<GanZhiMonth> {
        let total = i64::from(self.year) * MONTHS_IN_YEAR + i64::from(self.index) + months;
        let year = i32::try_from(total.div_euclid(MONTHS_IN_YEAR)).ok()?;
        let index = u8::try_from(total.rem_euclid(MONTHS_IN_YEAR)).ok()?;
        GanZhiMonth::at(year, index)
    }

    /// Returns true if the day is in this month.
    pub fn contains(&self, date: Date) -> bool {
        self.first() <= date && date <= self.last()
    }

    /// Returns the title of the month, such as `丙午年 己亥月`.
    pub fn title(&self) -> String {
        format!("{}年 {}月", self.year_pillar, self.month_pillar)
    }

    /// Returns the title without the year, such as `己亥月`.
    pub fn short_title(&self) -> String {
        format!("{}月", self.month_pillar)
    }
}

/// One 干支 year, from 立春 to the day before the next 立春.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GanZhiYear {
    /// The Gregorian year of the 立春 that starts the year.
    pub year: i32,
    /// The 12 months of the year, from the month of 立春.
    pub months: Vec<GanZhiMonth>,
}

impl GanZhiYear {
    /// Returns the 干支 year that starts at the 立春 of a Gregorian year.
    /// Returns `None` for a year that the module does not calculate.
    pub fn at(year: i32) -> Option<GanZhiYear> {
        if !supported(year) {
            return None;
        }
        let months = (0..MONTHS_IN_YEAR as u8)
            .map(|index| GanZhiMonth::at(year, index))
            .collect::<Option<Vec<GanZhiMonth>>>()?;
        Some(GanZhiYear { year, months })
    }

    /// Returns the 干支 year of a day. Returns `None` for a date outside
    /// the years that the module calculates.
    pub fn of(date: Date) -> Option<GanZhiYear> {
        let (_, _, year) = lookup(date)?;
        GanZhiYear::at(year)
    }

    /// Returns the year that is a number of years before or after this one.
    /// A negative number gives an earlier year. Returns `None` for a year
    /// that the module does not calculate.
    pub fn shift(&self, years: i64) -> Option<GanZhiYear> {
        let year = i64::from(self.year) + years;
        GanZhiYear::at(i32::try_from(year).ok()?)
    }

    /// Returns the position of the month that contains a day, from 0.
    /// Returns `None` if the day is not in the year.
    pub fn month_index(&self, date: Date) -> Option<usize> {
        self.months.iter().position(|month| month.contains(date))
    }
}

/// Returns the `tyme4rs` day of a date, its 干支 month, and the Gregorian
/// year of the 立春 that starts its 干支 year. Returns `None` for a date
/// outside the years that the module calculates.
fn lookup(date: Date) -> Option<(SolarDay, SixtyCycleMonth, i32)> {
    if !date_supported(date) {
        return None;
    }
    let solar = solar_day(date)?;
    let month = solar.get_sixty_cycle_day().get_sixty_cycle_month();
    let year = i32::try_from(month.get_sixty_cycle_year().get_year())
        .ok()
        .filter(|year| supported(*year))?;
    Some((solar, month, year))
}

/// Returns true if the module calculates this 干支 year.
fn supported(year: i32) -> bool {
    (MIN_YEAR..=MAX_YEAR).contains(&year)
}

/// Returns true if a Gregorian day can have a 干支 value. The last day
/// of a 干支 year can be in the next Gregorian year, so the last
/// Gregorian year is one more than the last 干支 year.
fn date_supported(date: Date) -> bool {
    (MIN_YEAR..=MAX_DATE_YEAR).contains(&date.year())
}

/// Converts a `tyme4rs` day to a Cairn date. Returns `None` for a day
/// outside the years that Cairn supports.
fn to_date(day: SolarDay) -> Option<Date> {
    Date::new(
        i32::try_from(day.get_year()).ok()?,
        day.get_month() as u32,
        day.get_day() as u32,
    )
}

/// Converts a Cairn date to a `tyme4rs` day. Returns `None` for a date that
/// `tyme4rs` does not have, such as a day in the reform gap of 1582.
fn solar_day(date: Date) -> Option<SolarDay> {
    SolarDay::new(
        date.year() as isize,
        date.month() as usize,
        date.day() as usize,
    )
    .ok()
}

/// Converts a `tyme4rs` cycle to a pillar. The cycle is always one of the
/// 60 names.
fn stem_branch(cycle: SixtyCycle) -> Option<StemBranch> {
    StemBranch::from_cycle(u8::try_from(cycle.get_index()).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn a_day_has_its_three_pillars_and_its_lunar_date() {
        let day = GanZhi::of(d("2026-11-27")).unwrap();
        assert_eq!(day.year.to_string(), "丙午");
        assert_eq!(day.month.to_string(), "己亥");
        assert_eq!(day.day.to_string(), "乙巳");
        assert_eq!(day.lunar.month_name(), "十月");
        assert_eq!(day.lunar.day_name(), "十九");
        assert_eq!(day.lunar.label(), "农历十月十九");
        assert_eq!(day.to_string(), "丙午年 己亥月 乙巳日");
        // The day pillar continues from one day to the next.
        assert_eq!(GanZhi::of(d("2026-11-28")).unwrap().day.to_string(), "丙午");
    }

    #[test]
    fn the_year_and_the_month_change_at_li_chun() {
        // 2026-02-03 is the last day of 乙巳 and of 己丑.
        let before = GanZhi::of(d("2026-02-03")).unwrap();
        assert_eq!(before.year.to_string(), "乙巳");
        assert_eq!(before.month.to_string(), "己丑");
        // 立春 2026 is on 2026-02-04. The year becomes 丙午 and the month
        // becomes 庚寅.
        let after = GanZhi::of(d("2026-02-04")).unwrap();
        assert_eq!(after.year.to_string(), "丙午");
        assert_eq!(after.month.to_string(), "庚寅");
        assert_eq!(after.day.to_string(), "己酉");
    }

    #[test]
    fn a_ganzhi_month_runs_from_one_jie_to_the_day_before_the_next() {
        let month = GanZhiMonth::of(d("2026-11-27")).unwrap();
        assert_eq!(month.title(), "丙午年 己亥月");
        assert_eq!(month.short_title(), "己亥月");
        assert_eq!(month.first(), d("2026-11-07"));
        assert_eq!(month.last(), d("2026-12-06"));
        assert_eq!(month.days().len(), 30);
        assert_eq!(month.days().first(), Some(&d("2026-11-07")));
        assert_eq!(month.days().last(), Some(&d("2026-12-06")));
        assert!(month.contains(d("2026-11-07")));
        assert!(month.contains(d("2026-12-06")));
        assert!(!month.contains(d("2026-11-06")));
        assert!(!month.contains(d("2026-12-07")));

        // The month before and the month after are next to it.
        let before = month.shift(-1).unwrap();
        assert_eq!(before.first(), d("2026-10-08"));
        assert_eq!(before.last(), d("2026-11-06"));
        let after = month.shift(1).unwrap();
        assert_eq!(after.first(), d("2026-12-07"));
        assert_eq!(after.last(), d("2027-01-04"));
        // The days of a month go to a caller without a copy.
        assert_eq!(after.into_days().len(), 29);
    }

    #[test]
    fn a_ganzhi_year_runs_from_li_chun_to_the_day_before_the_next() {
        let year = GanZhiYear::of(d("2026-11-27")).unwrap();
        assert_eq!(year.months[0].title(), "丙午年 庚寅月");
        assert_eq!(year.months[0].first(), d("2026-02-04"));
        assert_eq!(year.months[11].last(), d("2027-02-03"));
        assert_eq!(year.months.len(), 12);
        assert_eq!(year.months[0].short_title(), "庚寅月");
        assert_eq!(year.months[9].short_title(), "己亥月");
        assert_eq!(year.months[11].short_title(), "辛丑月");
        assert_eq!(year.month_index(d("2026-11-27")), Some(9));
        // 2026-02-03 belongs to the 乙巳 year.
        assert_eq!(
            GanZhiYear::of(d("2026-02-03")).unwrap().months[0]
                .year_pillar
                .to_string(),
            "乙巳"
        );
    }

    #[test]
    fn a_name_is_its_stem_and_its_branch() {
        let names = [(0, "甲子"), (11, "乙亥"), (42, "丙午"), (59, "癸亥")];
        for (cycle, name) in names {
            assert_eq!(StemBranch::from_cycle(cycle).unwrap().to_string(), name);
        }
        assert!(StemBranch::from_cycle(60).is_none());
    }

    #[test]
    fn dates_outside_the_supported_years_have_no_ganzhi() {
        // 1583 starts with 立春 on 1583-02-05, so January is in the 1582
        // year, which the module does not calculate.
        assert!(GanZhi::of(d("1583-01-01")).is_none());
        assert!(GanZhi::of(d("1583-02-05")).is_some());
        // The last supported 干支 year is 3000. Its last month runs into
        // 3001.
        assert!(GanZhi::of(d("3001-01-15")).is_some());
        assert!(GanZhi::of(d("3001-02-04")).is_none());
        assert!(GanZhi::of(d("3001-12-31")).is_none());
        assert!(GanZhi::of(d("9999-12-31")).is_none());
        assert!(GanZhiYear::at(1582).is_none());
        assert!(GanZhiYear::at(3000).is_some());
        assert!(GanZhiYear::at(3001).is_none());
    }
}
