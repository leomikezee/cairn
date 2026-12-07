//! The JSON that the API sends. Each type here has a twin in
//! `web/src/api.ts`. The types copy what `cairn-core` computes, so the web
//! UI shows the vault as the terminal does and repeats no rule.

use std::collections::BTreeMap;

use cairn_core::agenda::{Day, DaySummary};
use cairn_core::browse::Folder;
use cairn_core::calendar::Month;
use cairn_core::note::{BodyPart, Link, body_parts};
use cairn_core::pomodoro::{Lengths, Phase, Session};
use cairn_core::recur::Recurrence;
use cairn_core::review::{Review, Section};
use cairn_core::{CheckedRef, Date, Entry, Note, NoteIndex, Related};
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
    pub created: Option<Date>,
    pub completed_on: Option<Date>,
    pub due: Option<Date>,
    /// True if the task is open and its due date is before the date of the
    /// server.
    pub overdue: bool,
    /// How the task repeats, from its `rec:` tag. `null` for a task that
    /// does not repeat.
    pub recurrence: Option<RecurrenceView>,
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
    /// The name of the kind in `cairn-core`: `space`, `completion`, `date`,
    /// `priority`, `project`, `context`, `due`, `tag`, or `text`.
    pub kind: &'static str,
}

/// How a task repeats, in the words of `cairn-core`.
#[derive(Debug, Clone, Serialize)]
pub struct RecurrenceView {
    /// The interval without the `+` of a strict interval, such as `1w`.
    pub interval: String,
    /// The words for a person, such as `every 1w, from the due date`.
    pub text: String,
}

fn strings(words: Vec<&str>) -> Vec<String> {
    words.into_iter().map(str::to_string).collect()
}

impl TaskView {
    /// The task of an entry. `today` is the date of the server, which
    /// decides whether the task is overdue.
    pub fn of(entry: &Entry<'_>, today: Date) -> TaskView {
        let task = entry.task;
        TaskView {
            reference: CheckedRef::of(entry.list, entry.index, task).to_string(),
            list: entry.list.name(),
            line: entry.index + 1,
            text: task.to_string(),
            body: task.body().to_string(),
            completed: task.is_completed(),
            priority: task.priority(),
            created: task.creation_date(),
            completed_on: task.completion_date(),
            due: task.due(),
            overdue: task.is_overdue(today),
            recurrence: Recurrence::of(task).map(|recurrence| RecurrenceView {
                interval: recurrence.interval(),
                text: recurrence.describe(),
            }),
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
                    kind: part.kind.name(),
                    text: part.text,
                })
                .collect(),
        }
    }

    pub fn all(entries: &[Entry<'_>], today: Date) -> Vec<TaskView> {
        entries
            .iter()
            .map(|entry| TaskView::of(entry, today))
            .collect()
    }
}

/// The settings of the vault that the web UI needs, and the date of the
/// server.
#[derive(Debug, Clone, Serialize)]
pub struct SettingsView {
    /// The date of the server, which decides what the views hide.
    pub today: Date,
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
    pub date: Date,
    pub task: TaskView,
}

/// A note in a list.
#[derive(Debug, Clone, Serialize)]
pub struct NoteSummary {
    /// The vault path, such as `notes/202611271030-tiles.md`.
    pub path: String,
    pub id: String,
    pub title: String,
    /// The text that names the note in a list. It is the title, or the
    /// first line of a journal note that has the date as its title. It is
    /// never empty, because a journal note without a line has its title
    /// here.
    pub label: String,
    pub kind: Option<String>,
    pub tags: Vec<String>,
    /// The day of a journal note.
    pub journal: Option<Date>,
}

impl NoteSummary {
    pub fn of(note: &Note) -> NoteSummary {
        NoteSummary {
            path: note.path.clone(),
            id: note.id.clone(),
            title: note.title.clone(),
            label: note.label_or_title().to_string(),
            kind: note.kind.clone(),
            tags: note.tags.clone(),
            journal: note.journal_date(),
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
    /// The lines of `body`, each one as its parts. See [`body_lines`].
    pub lines: Vec<Vec<BodyPartView>>,
    /// The notes that the note links to, each one time, and the texts of the
    /// broken links, in the order of the links.
    pub links: Vec<LinkView>,
    /// Each target of a wikilink of the note, as it is in the text, with
    /// the path of the note that it names. The web UI does not read this
    /// field, because `lines` has the same links.
    pub wikilinks: Vec<WikiLink>,
    pub backlinks: Vec<NoteSummary>,
    pub projects: Vec<String>,
    /// The open tasks that refer to the note.
    pub tasks: Vec<TaskView>,
}

/// A wikilink, as the note that it names or as the text of a broken link.
#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    pub note: Option<NoteSummary>,
    pub broken: Option<String>,
}

/// The target of one wikilink. It is the text in the brackets before the
/// `|`, and it keeps a heading after a `#`.
#[derive(Debug, Clone, Serialize)]
pub struct WikiLink {
    pub target: String,
    /// The path of the note that the target names. `None` for a broken
    /// link.
    pub path: Option<String>,
}

/// One part of a line of a note. A part is text or a wikilink.
#[derive(Debug, Clone, Serialize)]
pub struct BodyPartView {
    /// `text`, `link` for a wikilink to a note, or `broken` for a wikilink
    /// that names no note.
    pub kind: &'static str,
    /// The text that the line shows. For a wikilink, it is the text after
    /// the `|`, or else the text in the brackets.
    pub text: String,
    /// The vault path of the note of a `link`.
    pub path: Option<String>,
}

/// The names of the kinds of [`BodyPartView`].
const PART_TEXT: &str = "text";
const PART_LINK: &str = "link";
const PART_BROKEN: &str = "broken";

/// Returns the lines of the text of a note after its front matter, each one
/// as its parts. `cairn-core` finds the wikilinks and the notes that they
/// name, so the web UI reads no wikilink itself. The text can be one that
/// the editor has not saved yet.
pub fn body_lines(text: &str, index: &NoteIndex) -> Vec<Vec<BodyPartView>> {
    let view = |part: BodyPart<'_>| match part {
        BodyPart::Text(text) => BodyPartView {
            kind: PART_TEXT,
            text: text.to_string(),
            path: None,
        },
        BodyPart::Link { target, shown } => {
            let path = index.resolve(&target).map(|note| note.path.clone());
            BodyPartView {
                kind: if path.is_some() {
                    PART_LINK
                } else {
                    PART_BROKEN
                },
                text: shown.to_string(),
                path,
            }
        }
    };
    body_parts(text)
        .into_iter()
        .map(|line| line.into_iter().map(&view).collect())
        .collect()
}

