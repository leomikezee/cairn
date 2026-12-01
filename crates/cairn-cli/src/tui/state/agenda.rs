//! The Agenda tab: its views, the keys that move between days and periods,
//! and the rows of each view.

use std::collections::BTreeMap;

use cairn_core::agenda::day_summaries;
use cairn_core::ganzhi::GanZhi;

use super::rows::{pomodoro_count, session_count, task_count};
use super::*;
use crate::tui::calendar::{self, long_date};

/// The number of days after today that the schedule of the Agenda tab
/// shows.
const AGENDA_DAYS: i64 = 30;
/// The text before a journal note, in a day of a large month grid and in
/// the week view.
const NOTE_ITEM_MARK: &str = "# ";
/// The number of days in a week.
const DAYS_IN_WEEK: i64 = 7;
/// The number of months in a year.
const MONTHS_IN_YEAR: i64 = 12;
/// The title above the journal note in the day view.
const JOURNAL_TITLE: &str = "Journal";
/// The text for a journal note that has no line of text yet. A day of a
/// calendar still shows that the day has a note.
const EMPTY_JOURNAL: &str = "journal";

/// Returns the text of a journal note in a day of a calendar: its label, or
/// a word if the note has no text yet. The day is already on the screen,
/// so the text does not repeat the date.
fn journal_text(note: &Note) -> String {
    match note.label() {
        "" => EMPTY_JOURNAL.to_string(),
        label => label.to_string(),
    }
}

impl App {
    /// Returns the view of the Agenda tab. Returns `None` in another tab.
    pub fn agenda_view(&self) -> Option<AgendaView> {
        (self.tab == Tab::Agenda).then_some(self.view)
    }

    /// Opens a view of the Agenda tab.
    pub fn set_view(&mut self, view: AgendaView) {
        if self.tab != Tab::Agenda {
            self.message = "the views belong to the Agenda tab".to_string();
            return;
        }
        self.view = view;
        self.focus = Focus::List;
        self.list_scroll = None;
        self.message.clear();
        self.refresh();
        self.select_first_task();
    }

    /// Opens the next view of the Agenda tab, or the view before for a
    /// negative step. The views go round.
    pub fn cycle_view(&mut self, step: isize) {
        let count = AgendaView::ALL.len();
        let position = AgendaView::ALL
            .iter()
            .position(|view| *view == self.view)
            .unwrap_or(0);
        let next = (position + count).saturating_add_signed(step) % count;
        self.set_view(AgendaView::ALL[next]);
    }

    /// Opens the view with more detail for the selected day: the month from
    /// the year, and the day from the month.
    pub fn zoom_in(&mut self) {
        match self.agenda_view() {
            Some(AgendaView::Year) => self.set_view(AgendaView::Month),
            Some(AgendaView::Month) => self.set_view(AgendaView::Day),
            _ => {}
        }
    }

    /// Returns the selected day while the Agenda tab shows a grid of days:
    /// the month or the year. A grid has no rows, and the keys that move
    /// the selection move the selected day.
    pub fn grid_day(&self) -> Option<Date> {
        match self.agenda_view() {
            Some(AgendaView::Month | AgendaView::Year) => Some(self.day),
            _ => None,
        }
    }

    /// Returns the date of today.
    pub fn today(&self) -> Date {
        self.today
    }

    /// Selects a day in the views of the Agenda tab.
    pub fn select_day(&mut self, day: Date) {
        self.focus = Focus::List;
        self.day = day;
        self.message.clear();
        // The day view and the week view show the tasks of the day.
        self.refresh();
        self.select_first_task();
    }

    /// Selects today.
    pub fn go_today(&mut self) {
        self.select_day(self.today);
    }

    /// Moves the selected day by a number of days.
    pub fn move_day(&mut self, days: i64) {
        if let Some(day) = self.day.add_days(days) {
            self.select_day(day);
        }
    }

    /// Moves the selected day by a number of months. A day that the new
    /// month does not have becomes its last day.
    pub fn move_month(&mut self, months: i64) {
        if let Some(day) = self.day.add_months(months) {
            self.select_day(day);
        }
    }

