//! Repeating tasks. A repeating task has a `rec:` tag.
//!
//! A task with `rec:2w` repeats two weeks after the date of completion.
//! A task with `rec:+2w` repeats two weeks after the previous due date. The
//! `+` makes the interval strict, so a late completion does not delay the
//! later due dates.

use crate::date::Date;
use crate::task::Task;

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
    /// Parses the value of a `rec:` tag, such as `3d`, `1w`, `+1m`, or `1y`.
    pub fn parse(value: &str) -> Option<Recurrence> {
        let (strict, rest) = match value.strip_prefix('+') {
            Some(rest) => (true, rest),
            None => (false, value),
        };
        let unit = match rest.chars().next_back()? {
            'd' => Unit::Day,
            'w' => Unit::Week,
            'm' => Unit::Month,
            'y' => Unit::Year,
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
        Some(Recurrence { strict, count, unit })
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
/// no valid `rec:` tag.
///
/// The next task is open and has the same priority and the same text. The
/// dates of the next task follow these rules:
///
/// - If the task has a due date, the next task gets the new due date. A
///   defer date, from the `t:` tag, stays the same number of days before
///   the due date.
/// - If the task has only a defer date, the next task gets the new defer
///   date.
/// - If the task has no due date and no defer date, the next task gets a
///   due date one interval after `completed_on`.
pub fn next_occurrence(task: &Task, completed_on: Date) -> Option<Task> {
    let recurrence = Recurrence::parse(task.tag("rec")?)?;
    let due = task.due();
    let threshold = task.threshold();
    let base = if recurrence.strict {
        due.or(threshold).unwrap_or(completed_on)
    } else {
        completed_on
    };
    let next = recurrence.advance(base)?;

    let mut copy = task.clone();
    copy.uncomplete();
    if copy.creation_date().is_some() {
        // This call cannot fail, because the copy is not completed.
        let _ = copy.set_creation_date(Some(completed_on));
    }
    match (due, threshold) {
        (Some(due), Some(threshold)) => {
            let lead = threshold.days_until(due);
            copy.set_due(Some(next));
            copy.set_threshold(next.add_days(-lead));
        }
        (None, Some(_)) => copy.set_threshold(Some(next)),
        _ => copy.set_due(Some(next)),
    }
    Some(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn parses_intervals() {
        assert_eq!(
            Recurrence::parse("3d"),
            Some(Recurrence { strict: false, count: 3, unit: Unit::Day })
        );
        assert_eq!(
            Recurrence::parse("+1m"),
            Some(Recurrence { strict: true, count: 1, unit: Unit::Month })
        );
        for bad in ["", "d", "+", "+w", "0d", "1", "1x", "-1d", "1.5w", "w1", "1 w"] {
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
        assert!(next_occurrence(&Task::parse("Call Bob"), d("2026-11-27")).is_none());
        assert!(next_occurrence(&Task::parse("Call Bob rec:often"), d("2026-11-27")).is_none());
    }
}
