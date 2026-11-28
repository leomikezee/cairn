//! What a calendar shows for each day.
//!
//! A front end with a month or a year of days marks the days that have
//! something. This module counts the tasks, the journal notes, and the
//! pomodoro sessions of each day, so that every front end marks the same
//! days.

use std::collections::{BTreeMap, BTreeSet};

use crate::date::Date;
use crate::note::{Note, NoteIndex};
use crate::pomodoro::Session;
use crate::vault::Vault;

/// The things of one day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaySummary<'a> {
    /// The number of open tasks that are due on the day, as the agenda
    /// shows them.
    pub due: usize,
    /// The number of tasks that were completed on the day, from every
    /// list.
    pub done: usize,
    /// The projects of the tasks of both counts, in the order of their
    /// names.
    pub projects: BTreeSet<&'a str>,
    /// The journal notes of the day, in index order. A day has one journal
    /// note unless two folders of the journal have a note for it.
    pub journal: Vec<&'a Note>,
    /// The number of pomodoro work sessions that started on the day and ran
    /// to their end. A break is not a pomodoro.
    pub pomodoros: usize,
}

/// Returns the summary of each day from `first` to `last` that has
/// something. A day with no task, no journal note, and no work session is
/// not in the result.
///
/// `today` decides which tasks the agenda hides, as in [`Vault::agenda`].
pub fn day_summaries<'a>(
    vault: &'a Vault,
    notes: &'a NoteIndex,
    sessions: &[Session],
    today: Date,
    first: Date,
    last: Date,
) -> BTreeMap<Date, DaySummary<'a>> {
    let in_range = |date: Date| date >= first && date <= last;
    let mut days: BTreeMap<Date, DaySummary<'a>> = BTreeMap::new();
    for (date, entry) in vault.agenda(today, last) {
        if in_range(date) {
            let day = days.entry(date).or_default();
            day.due += 1;
            day.projects.extend(entry.task.projects());
        }
    }
    for entry in vault.entries() {
        if let Some(date) = entry.task.completion_date().filter(|date| in_range(*date)) {
            let day = days.entry(date).or_default();
            day.done += 1;
            day.projects.extend(entry.task.projects());
        }
    }
    for note in notes.notes() {
        if let Some(date) = note.journal_date().filter(|date| in_range(*date)) {
            days.entry(date).or_default().journal.push(note);
        }
    }
    // The log holds only the sessions that ran to their end.
    for session in sessions {
        let date = session.start.date;
        if in_range(date) && !session.phase.is_break() {
            days.entry(date).or_default().pomodoros += 1;
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pomodoro::read_log;
    use crate::storage::MemoryStorage;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn each_day_with_something_has_its_counts() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Order tiles +kitchen due:2026-11-28\n\
                 Call Ann +garden +kitchen due:2026-11-28\n\
                 Pay rent due:2026-12-20\n\
                 Renew passport due:2026-11-10\n",
            ),
            (
                "done.txt",
                "x 2026-11-27 Buy milk +home\nx 2026-10-01 Old task\n",
            ),
            ("journal/2026-11-27.md", "# Friday\n"),
            ("journal/2026-12-25.md", "# Out of range\n"),
            ("notes/2026-11-28.md", "# Not a journal note\n"),
            (
                "pomodoro.txt",
                "2026-11-27 10:30 25m Order tiles\n\
                 2026-11-27 10:55 5m phase:short-break\n\
                 2026-11-27 11:00 25m\n",
            ),
        ]);
        let vault = Vault::load(&storage).unwrap();
        let notes = NoteIndex::load(&storage).unwrap();
        let sessions = read_log(&storage).unwrap();
        let days = day_summaries(
            &vault,
            &notes,
            &sessions,
            d("2026-11-27"),
            d("2026-11-23"),
            d("2026-11-29"),
        );

        // Only the two days with something are in the result. The tasks
        // and the notes outside the range do not count.
        let dates: Vec<Date> = days.keys().copied().collect();
        assert_eq!(dates, vec![d("2026-11-27"), d("2026-11-28")]);

        let friday = &days[&d("2026-11-27")];
        assert_eq!((friday.due, friday.done, friday.pomodoros), (0, 1, 2));
        assert_eq!(
            friday.projects.iter().copied().collect::<Vec<_>>(),
            ["home"]
        );
        assert_eq!(friday.journal.len(), 1);
        assert_eq!(friday.journal[0].title, "Friday");

        let saturday = &days[&d("2026-11-28")];
        assert_eq!((saturday.due, saturday.done, saturday.pomodoros), (2, 0, 0));
        // Each project is in the summary one time, in the order of the
        // names.
        assert_eq!(
            saturday.projects.iter().copied().collect::<Vec<_>>(),
            ["garden", "kitchen"]
        );
        assert!(saturday.journal.is_empty());
    }
}