impl NoteView {
    pub fn of(note: &Note, related: &Related<'_>, index: &NoteIndex, today: Date) -> NoteView {
        NoteView {
            summary: NoteSummary::of(note),
            aliases: note.aliases.clone(),
            text: note.text.clone(),
            body: note.body_lines().collect::<Vec<_>>().join("\n"),
            lines: body_lines(&note.text, index),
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
            tasks: TaskView::all(&related.tasks, today),
        }
    }
}

/// A folder of notes.
#[derive(Debug, Clone, Serialize)]
pub struct FolderView {
    pub path: String,
    /// The folders at the top that hold notes: `notes` and `journal`.
    pub roots: [&'static str; 2],
    /// True for `journal` and the folders below it, whose notes are journal
    /// notes.
    pub journal: bool,
    /// The folder below `notes/` that a new note or a new folder gets here.
    /// `POST /api/notes/new` and `POST /api/notes/folders/new` take it. It
    /// is an empty text for `notes` itself, and `null` for a folder that
    /// takes no new note, such as `journal`.
    pub new_in: Option<String>,
    /// The folder above, if the folder is not the top of the notes.
    pub parent: Option<String>,
    /// The folders in the folder, as `cairn-core` lists them: the name, the
    /// path, and the number of notes of each one.
    pub folders: Vec<Folder>,
    pub notes: Vec<NoteSummary>,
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
            start: session.start.to_string(),
            minutes: session.minutes,
            phase: session.phase.name(),
            task: session.task.clone(),
        }
    }
}

/// One day of the agenda.
#[derive(Debug, Clone, Serialize)]
pub struct DayView {
    pub date: Date,
    pub due: Vec<TaskView>,
    pub done: Vec<TaskView>,
    pub journal: Option<NoteSummary>,
    pub sessions: Vec<SessionView>,
    /// The minutes of the work sessions of the day.
    pub work_minutes: u32,
}

impl DayView {
    pub fn of(day: &Day<'_>, today: Date) -> DayView {
        DayView {
            date: day.date,
            due: TaskView::all(&day.due, today),
            done: TaskView::all(&day.done, today),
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

    pub fn all(summaries: &BTreeMap<Date, DaySummary<'_>>) -> BTreeMap<Date, DayCounts> {
        summaries
            .iter()
            .map(|(date, summary)| (*date, DayCounts::of(summary)))
            .collect()
    }
}

/// One month of a calendar, with its weeks from Monday to Sunday.
#[derive(Debug, Clone, Serialize)]
pub struct MonthView {
    pub title: String,
    pub short_title: String,
    pub ganzhi: bool,
    pub first: Date,
    pub last: Date,
    /// The days of each week. A place outside the month is `null`.
    pub weeks: Vec<Vec<Option<Date>>>,
}

impl MonthView {
    pub fn of(month: &Month) -> MonthView {
        MonthView {
            title: month.title.clone(),
            short_title: month.short_title.clone(),
            ganzhi: month.ganzhi,
            first: month.first(),
            last: month.last(),
            weeks: month.weeks().iter().map(|week| week.to_vec()).collect(),
        }
    }
}

/// A month with the counts of its days.
#[derive(Debug, Clone, Serialize)]
pub struct MonthDetail {
    #[serde(flatten)]
    pub month: MonthView,
    /// The counts of each day with something, by its date `YYYY-MM-DD`.
    pub days: BTreeMap<Date, DayCounts>,
}

/// The months of a year with the counts of their days.
#[derive(Debug, Clone, Serialize)]
pub struct YearView {
    pub months: Vec<MonthView>,
    /// The counts of each day with something, by its date `YYYY-MM-DD`.
    pub days: BTreeMap<Date, DayCounts>,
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
    fn of(section: &Section<'_>, today: Date) -> SectionView {
        SectionView {
            kind: section.kind.name(),
            title: section.kind.title(),
            tasks: TaskView::all(&section.entries, today),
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
    pub fn of(review: &Review<'_>, today: Date) -> ReviewView {
        ReviewView {
            sections: review
                .sections
                .iter()
                .map(|section| SectionView::of(section, today))
                .collect(),
            stalled_projects: review
                .stalled_projects
                .iter()
                .map(|name| name.to_string())
                .collect(),
            done: SectionView::of(&review.done, today),
        }
    }
}
