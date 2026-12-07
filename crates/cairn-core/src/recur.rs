//! Repeating tasks. A repeating task has a recurrence tag, `rec`.
//!
//! A task with `rec:2w` repeats two weeks after the date of completion.
//! A task with `rec:+2w` repeats two weeks after the previous due date. The
//! `+` makes the interval strict, so a late completion does not delay the
//! later due dates.

use crate::date::{Date, Period};
use crate::task::{DEFER_KEY, RECURRENCE_KEY, Task};

/// The character at the start of a strict interval, as in `+2w`.
const STRICT_PREFIX: char = '+';
/// The characters for the units of an interval.
const UNIT_DAY: char = 'd';
const UNIT_WEEK: char = 'w';
const UNIT_MONTH: char = 'm';
const UNIT_YEAR: char = 'y';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recurrence {
    pub strict: bool,
    pub count: u32,
    pub unit: Period,
}

impl Recurrence {
    /// Parses the value of a recurrence tag, such as `3d`, `1w`, `+1m`, or
    /// `1y`.
    pub fn parse(value: &str) -> Option<Recurrence> {
        let (strict, rest) = match value.strip_prefix(STRICT_PREFIX) {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        let unit = match rest.chars().next_back()? {
            UNIT_DAY => Period::Day,
            UNIT_WEEK => Period::Week,
            UNIT_MONTH => Period::Month,
            UNIT_YEAR => Period::Year,
            _ => return None,
        };
        let number = &rest[..rest.len() - 1];
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let count: u32 = number.parse().ok()?;
        if count == 0 {
            return None;
        }
        Some(Recurrence {
            strict,
            count,
            unit,
        })
    }

    /// Returns the date one interval after `from`. Returns `None` if that
    /// date is outside the supported years.
    pub fn advance(&self, from: Date) -> Option<Date> {
        from.add_periods(self.unit, i64::from(self.count))
    }

    /// Returns the recurrence of a task, from its `rec` tag. Returns `None`
    /// for a task that does not repeat.
    pub fn of(task: &Task) -> Option<Recurrence> {
        Recurrence::parse(task.tag(RECURRENCE_KEY)?)
    }

    /// Returns the interval as the tag has it, without the mark of a
    /// strict interval: `2w` for `rec:2w` and for `rec:+2w`.
    pub fn interval(&self) -> String {
        let unit = match self.unit {
            Period::Day => UNIT_DAY,
            Period::Week => UNIT_WEEK,
            Period::Month => UNIT_MONTH,
            Period::Year => UNIT_YEAR,
        };
        format!("{}{unit}", self.count)
    }

    /// Returns the words that tell a person how the task repeats, such as
    /// `every 2w, from the due date` for a strict interval and
    /// `every 2w, from completion` for the other kind. Every front end
    /// shows these words.
    pub fn describe(&self) -> String {
        let from = if self.strict {
            "from the due date"
        } else {
            "from completion"
        };
        format!("every {}, {from}", self.interval())
    }
}

/// Builds the next task of a repeating task. Returns `None` if the task has
/// no valid recurrence tag, or if the next date is outside the supported
/// years.
///
/// The next task is open and has the same priority and the same text. The
/// dates of the next task follow these rules:
///
/// - If the task has a due date, the next task gets the new due date. The
///   defer date stays the same number of days before the due date.
/// - If the task has a defer date and no due date, the defer date moves.
/// - If the task has no due date and no defer date, the next task gets a
///   due date one interval after `completed_on`.
pub fn next_occurrence(task: &Task, completed_on: Date) -> Option<Task> {
    let recurrence = Recurrence::parse(task.tag(RECURRENCE_KEY)?)?;
    let due = task.due();
    let defer = task.defer();
    // The date that the other dates of the task keep their distance from.
    let anchor = due.or(defer);
    let next = match (recurrence.strict, anchor) {
        (true, Some(anchor)) => strict_next(&recurrence, anchor, completed_on)?,
        _ => recurrence.advance(completed_on)?,
    };

    let mut copy = task.clone();
    copy.uncomplete();
    if copy.creation_date().is_some() {
        // This call cannot fail, because the copy is not completed.
        let _ = copy.set_creation_date(Some(completed_on));
    }
    // A task with a due date, or with no dates, gets the new due date.
    if due.is_some() || defer.is_none() {
        copy.set_due(Some(next));
    }
    if let (Some(anchor), Some(date)) = (anchor, defer) {
        copy.set_date_tag(DEFER_KEY, next.add_days(anchor.days_until(date)));
    }
    Some(copy)
}

/// Returns the first date that is a whole number of intervals after
/// `anchor` and after `completed_on`. A task that a person completes late
/// then stays on the same weekday or the same day of the month. The next
/// task is not overdue at once. Returns `None` if the date is outside the
/// supported years.
///
/// Each date counts from `anchor` and not from the date before it, so that
/// the last day of a short month does not move the later dates. One month
/// after January 31 is the last day of February, and two months after it
/// is March 31.
fn strict_next(recurrence: &Recurrence, anchor: Date, completed_on: Date) -> Option<Date> {
    let mut steps = 1;
    loop {
        let interval = Recurrence {
            count: recurrence.count.checked_mul(steps)?,
            ..*recurrence
        };
        let next = interval.advance(anchor)?;
        if next > completed_on {
            return Some(next);
        }
        steps += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn a_tag_with_another_key_does_not_repeat_or_move() {
        let task = Task::parse("交房租 截止:2026-11-30 重复:+1m");
        assert!(next_occurrence(&task, d("2026-12-03")).is_none());

        let task = Task::parse("Plan trip due:2026-06-10 start:2026-06-01 rec:+1y");
        let next = next_occurrence(&task, d("2026-06-05")).unwrap();
        assert_eq!(
            next.to_string(),
            "Plan trip due:2027-06-10 start:2026-06-01 rec:+1y"
        );
    }

    #[test]
    fn describes_how_a_task_repeats() {
        let strict = Recurrence::of(&Task::parse("Pay rent due:2026-11-30 rec:+1m")).unwrap();
        assert_eq!(strict.interval(), "1m");
        assert_eq!(strict.describe(), "every 1m, from the due date");
        let loose = Recurrence::of(&Task::parse("Water plants rec:3d")).unwrap();
        assert_eq!(loose.interval(), "3d");
        assert_eq!(loose.describe(), "every 3d, from completion");
        // A task without the tag, or with a value that is no interval, does
        // not repeat.
        assert_eq!(Recurrence::of(&Task::parse("Call Bob")), None);
        assert_eq!(Recurrence::of(&Task::parse("Call Bob rec:often")), None);
    }

    #[test]
    fn parses_intervals() {
        assert_eq!(
            Recurrence::parse("3d"),
            Some(Recurrence {
                strict: false,
                count: 3,
                unit: Period::Day
            })
        );
        assert_eq!(
            Recurrence::parse("+1m"),
            Some(Recurrence {
                strict: true,
                count: 1,
                unit: Period::Month
            })
        );
        for bad in [
            "", "d", "+", "+w", "0d", "1", "1x", "-1d", "1.5w", "w1", "1 w",
        ] {
            assert_eq!(Recurrence::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn repeats_from_the_completion_day_by_default() {
        let mut task = Task::parse("(B) 2026-11-01 Water plants due:2026-11-20 rec:1w");
        task.complete(d("2026-11-27"));
        let next = next_occurrence(&task, d("2026-11-27")).unwrap();
        assert_eq!(
            next.to_string(),
            "(B) 2026-11-27 Water plants due:2026-12-04 rec:1w"
        );
    }

    #[test]
    fn strict_repeats_from_the_previous_due_date() {
        let task = Task::parse("Pay rent due:2026-11-30 rec:+1m");
        let next = next_occurrence(&task, d("2026-12-03")).unwrap();
        assert_eq!(next.to_string(), "Pay rent due:2026-12-30 rec:+1m");
    }

    #[test]
    fn a_late_strict_repeat_catches_up_past_the_date_of_completion() {
        // The task is three weeks late. The next date is the first Friday
        // after the completion, so the task keeps its weekday and is not
        // overdue.
        let task = Task::parse("Water plants due:2026-11-06 rec:+1w");
        let next = next_occurrence(&task, d("2026-11-27")).unwrap();
        assert_eq!(next.to_string(), "Water plants due:2026-12-04 rec:+1w");

        // The months count from the old due date, so the end of February
        // does not move the date to the 28th.
        let task = Task::parse("Pay rent due:2027-01-31 rec:+1m");
        let next = next_occurrence(&task, d("2027-03-02")).unwrap();
        assert_eq!(next.to_string(), "Pay rent due:2027-03-31 rec:+1m");

        // A defer date keeps its lead time to the new due date.
        let task = Task::parse("Report due:2026-11-06 t:2026-11-04 rec:+1w");
        let next = next_occurrence(&task, d("2026-11-20")).unwrap();
        assert_eq!(
            next.to_string(),
            "Report due:2026-11-27 t:2026-11-25 rec:+1w"
        );
    }

    #[test]
    fn the_defer_date_keeps_its_lead_time() {
        let task = Task::parse("File taxes due:2026-04-15 t:2026-04-01 rec:+1y");
        let next = next_occurrence(&task, d("2026-04-10")).unwrap();
        assert_eq!(
            next.to_string(),
            "File taxes due:2027-04-15 t:2027-04-01 rec:+1y"
        );
    }

    #[test]
    fn a_task_with_only_a_defer_date_moves_that_date() {
        let task = Task::parse("Check filters t:2026-11-01 rec:2m");
        let next = next_occurrence(&task, d("2026-11-27")).unwrap();
        assert_eq!(next.to_string(), "Check filters t:2027-01-27 rec:2m");
    }

    #[test]
    fn a_task_without_dates_gets_a_due_date() {
        let task = Task::parse("Back up laptop rec:1d");
        let next = next_occurrence(&task, d("2026-12-31")).unwrap();
        assert_eq!(next.to_string(), "Back up laptop rec:1d due:2027-01-01");
    }

    #[test]
    fn tasks_without_a_valid_rec_tag_do_not_repeat() {
        let on = d("2026-11-27");
        assert!(next_occurrence(&Task::parse("Call Bob"), on).is_none());
        assert!(next_occurrence(&Task::parse("Call Bob rec:often"), on).is_none());
    }
}
