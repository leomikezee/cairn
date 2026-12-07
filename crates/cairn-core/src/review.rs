//! The weekly review. Every front end shows the same review, so the rules
//! that decide what a review contains are in this module.

use crate::date::Date;
use crate::query::{Filter, Show};
use crate::task::{CONTEXT_PREFIX, Task};
use crate::vault::{Entry, ListKind, Vault};

/// The number of days that a review looks at, today included. For due
/// dates, the days run from today on. For completed tasks, the days run up
/// to today.
pub const REVIEW_DAYS: i64 = 7;

/// The reason that a group of tasks is in the review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionKind {
    /// The open task is in the inbox and waits to be processed.
    Inbox,
    /// The task is completed and still in the inbox or the todo list, so
    /// an archive moves it to `done.txt`.
    Unarchived,
    /// The due date is before today.
    Overdue,
    /// The due date is in this number of days from today on, today
    /// included.
    DueSoon(i64),
    /// The task has a context that hides it from the next actions.
    Context(String),
    /// The task has a tag that hides it from the next actions today.
    Tag(String),
    /// The task was completed in this number of days up to today, today
    /// included, in any list.
    Done(i64),
}

impl SectionKind {
    /// Returns the name of the kind, without its value, for a front end
    /// that sends the review to another program, such as the JSON of the
    /// web app.
    pub fn name(&self) -> &'static str {
        match self {
            SectionKind::Inbox => "inbox",
            SectionKind::Unarchived => "unarchived",
            SectionKind::Overdue => "overdue",
            SectionKind::DueSoon(_) => "due_soon",
            SectionKind::Context(_) => "context",
            SectionKind::Tag(_) => "tag",
            SectionKind::Done(_) => "done",
        }
    }

    /// Returns the title of the section for a person.
    pub fn title(&self) -> String {
        match self {
            SectionKind::Inbox => "Inbox".to_string(),
            SectionKind::Unarchived => "Completed, not archived".to_string(),
            SectionKind::Done(days) => format!("Done in the last {days} days"),
            SectionKind::Overdue => "Overdue".to_string(),
            SectionKind::DueSoon(days) => format!("Due in the next {days} days"),
            SectionKind::Context(name) => format!("{CONTEXT_PREFIX}{name}"),
            // A front end writes a separator and a count after the title,
            // so the title of a tag is the key alone.
            SectionKind::Tag(key) => key.clone(),
        }
    }
}

/// One group of tasks in the review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section<'a> {
    pub kind: SectionKind,
    pub entries: Vec<Entry<'a>>,
}

/// The lists that a weekly review goes through, in the order of a GTD
/// review: first get clear, then get current, then look back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review<'a> {
    /// The open tasks of the inbox, the completed tasks that are not in the
    /// archive, the overdue tasks, the tasks that are due soon, and then one
    /// section for each context and each tag that hides tasks from the next
    /// actions. The next actions hide these tasks, so the review shows
    /// them.
    pub sections: Vec<Section<'a>>,
    /// The projects that have an open task and no next action.
    pub stalled_projects: Vec<&'a str>,
    /// The tasks completed in the last [`REVIEW_DAYS`] days, in every list
    /// and also in the archive, the latest first. A front end shows them
    /// after the projects.
    pub done: Section<'a>,
}

impl Vault {
    /// Returns the review for `today`. Returns `None` if the date is less
    /// than [`REVIEW_DAYS`] days from the start or the end of the supported
    /// range.
    pub fn review(&self, today: Date) -> Option<Review<'_>> {
        // Today is one of the days, so the last day is one less away.
        let until = today.add_days(REVIEW_DAYS - 1)?;
        let since = today.add_days(-(REVIEW_DAYS - 1))?;
        let todo = self.open_in(ListKind::Todo);
        let completed = self.query(&Filter {
            show: Show::Completed,
            ..Filter::default()
        });
        let mut done: Vec<Entry<'_>> = completed
            .iter()
            .filter(|entry| {
                entry
                    .task
                    .completion_date()
                    .is_some_and(|date| since <= date && date <= today)
            })
            .copied()
            .collect();
        // Put the latest first. The sort is stable, so tasks of one day keep
        // the order of the lists and the files.
        done.sort_by_key(|entry| std::cmp::Reverse(entry.task.completion_date()));

        let mut overdue = Vec::new();
        let mut due_soon = Vec::new();
        for (date, entry) in self.agenda(today, until) {
            if date < today {
                overdue.push(entry);
            } else {
                due_soon.push(entry);
            }
        }
        let mut sections = vec![
            Section {
                kind: SectionKind::Inbox,
                entries: self.open_in(ListKind::Inbox),
            },
            Section {
                kind: SectionKind::Unarchived,
                entries: self.unarchived(),
            },
            Section {
                kind: SectionKind::Overdue,
                entries: overdue,
            },
            Section {
                kind: SectionKind::DueSoon(REVIEW_DAYS),
                entries: due_soon,
            },
        ];
        // A section of the tasks of the todo list for which `hides` is true.
        let section = |kind, hides: &dyn Fn(&Task) -> bool| Section {
            kind,
            entries: todo
                .iter()
                .filter(|entry| hides(entry.task))
                .copied()
                .collect(),
        };
        let hidden = &self.rules().next;
        for name in &hidden.contexts {
            sections.push(section(SectionKind::Context(name.clone()), &|task| {
                task.has_context(name)
            }));
        }
        for key in &hidden.tags {
            sections.push(section(SectionKind::Tag(key.clone()), &|task| {
                task.hidden_by_tag(key, today)
            }));
        }

