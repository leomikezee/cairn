//! Repeating tasks. A repeating task has a recurrence tag. The caller
//! passes the keys of the tag, and the default key is `rec`.
//!
//! A task with `rec:2w` repeats two weeks after the date of completion.
//! A task with `rec:+2w` repeats two weeks after the previous due date. The
//! `+` makes the interval strict, so a late completion does not delay the
//! later due dates.

use crate::date::Date;
use crate::task::{TagKeys, Task};

/// The character at the start of a strict interval, as in `+2w`.
const STRICT_PREFIX: char = '+';
/// The characters for the units of an interval.
const UNIT_DAY: char = 'd';
const UNIT_WEEK: char = 'w';
const UNIT_MONTH: char = 'm';
const UNIT_YEAR: char = 'y';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recurrence {
    pub strict: bool,
    pub count: u32,
    pub unit: Unit,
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
            UNIT_DAY => Unit::Day,
            UNIT_WEEK => Unit::Week,
            UNIT_MONTH => Unit::Month,
            UNIT_YEAR => Unit::Year,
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
        let count = i64::from(self.count);
        match self.unit {
            Unit::Day => from.add_days(count),
            Unit::Week => from.add_days(count * 7),
            Unit::Month => from.add_months(count),
            Unit::Year => from.add_months(count * 12),
        }
    }
}

/// Builds the next task of a repeating task. Returns `None` if the task has
/// no valid recurrence tag, or if the next date is outside the supported
/// years.
///
/// A defer date is the date in one of the defer tags of `keys`, such as
/// `t`. A task can have a defer date under each of those keys.
///
/// The next task is open and has the same priority and the same text. The
/// dates of the next task follow these rules:
///
/// - If the task has a due date, the next task gets the new due date. Each
///   defer date stays the same number of days before the due date.
/// - If the task has defer dates and no due date, the first defer date
///   moves one interval, and the other defer dates keep their distance from
///   it.
/// - If the task has no due date and no defer date, the next task gets a
///   due date one interval after `completed_on`.
///
/// `keys` holds the keys of the due tag, the recurrence tag, the priority
/// tag, and the defer tags.
pub fn next_occurrence(task: &Task, completed_on: Date, keys: &TagKeys) -> Option<Task> {
    let recurrence = Recurrence::parse(task.value_in(&keys.recurrence)?)?;
    let due = task.due(keys);
    let defers: Vec<(&str, Date)> = keys
        .defer
        .iter()
        .filter_map(|key| task.date_tag(key).map(|date| (key.as_str(), date)))
        .collect();
    // The date that the other dates of the task keep their distance from.
    let anchor = due.or(defers.first().map(|(_, date)| *date));
    let next = match (recurrence.strict, anchor) {
        (true, Some(anchor)) => strict_next(&recurrence, anchor, completed_on)?,
        _ => recurrence.advance(completed_on)?,
    };

    let mut copy = task.clone();
    copy.uncomplete(keys);
    if copy.creation_date().is_some() {
        // This call cannot fail, because the copy is not completed.
        let _ = copy.set_creation_date(Some(completed_on));
    }
    match anchor {
        Some(anchor) => {
            if due.is_some() {
                copy.set_due(Some(next), keys);
            }
            for (key, date) in &defers {
                let moved = next.add_days(anchor.days_until(*date));
                // This call cannot fail. The task has the tag, so the key is
                // a valid tag key.
                let _ = copy.set_date_tag(key, moved);
            }
        }
        None => copy.set_due(Some(next), keys),
    }
    Some(copy)
}

