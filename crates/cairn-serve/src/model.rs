//! The JSON that the API sends. Each type here has a twin in
//! `web/src/api.ts`. The types copy what `cairn-core` computes, so the web
//! UI shows the vault as the terminal does and repeats no rule.

use std::collections::BTreeMap;

use cairn_core::agenda::{Day, DaySummary};
use cairn_core::calendar::Month;
use cairn_core::note::Link;
use cairn_core::pomodoro::{Lengths, Phase, Session};
use cairn_core::review::{Review, Section, SectionKind};
use cairn_core::{CheckedRef, Date, Entry, Note, NoteIndex, PartKind, ProjectSummary, Related};
use serde::Serialize;

/// One task with its place and the parts of its line.
#[derive(Debug, Clone, Serialize)]
pub struct TaskView {
    /// The reference with the code of the line, such as `todo:3:k7q`. A
    /// change through the API sends it back, and the server refuses it if
    /// the line changed in the meantime.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The list: `inbox`, `todo`, or `done`.
    pub list: &'static str,
    /// The line number in the file of the list. The first line is 1.
    pub line: usize,
    /// The whole line, as it is in the file.
    pub text: String,
    /// The text after the completion mark, the priority, and the dates.
    pub body: String,
    pub completed: bool,
    pub priority: Option<char>,
    pub created: Option<String>,
    pub completed_on: Option<String>,
    pub due: Option<String>,
    pub projects: Vec<String>,
    pub contexts: Vec<String>,
    /// The `key:value` tags, in the order of the line.
    pub tags: Vec<(String, String)>,
    /// The id of the note that the `note:` tag names.
    pub note: Option<String>,
    /// The parts of the line in order. Their texts, joined, are the line.
    pub parts: Vec<PartView>,
}

/// One part of a task line.
#[derive(Debug, Clone, Serialize)]
pub struct PartView {
    pub text: String,
    /// `space`, `completion`, `date`, `priority`, `project`, `context`,
    /// `due`, `tag`, or `text`.
    pub kind: &'static str,
}

/// Returns the name of a kind of part in the JSON.
fn part_kind(kind: PartKind) -> &'static str {
    match kind {
        PartKind::Space => "space",
        PartKind::CompletionMark => "completion",
        PartKind::Date => "date",
        PartKind::Priority(_) => "priority",
        PartKind::Project => "project",
        PartKind::Context => "context",
        PartKind::Due(_) => "due",
        PartKind::Tag => "tag",
        PartKind::Text => "text",
    }
}

fn date_text(date: Option<Date>) -> Option<String> {
    date.map(|date| date.to_string())
}

fn strings(words: Vec<&str>) -> Vec<String> {
    words.into_iter().map(str::to_string).collect()
}

impl TaskView {
    pub fn of(entry: &Entry<'_>) -> TaskView {
        let task = entry.task;
        TaskView {
            reference: CheckedRef::of(entry.list, entry.index, task).to_string(),
            list: entry.list.name(),
            line: entry.index + 1,
            text: task.to_string(),
            body: task.body().to_string(),
            completed: task.is_completed(),
            priority: task.priority(),
            created: date_text(task.creation_date()),
            completed_on: date_text(task.completion_date()),
            due: date_text(task.due()),
            projects: strings(task.projects()),
            contexts: strings(task.contexts()),
            tags: task
                .tags()
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            note: task.note_id().map(str::to_string),
            parts: task
                .parts()
                .into_iter()
                .map(|part| PartView {
                    kind: part_kind(part.kind),
                    text: part.text,
                })
                .collect(),
        }
    }

    pub fn all(entries: &[Entry<'_>]) -> Vec<TaskView> {
        entries.iter().map(TaskView::of).collect()
    }
}

/// The settings of the vault that the web UI needs, and the date of the
/// server.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    /// The date of the server, which decides what the views hide.
    pub today: String,
    /// True if the calendars show the 干支 calendar.
    pub ganzhi: bool,
    pub pomo: Lengths,
}

/// A list of tasks with a name.
#[derive(Debug, Clone, Serialize)]
pub struct TaskList {
    pub name: String,
    pub tasks: Vec<TaskView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectView {
    pub name: String,
    pub open: usize,
    pub next: usize,
}

impl ProjectView {
    pub fn of(summary: &ProjectSummary<'_>) -> ProjectView {
        ProjectView {
            name: summary.name.to_string(),
            open: summary.open,
            next: summary.next,
        }
    }
}

/// One project with its open tasks and its notes.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectDetail {
    pub name: String,
    pub tasks: Vec<TaskView>,
    pub notes: Vec<NoteSummary>,
}

