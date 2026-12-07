//! The rows of a pane, and the small functions that build them.
//!
//! A row is one line of a list with the thing that the line shows. The
//! state builds rows for the list of each tab and for the details pane.

use cairn_core::pomodoro::{Session, Totals, totals};
use cairn_core::{Entry, ListKind, Note};

use crate::app::task_ref;

/// The text before a row that is below a title, in a list and in the
/// details pane. The review and the day view have such rows.
const REVIEW_INDENT: &str = "  ";

/// The thing that a row of the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A task at a line of a list.
    Task(ListKind, usize),
    /// A project, by its name.
    Project(String),
    /// A note, by its position in the note index.
    Note(usize),
    /// A line of text. No action works on it.
    Heading,
    /// A line of text below a title, such as a pomodoro session. No action
    /// works on it.
    Indented,
    /// The title of a group of rows, such as the name of a day or the
    /// count of the tasks that are due. No action works on it.
    Title,
    /// A folder of notes, by its path from the vault folder.
    Folder(String),
}

impl RowKind {
    /// Returns true for a row that is only text: a line or a title. A
    /// person cannot select such a row in the details pane, and no action
    /// works on it.
    pub fn is_text(&self) -> bool {
        matches!(self, RowKind::Heading | RowKind::Indented | RowKind::Title)
    }
}

/// One row of the list of a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The line that the list shows.
    pub text: String,
    pub kind: RowKind,
    /// The number of bytes of `text` before the thing that the row shows:
    /// the indent and the reference of a task, or the label of a line of
    /// the details. The theme shows them dim, and reads the rest by the
    /// kind of the row, so it does not look for them in the text.
    pub lead: usize,
}

/// The number of columns of the label of a line of the details of a task,
/// so that the values start in one column.
const LABEL_WIDTH: usize = 9;

/// Returns a line of the details with a label before its value, such as
/// `due       2026-11-28`. The label and the spaces after it are the lead
/// of the row.
pub(super) fn labeled(label: &str, value: &str, kind: RowKind) -> Row {
    let width = LABEL_WIDTH;
    let lead = format!("{label:<width$} ");
    Row {
        lead: lead.len(),
        text: format!("{lead}{value}"),
        kind,
    }
}

/// Returns a position that is in a pane with `count` rows. A position after
/// the last row becomes the last row. Every pane keeps its selection in
/// range with this function.
pub(super) fn clamp_row(index: usize, count: usize) -> usize {
    index.min(count.saturating_sub(1))
}

/// Returns a number of tasks in words, such as `1 task` and `3 tasks`.
pub(super) fn task_count(count: usize) -> String {
    if count == 1 {
        "1 task".to_string()
    } else {
        format!("{count} tasks")
    }
}

/// Returns a number of finished pomodoro work sessions in words, such as
/// `1 pomodoro` and `4 pomodoros`.
pub(super) fn pomodoro_count(count: usize) -> String {
    if count == 1 {
        "1 pomodoro".to_string()
    } else {
        format!("{count} pomodoros")
    }
}

/// Returns the line of a note in a list: its id and its label. A new
/// journal note has no label yet, so its line is the id alone.
pub(super) fn note_text(note: &Note) -> String {
    let line = format!("{}  {}", note.id, note.label());
    line.trim_end().to_string()
}

/// Returns a row that is the title of a group of rows.
pub(super) fn title(text: String) -> Row {
    Row {
        text,
        kind: RowKind::Title,
        lead: 0,
    }
}

/// Returns a row that is a line of text.
pub(super) fn heading(text: String) -> Row {
    Row {
        text,
        kind: RowKind::Heading,
        lead: 0,
    }
}

/// Returns the count of the pomodoro sessions of a day in words. The
/// minutes include the breaks.
pub(super) fn session_count(sessions: &[&Session]) -> String {
    let Totals { work, minutes, .. } = totals(sessions.iter().copied());
    format!("{work} work sessions, {minutes} minutes")
}

/// Returns a row with its line moved to the right, for a row below a title.
/// A line of text becomes an indented line. The indent is a part of the
/// lead of the row.
pub(super) fn indented(row: Row) -> Row {
    Row {
        lead: row.lead + REVIEW_INDENT.len(),
        text: format!("{REVIEW_INDENT}{}", row.text),
        kind: match row.kind {
            RowKind::Heading => RowKind::Indented,
            kind => kind,
        },
    }
}

/// Returns one row for each task, with its reference and its text.
pub(super) fn task_rows(entries: &[Entry<'_>]) -> Vec<Row> {
    // The references have one width, so that the texts of the tasks start
    // in one column.
    let references: Vec<String> = entries
        .iter()
        .map(|entry| task_ref(entry.list, entry.index))
        .collect();
    let width = references.iter().map(String::len).max().unwrap_or(0);
    entries
        .iter()
        .zip(references)
        .map(|(entry, reference)| {
            let lead = format!("{reference:<width$}  ");
            Row {
                lead: lead.len(),
                text: format!("{lead}{}", entry.task),
                kind: RowKind::Task(entry.list, entry.index),
            }
        })
        .collect()
}

/// Returns the names with a prefix before each one, as in `+kitchen +house`.
pub(super) fn prefixed(names: &[&str], prefix: char) -> String {
    let words: Vec<String> = names.iter().map(|name| format!("{prefix}{name}")).collect();
    words.join(" ")
}

/// Returns a number of days from today in words.
pub(super) fn relative_day(days: i64) -> String {
    match days {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        -1 => "yesterday".to_string(),
        days if days > 0 => format!("in {days} days"),
        days => format!("{} days ago", -days),
    }
}
