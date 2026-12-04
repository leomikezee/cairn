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
use crate::vault::{Entry, Vault};

/// The number of days of a week. In every calendar of Cairn, a week starts
/// on Monday.
pub const DAYS_IN_WEEK: i64 = 7;

/// Everything of one day, for a view of one day or of a week. Every front
/// end shows the same things for a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day<'a> {
    pub date: Date,
    /// The open tasks that are due on the day, as the agenda shows them.
    pub due: Vec<Entry<'a>>,
    /// The tasks that were completed on the day, from every list.
    pub done: Vec<Entry<'a>>,
    /// The journal note of the day, with its position in the note index.
    pub journal: Option<(usize, &'a Note)>,
    /// The pomodoro sessions and breaks that started on the day, in the
    /// order of the log.
    pub sessions: Vec<&'a Session>,
}

/// Returns everything of the day `date`. `today` decides which tasks the
/// agenda hides, as in [`Vault::agenda`].
pub fn day<'a>(
    vault: &'a Vault,
    notes: &'a NoteIndex,
    sessions: &'a [Session],
    today: Date,
    date: Date,
) -> Day<'a> {
    Day {
        date,
        due: vault.due_on(date, today),
        done: vault.completed_on(date),
        journal: notes
            .notes()
            .iter()
            .enumerate()
            .find(|(_, note)| note.journal_date() == Some(date)),
        sessions: sessions
            .iter()
            .filter(|session| session.start.date == date)
            .collect(),
    }
}

/// Returns the days of the week of `date`, from Monday to Sunday. A day
/// outside the supported years is not in the result.
pub fn week<'a>(
    vault: &'a Vault,
    notes: &'a NoteIndex,
    sessions: &'a [Session],
    today: Date,
    date: Date,
) -> Vec<Day<'a>> {
    let Some(monday) = date.week_start() else {
        return Vec::new();
    };
    (0..DAYS_IN_WEEK)
        .filter_map(|offset| monday.add_days(offset))
        .map(|date| day(vault, notes, sessions, today, date))
        .collect()
}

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

    #[test]
    fn a_day_has_its_tasks_its_journal_note_and_its_sessions() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Order tiles due:2026-11-28\nPay rent due:2026-12-20\n",
            ),
            ("done.txt", "x 2026-11-27 Buy milk\n"),
            ("journal/2026-11-27.md", "# Friday\n"),
            (
                "pomodoro.txt",
                "2026-11-27 10:30 25m Order tiles\n2026-11-28 09:00 25m\n",
            ),
        ]);
        let vault = Vault::load(&storage).unwrap();
        let notes = NoteIndex::load(&storage).unwrap();
        let sessions = read_log(&storage).unwrap();
        let today = d("2026-11-27");
        let lines = |entries: &[Entry<'_>]| -> Vec<String> {
            entries.iter().map(|entry| entry.task.to_string()).collect()
        };

        let friday = day(&vault, &notes, &sessions, today, today);
        assert!(friday.due.is_empty());
        assert_eq!(lines(&friday.done), vec!["x 2026-11-27 Buy milk"]);
        assert_eq!(
            friday.journal.map(|(_, note)| note.title.as_str()),
            Some("Friday")
        );
        assert_eq!(friday.sessions.len(), 1);

        let saturday = day(&vault, &notes, &sessions, today, d("2026-11-28"));
        assert_eq!(lines(&saturday.due), vec!["Order tiles due:2026-11-28"]);
        assert_eq!(saturday.journal, None);
        assert_eq!(saturday.sessions[0].to_line(), "2026-11-28 09:00 25m");

        // The week of a day runs from Monday to Sunday.
        let week = week(&vault, &notes, &sessions, today, today);
        let dates: Vec<String> = week.iter().map(|day| day.date.to_string()).collect();
        assert_eq!(
            dates,
            vec![
                "2026-11-23",
                "2026-11-24",
                "2026-11-25",
                "2026-11-26",
                "2026-11-27",
                "2026-11-28",
                "2026-11-29",
            ]
        );
        assert_eq!(week[4], friday);
    }
}