/// A task of the agenda with its due date.
#[derive(Debug, Clone, Serialize)]
pub struct DueTask {
    pub date: String,
    pub task: TaskView,
}

/// A note in a list.
#[derive(Debug, Clone, Serialize)]
pub struct NoteSummary {
    /// The vault path, such as `notes/202611271030-tiles.md`.
    pub path: String,
    pub id: String,
    pub title: String,
    /// The text that a list shows beside the id: the title, or the first
    /// line of a journal note that has the date as its title.
    pub label: String,
    pub kind: Option<String>,
    pub tags: Vec<String>,
    /// The day of a journal note.
    pub journal: Option<String>,
}

impl NoteSummary {
    pub fn of(note: &Note) -> NoteSummary {
        NoteSummary {
            path: note.path.clone(),
            id: note.id.clone(),
            title: note.title.clone(),
            label: note.label().to_string(),
            kind: note.kind.clone(),
            tags: note.tags.clone(),
            journal: date_text(note.journal_date()),
        }
    }
}

/// One note with its text and the things that belong to it.
#[derive(Debug, Clone, Serialize)]
pub struct NoteView {
    #[serde(flatten)]
    pub summary: NoteSummary,
    pub aliases: Vec<String>,
    /// The whole text of the file.
    pub text: String,
    /// The lines after the front matter, without the blank lines at the
    /// start.
    pub body: String,
    /// The notes that the note links to, each one time, and the texts of the
    /// broken links, in the order of the links.
    pub links: Vec<LinkView>,
    /// Each target of a wikilink of the note, as it is in the text, with
    /// the path of the note that it names. The web UI makes the wikilinks
    /// of the text into links with it.
    pub wikilinks: Vec<WikiLink>,
    pub backlinks: Vec<NoteSummary>,
    pub projects: Vec<String>,
    /// The open tasks that refer to the note.
    pub tasks: Vec<TaskView>,
}

/// A wikilink: the note that it names, or the text of a broken link.
#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    pub note: Option<NoteSummary>,
    pub broken: Option<String>,
}

/// The target of one wikilink, the text before the first `|` or `#`.
#[derive(Debug, Clone, Serialize)]
pub struct WikiLink {
    pub target: String,
    /// The path of the note that the target names. `None` for a broken
    /// link.
    pub path: Option<String>,
}

impl NoteView {
    pub fn of(note: &Note, related: &Related<'_>, index: &NoteIndex) -> NoteView {
        NoteView {
            summary: NoteSummary::of(note),
            aliases: note.aliases.clone(),
            text: note.text.clone(),
            body: note.body_lines().collect::<Vec<_>>().join("\n"),
            wikilinks: note
                .links
                .iter()
                .map(|target| WikiLink {
                    target: target.clone(),
                    path: index.resolve(target).map(|found| found.path.clone()),
                })
                .collect(),
            links: related
                .links
                .iter()
                .map(|link| match link {
                    Link::To(target) => LinkView {
                        note: Some(NoteSummary::of(target)),
                        broken: None,
                    },
                    Link::Broken(text) => LinkView {
                        note: None,
                        broken: Some(text.to_string()),
                    },
                })
                .collect(),
            backlinks: related
                .backlinks
                .iter()
                .map(|note| NoteSummary::of(note))
                .collect(),
            projects: related
                .projects
                .iter()
                .map(|name| name.to_string())
                .collect(),
            tasks: TaskView::all(&related.tasks),
        }
    }
}

/// A folder of notes.
#[derive(Debug, Clone, Serialize)]
pub struct FolderView {
    pub path: String,
    /// The folder above, if the folder is not the top of the notes.
    pub parent: Option<String>,
    pub folders: Vec<FolderItem>,
    pub notes: Vec<NoteSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderItem {
    pub name: String,
    pub path: String,
    /// The number of notes in the folder and below it.
    pub notes: usize,
}

/// One pomodoro session of the log.
#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    /// The start as `YYYY-MM-DD HH:MM` in the time zone of the person.
    pub start: String,
    pub minutes: u32,
    /// `work`, `short-break`, or `long-break`.
    pub phase: &'static str,
    pub task: String,
}

impl SessionView {
    fn of(session: &Session) -> SessionView {
        SessionView {
            start: format!("{} {}", session.start.date(), session.start.time()),
            minutes: session.minutes,
            phase: session.phase.name(),
            task: session.task.clone(),
        }
    }
}