    /// Returns true if the Agenda tab shows the 干支 calendar.
    pub fn ganzhi(&self) -> bool {
        self.ganzhi
    }

    /// Turns the 干支 calendar on or off. The rows of the day view and the
    /// week view name the 干支 of each day.
    pub fn set_ganzhi(&mut self, on: bool) {
        self.ganzhi = on;
        self.refresh();
    }

    /// Returns the 干支 of a day, if the calendar is on and the day is in
    /// the years of the 干支 calendar.
    pub(crate) fn ganzhi_of(&self, day: Date) -> Option<GanZhi> {
        if self.ganzhi {
            GanZhi::of(day)
        } else {
            None
        }
    }

    /// Moves the selected day by the unit of the view: a day in the day
    /// view, a week in the week view, a month in the month view, and a year
    /// in the year view. With the 干支 calendar, a month is a 干支 month
    /// and a year is a 干支 year.
    pub fn move_period(&mut self, steps: i64) {
        match self.agenda_view() {
            Some(AgendaView::Day) => self.move_day(steps),
            Some(AgendaView::Week) => self.move_day(steps.saturating_mul(DAYS_IN_WEEK)),
            Some(AgendaView::Month) => {
                if self.ganzhi {
                    match calendar::move_month(self.day, steps) {
                        Some(day) => self.select_day(day),
                        // A date outside the 干支 years moves by a
                        // Gregorian month.
                        None => self.move_month(steps),
                    }
                } else {
                    self.move_month(steps);
                }
            }
            Some(AgendaView::Year) => {
                if self.ganzhi {
                    match calendar::move_year(self.day, steps) {
                        Some(day) => self.select_day(day),
                        None => self.move_month(steps.saturating_mul(MONTHS_IN_YEAR)),
                    }
                } else {
                    self.move_month(steps.saturating_mul(MONTHS_IN_YEAR));
                }
            }
            Some(AgendaView::Schedule) | None => {}
        }
    }

    /// Selects the first task of the rows, in the views that show the tasks
    /// of a day below a title. Without a task, the first row stays
    /// selected.
    pub(super) fn select_first_task(&mut self) {
        if !matches!(self.agenda_view(), Some(AgendaView::Day | AgendaView::Week)) {
            return;
        }
        let first = self
            .rows
            .iter()
            .position(|row| matches!(row.kind, RowKind::Task(..)));
        self.select_list(first.unwrap_or(0));
    }

    /// Returns the journal note of a day with its position in the note
    /// index.
    pub(super) fn journal_of(&self, day: Date) -> Option<(usize, &Note)> {
        self.notes
            .notes()
            .iter()
            .enumerate()
            .find(|(_, note)| note.journal_date() == Some(day))
    }

    /// Returns the pomodoro sessions of a day.
    pub(super) fn sessions_of(&self, day: Date) -> Vec<&Session> {
        self.sessions
            .iter()
            .filter(|session| session.start.date == day)
            .collect()
    }

    /// Returns the title of a day, such as
    /// `Friday 27 November 2026 (today)`. With the 干支 calendar, the title
    /// also names the three pillars and the lunar date.
    pub(super) fn day_title(&self, day: Date) -> String {
        let relative = relative_day(self.today.days_until(day));
        let mut title = format!("{} ({relative})", long_date(day));
        if let Some(ganzhi) = self.ganzhi_of(day) {
            title.push_str(&format!(" · {ganzhi} · {}", ganzhi.lunar.label()));
        }
        title
    }

    /// Returns the rows of the day view: the title of the day, the tasks
    /// that are due, the tasks that were completed on the day, the journal
    /// note, and the pomodoro sessions. The keys for a task work on the
    /// task rows.
    pub(super) fn day_rows(&self, day: Date) -> Vec<Row> {
        let due = self.vault.due_on(day, self.today);
        let mut rows = vec![
            title(self.day_title(day)),
            title(format!("Due: {}", due.len())),
        ];
        rows.extend(task_rows(&due).into_iter().map(indented));
        let done = self.vault.completed_on(day);
        rows.push(title(format!("Done: {}", done.len())));
        rows.extend(task_rows(&done).into_iter().map(indented));
        if let Some((index, note)) = self.journal_of(day) {
            rows.push(title(JOURNAL_TITLE.to_string()));
            rows.push(indented(Row {
                text: journal_text(note),
                kind: RowKind::Note(index),
            }));
        }
        let sessions = self.sessions_of(day);
        rows.push(title(format!("Pomodoro: {}", session_count(&sessions))));
        for session in sessions {
            rows.push(indented(heading(session.to_line())));
        }
        rows
    }