/// Returns the first date that is a whole number of intervals after
/// `anchor` and after `completed_on`. A task completed late then keeps its
/// rhythm, on the same weekday or the same day of the month, and the next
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

    /// The tag keys of the default settings.
    fn keys() -> TagKeys {
        TagKeys::default()
    }

    #[test]
    fn repeats_with_tag_keys_from_the_settings() {
        let keys = TagKeys {
            due: vec!["截止".to_string()],
            recurrence: vec!["重复".to_string(), "rec".to_string()],
            ..TagKeys::default()
        };
        let task = Task::parse("交房租 截止:2026-11-30 重复:+1m");
        let next = next_occurrence(&task, d("2026-12-03"), &keys).unwrap();
        assert_eq!(next.to_string(), "交房租 截止:2026-12-30 重复:+1m");

        // A key that the settings do not name has no meaning.
        let english = Task::parse("Pay rent due:2026-11-30 repeat:+1m");
        assert!(next_occurrence(&english, d("2026-12-03"), &keys).is_none());
    }

    #[test]
    fn parses_intervals() {
        assert_eq!(
            Recurrence::parse("3d"),
            Some(Recurrence {
                strict: false,
                count: 3,
                unit: Unit::Day
            })
        );
        assert_eq!(
            Recurrence::parse("+1m"),
            Some(Recurrence {
                strict: true,
                count: 1,
                unit: Unit::Month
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
        task.complete(d("2026-11-27"), &keys());
        let next = next_occurrence(&task, d("2026-11-27"), &keys()).unwrap();
        assert_eq!(
            next.to_string(),
            "(B) 2026-11-27 Water plants due:2026-12-04 rec:1w"
        );
    }

    #[test]
    fn strict_repeats_from_the_previous_due_date() {
        let task = Task::parse("Pay rent due:2026-11-30 rec:+1m");
        let next = next_occurrence(&task, d("2026-12-03"), &keys()).unwrap();
        assert_eq!(next.to_string(), "Pay rent due:2026-12-30 rec:+1m");
    }

    #[test]
    fn a_late_strict_repeat_catches_up_past_the_date_of_completion() {
        // Three weeks late. The next date is the first Friday after the
        // completion, so the task keeps its weekday and is not overdue.
        let task = Task::parse("Water plants due:2026-11-06 rec:+1w");
        let next = next_occurrence(&task, d("2026-11-27"), &keys()).unwrap();
        assert_eq!(next.to_string(), "Water plants due:2026-12-04 rec:+1w");

        // The months count from the old due date, so the end of February
        // does not move the date to the 28th.
        let task = Task::parse("Pay rent due:2027-01-31 rec:+1m");
        let next = next_occurrence(&task, d("2027-03-02"), &keys()).unwrap();
        assert_eq!(next.to_string(), "Pay rent due:2027-03-31 rec:+1m");

        // A defer date keeps its lead time to the new due date.
        let task = Task::parse("Report due:2026-11-06 t:2026-11-04 rec:+1w");
        let next = next_occurrence(&task, d("2026-11-20"), &keys()).unwrap();
        assert_eq!(
            next.to_string(),
            "Report due:2026-11-27 t:2026-11-25 rec:+1w"
        );
    }

    #[test]
    fn the_defer_date_keeps_its_lead_time() {
        let task = Task::parse("File taxes due:2026-04-15 t:2026-04-01 rec:+1y");
        let next = next_occurrence(&task, d("2026-04-10"), &keys()).unwrap();
        assert_eq!(
            next.to_string(),
            "File taxes due:2027-04-15 t:2027-04-01 rec:+1y"
        );
    }

    #[test]
    fn a_tag_that_is_not_a_defer_tag_does_not_move() {
        let task = Task::parse("File taxes due:2026-04-15 t:2026-04-01 rec:+1y");
        let none = TagKeys {
            defer: Vec::new(),
            ..TagKeys::default()
        };
        let next = next_occurrence(&task, d("2026-04-10"), &none).unwrap();
        assert_eq!(
            next.to_string(),
            "File taxes due:2027-04-15 t:2026-04-01 rec:+1y"
        );

        // Any key can be a defer tag.
        let task = Task::parse("Plan trip due:2026-06-10 start:2026-06-01 rec:+1y");
        let start = TagKeys {
            defer: vec!["start".to_string()],
            ..TagKeys::default()
        };
        let next = next_occurrence(&task, d("2026-06-05"), &start).unwrap();
        assert_eq!(
            next.to_string(),
            "Plan trip due:2027-06-10 start:2027-06-01 rec:+1y"
        );
    }

    #[test]
    fn a_task_with_only_a_defer_date_moves_that_date() {
        let task = Task::parse("Check filters t:2026-11-01 rec:2m");
        let next = next_occurrence(&task, d("2026-11-27"), &keys()).unwrap();
        assert_eq!(next.to_string(), "Check filters t:2027-01-27 rec:2m");
    }

    #[test]
    fn a_task_without_dates_gets_a_due_date() {
        let task = Task::parse("Back up laptop rec:1d");
        let next = next_occurrence(&task, d("2026-12-31"), &keys()).unwrap();
        assert_eq!(next.to_string(), "Back up laptop rec:1d due:2027-01-01");
    }

    #[test]
    fn tasks_without_a_valid_rec_tag_do_not_repeat() {
        let on = d("2026-11-27");
        assert!(next_occurrence(&Task::parse("Call Bob"), on, &keys()).is_none());
        assert!(next_occurrence(&Task::parse("Call Bob rec:often"), on, &keys()).is_none());
    }
}