/// One day of the agenda.
#[derive(Debug, Clone, Serialize)]
pub struct DayView {
    pub date: String,
    pub due: Vec<TaskView>,
    pub done: Vec<TaskView>,
    pub journal: Option<NoteSummary>,
    pub sessions: Vec<SessionView>,
    /// The minutes of the work sessions of the day.
    pub work_minutes: u32,
}

impl DayView {
    pub fn of(day: &Day<'_>) -> DayView {
        DayView {
            date: day.date.to_string(),
            due: TaskView::all(&day.due),
            done: TaskView::all(&day.done),
            journal: day.journal.map(|(_, note)| NoteSummary::of(note)),
            sessions: day
                .sessions
                .iter()
                .map(|session| SessionView::of(session))
                .collect(),
            work_minutes: day
                .sessions
                .iter()
                .filter(|session| session.phase == Phase::Work)
                .map(|session| session.minutes)
                .sum(),
        }
    }
}

/// The counts of one day of a month or a year.
#[derive(Debug, Clone, Serialize)]
pub struct DayCounts {
    pub due: usize,
    pub done: usize,
    pub projects: Vec<String>,
    pub journal: Option<NoteSummary>,
    pub pomodoros: usize,
}

impl DayCounts {
    fn of(summary: &DaySummary<'_>) -> DayCounts {
        DayCounts {
            due: summary.due,
            done: summary.done,
            projects: summary
                .projects
                .iter()
                .map(|name| name.to_string())
                .collect(),
            journal: summary.journal.map(NoteSummary::of),
            pomodoros: summary.pomodoros,
        }
    }

    pub fn all(summaries: &BTreeMap<Date, DaySummary<'_>>) -> BTreeMap<String, DayCounts> {
        summaries
            .iter()
            .map(|(date, summary)| (date.to_string(), DayCounts::of(summary)))
            .collect()
    }
}

/// One month of a calendar, with its weeks from Monday to Sunday.
#[derive(Debug, Clone, Serialize)]
pub struct MonthView {
    pub title: String,
    pub short_title: String,
    pub ganzhi: bool,
    pub first: String,
    pub last: String,
    /// The days of each week. A place outside the month is `null`.
    pub weeks: Vec<Vec<Option<String>>>,
}

impl MonthView {
    pub fn of(month: &Month) -> MonthView {
        MonthView {
            title: month.title().to_string(),
            short_title: month.short_title().to_string(),
            ganzhi: month.is_ganzhi(),
            first: month.first().to_string(),
            last: month.last().to_string(),
            weeks: month
                .weeks()
                .iter()
                .map(|week| week.iter().map(|day| date_text(*day)).collect())
                .collect(),
        }
    }
}

/// A month with the counts of its days.
#[derive(Debug, Clone, Serialize)]
pub struct MonthDetail {
    #[serde(flatten)]
    pub month: MonthView,
    pub days: BTreeMap<String, DayCounts>,
}

/// The months of a year with the counts of their days.
#[derive(Debug, Clone, Serialize)]
pub struct YearView {
    pub months: Vec<MonthView>,
    pub days: BTreeMap<String, DayCounts>,
}

/// One section of the review.
#[derive(Debug, Clone, Serialize)]
pub struct SectionView {
    /// `inbox`, `unarchived`, `overdue`, `due_soon`, `context`, `tag`, or
    /// `done`.
    pub kind: &'static str,
    /// The title for a person, such as `Due in the next 7 days`.
    pub title: String,
    pub tasks: Vec<TaskView>,
}

impl SectionView {
    fn of(section: &Section<'_>) -> SectionView {
        SectionView {
            kind: match section.kind {
                SectionKind::Inbox => "inbox",
                SectionKind::Unarchived => "unarchived",
                SectionKind::Overdue => "overdue",
                SectionKind::DueSoon(_) => "due_soon",
                SectionKind::Context(_) => "context",
                SectionKind::Tag(_) => "tag",
                SectionKind::Done(_) => "done",
            },
            title: section.kind.title(),
            tasks: TaskView::all(&section.entries),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewView {
    pub sections: Vec<SectionView>,
    /// The projects that have an open task and no next action.
    pub stalled_projects: Vec<String>,
    pub done: SectionView,
}

impl ReviewView {
    pub fn of(review: &Review<'_>) -> ReviewView {
        ReviewView {
            sections: review.sections.iter().map(SectionView::of).collect(),
            stalled_projects: review
                .stalled_projects
                .iter()
                .map(|name| name.to_string())
                .collect(),
            done: SectionView::of(&review.done),
        }
    }
}