        let next = self.next_actions(today);
        let stalled_projects = self
            .projects()
            .into_iter()
            .filter(|name| !next.iter().any(|entry| entry.task.has_project(name)))
            .collect();

        Some(Review {
            sections,
            stalled_projects,
            done: Section {
                kind: SectionKind::Done(REVIEW_DAYS),
                entries: done,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;
    use crate::vault::{Hide, Rules};

    fn today() -> Date {
        Date::new(2026, 11, 27).unwrap()
    }

    fn rules() -> Rules {
        Rules {
            next: Hide {
                contexts: vec!["waiting".to_string()],
                tags: vec!["t".to_string()],
            },
            ..Rules::default()
        }
    }

    #[test]
    fn the_review_has_each_group_of_tasks() {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\nx 2026-11-26 Old idea\n"),
            (
                "todo.txt",
                "Late due:2026-11-20\n\
                 x 2026-11-26 Finished\n\
                 Quote from Ann +kitchen @waiting\n\
                 Buy paint +garden due:2026-11-30\n\
                 Renew passport +travel t:2026-12-15\n\
                 Far away due:2027-03-01\n",
            ),
            (
                "done.txt",
                "x 2026-11-25 Archived\nx 2026-11-01 Long ago\nx Undated\n",
            ),
        ]);
        let vault = Vault::load(&storage).unwrap().with_rules(rules());
        let review = vault.review(today()).unwrap();

        let lines = |section: &Section<'_>| -> Vec<(ListKind, usize)> {
            section
                .entries
                .iter()
                .map(|entry| (entry.list, entry.index))
                .collect()
        };
        let sections: Vec<(String, Vec<(ListKind, usize)>)> = review
            .sections
            .iter()
            .map(|section| (section.kind.title(), lines(section)))
            .collect();
        let (inbox, todo) = (ListKind::Inbox, ListKind::Todo);
        assert_eq!(
            sections,
            vec![
                ("Inbox".to_string(), vec![(inbox, 0)]),
                (
                    "Completed, not archived".to_string(),
                    vec![(inbox, 1), (todo, 1)]
                ),
                ("Overdue".to_string(), vec![(todo, 0)]),
                ("Due in the next 7 days".to_string(), vec![(todo, 3)]),
                ("@waiting".to_string(), vec![(todo, 2)]),
                ("t".to_string(), vec![(todo, 4)]),
            ]
        );
        assert_eq!(review.stalled_projects, vec!["kitchen", "travel"]);
        // The last week, the latest first, also from the archive. A task
        // without a completion date has no day to be in.
        assert_eq!(review.done.kind.title(), "Done in the last 7 days");
        let names: Vec<&str> = review
            .sections
            .iter()
            .map(|section| section.kind.name())
            .chain([review.done.kind.name()])
            .collect();
        assert_eq!(
            names,
            vec![
                "inbox",
                "unarchived",
                "overdue",
                "due_soon",
                "context",
                "tag",
                "done"
            ]
        );
        assert_eq!(
            lines(&review.done),
            vec![(inbox, 1), (todo, 1), (ListKind::Done, 0)]
        );
    }

    #[test]
    fn the_review_looks_at_seven_days_with_today() {
        // Today is 2026-11-27. The 7 days of due dates end on 2026-12-03,
        // and the 7 days of completed tasks start on 2026-11-21.
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "Last day due:2026-12-03\n\
                 Day after due:2026-12-04\n\
                 x 2026-11-21 First day\n\
                 x 2026-11-20 Day before\n",
        )]);
        let vault = Vault::load(&storage).unwrap().with_rules(rules());
        let review = vault.review(today()).unwrap();
        let texts = |section: &Section<'_>| -> Vec<String> {
            section
                .entries
                .iter()
                .map(|entry| entry.task.to_string())
                .collect()
        };
        let due_soon = review
            .sections
            .iter()
            .find(|section| section.kind == SectionKind::DueSoon(REVIEW_DAYS))
            .unwrap();
        assert_eq!(texts(due_soon), vec!["Last day due:2026-12-03"]);
        assert_eq!(texts(&review.done), vec!["x 2026-11-21 First day"]);
    }

    #[test]
    fn an_empty_vault_has_an_empty_review() {
        let vault = Vault::load(&MemoryStorage::new())
            .unwrap()
            .with_rules(rules());
        let review = vault.review(today()).unwrap();
        assert!(
            review
                .sections
                .iter()
                .all(|section| section.entries.is_empty())
        );
        assert_eq!(review.sections.len(), 6);
        assert!(review.stalled_projects.is_empty());
        assert!(review.done.entries.is_empty());
    }
}