    /// Returns the rows of the week view: for each day from Monday to
    /// Sunday, the title of the day, the tasks that are due, the tasks that
    /// were completed on the day, the journal note, and the count of the
    /// pomodoro sessions.
    pub(super) fn week_rows(&self, day: Date) -> Vec<Row> {
        let Some(monday) = day.week_start() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for offset in 0..DAYS_IN_WEEK {
            let Some(date) = monday.add_days(offset) else {
                continue;
            };
            rows.push(title(self.day_title(date)));
            let due = self.vault.due_on(date, self.today);
            rows.extend(task_rows(&due).into_iter().map(indented));
            // A completed line starts with the completion marker, so it
            // differs from a task that is due.
            let done = self.vault.completed_on(date);
            rows.extend(task_rows(&done).into_iter().map(indented));
            if let Some((index, note)) = self.journal_of(date) {
                rows.push(indented(Row {
                    text: format!("{NOTE_ITEM_MARK}{}", journal_text(note)),
                    kind: RowKind::Note(index),
                }));
            }
            let sessions = self.sessions_of(date);
            if !sessions.is_empty() {
                rows.push(indented(heading(session_count(&sessions))));
            }
        }
        rows
    }

    /// Returns the short lines for each day that has something, from the
    /// first day to the last day. A grid marks these days, and a large
    /// month grid shows the lines in the day. A day has these lines, in
    /// this order:
    ///
    /// 1. One line with the number of tasks that are due.
    /// 2. One line with the number of tasks that were completed on the day.
    /// 3. One line for each project of the tasks of both lines, in the
    ///    order of their names.
    /// 4. One line for the journal note of the day.
    /// 5. One line with the number of finished pomodoro work sessions.
    pub fn month_items(&self, first: Date, last: Date) -> BTreeMap<Date, Vec<String>> {
        let days = day_summaries(
            &self.vault,
            &self.notes,
            &self.sessions,
            self.today,
            first,
            last,
        );
        days.into_iter()
            .map(|(date, day)| {
                // A day shows how many tasks are due, and not their texts.
                // The day view has the tasks.
                let mut lines = Vec::new();
                if day.due > 0 {
                    lines.push(task_count(day.due));
                }
                if day.done > 0 {
                    lines.push(format!("{} done", day.done));
                }
                // Each project has its own line, so that a narrow day shows
                // the whole name of each one.
                for name in &day.projects {
                    lines.push(format!("{PROJECT_PREFIX}{name}"));
                }
                for note in &day.journal {
                    lines.push(format!("{NOTE_ITEM_MARK}{}", journal_text(note)));
                }
                if day.pomodoros > 0 {
                    lines.push(pomodoro_count(day.pomodoros));
                }
                (date, lines)
            })
            .collect()
    }

    /// Returns the rows of the schedule: the tasks that are due in the next
    /// days, and the overdue tasks, with the earliest date first.
    pub(super) fn agenda_rows(&self) -> Vec<Row> {
        let Some(until) = self.today.add_days(AGENDA_DAYS) else {
            return Vec::new();
        };
        self.vault
            .agenda(self.today, until)
            .into_iter()
            .map(|(date, entry)| {
                let ganzhi = self
                    .ganzhi_of(date)
                    .map(|ganzhi| format!(" {}", ganzhi.day_label()))
                    .unwrap_or_default();
                Row {
                    text: format!(
                        "{date}{ganzhi}  {}  {}",
                        relative_day(self.today.days_until(date)),
                        entry.task.body()
                    ),
                    kind: RowKind::Task(*entry.list, entry.index),
                }
            })
            .collect()
    }
}
