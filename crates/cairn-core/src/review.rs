//! The weekly review. Every front end shows the same review, so the rules
//! that decide what a review contains are in this module.

use crate::date::Date;
use crate::query::{Filter, Show};
use crate::task::CONTEXT_PREFIX;
use crate::vault::{Entry, ListKind, Vault};

/// The number of days after today that a review looks at for due dates.
pub const REVIEW_DAYS: i64 = 7;

/// The reason that a group of tasks is in the review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionKind {
    /// The due date is before today.
    Overdue,
    /// The due date is today or in this number of days after today.
    DueSoon(i64),
    /// The task has a context that hides it from the next actions.
    Context(String),
    /// The task has a tag that hides it from the next actions today.
    Tag(String),
}

impl SectionKind {
    /// Returns the title of the section for a person.
    pub fn title(&self) -> String {
        match self {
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

/// The lists that a weekly review goes through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review<'a> {
    /// The number of open tasks in the inbox.
    pub inbox: usize,
    /// The overdue tasks, the tasks that are due soon, and then one section
    /// for each context and each tag that hides tasks from the next
    /// actions. The next actions hide these tasks, so the review is the
    /// place where they come back into view.
    pub sections: Vec<Section<'a>>,
    /// The projects that have an open task and no next action.
    pub stalled_projects: Vec<&'a str>,
    /// The number of completed tasks that are not in the archive.
    pub unarchived: usize,
}

impl Vault {
    /// Returns the review for `today`. Returns `None` if the date is too
    /// near the end of the supported range.
    pub fn review(&self, today: Date) -> Option<Review<'_>> {
        let until = today.add_days(REVIEW_DAYS)?;
        let inbox = open_tasks(self, &ListKind::Inbox).len();
        let todo = open_tasks(self, &ListKind::Todo);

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
                kind: SectionKind::Overdue,
                entries: overdue,
            },
            Section {
                kind: SectionKind::DueSoon(REVIEW_DAYS),
                entries: due_soon,
            },
        ];
        let hidden = &self.rules().next;
        for name in &hidden.contexts {
            sections.push(Section {
                kind: SectionKind::Context(name.clone()),
                entries: todo
                    .iter()
                    .filter(|entry| entry.task.has_context(name))
                    .copied()
                    .collect(),
            });
        }
        for key in &hidden.tags {
            sections.push(Section {
                kind: SectionKind::Tag(key.clone()),
                entries: todo
                    .iter()
                    .filter(|entry| entry.task.hidden_by_tag(key, today))
                    .copied()
                    .collect(),
            });
        }

        let next = self.next_actions(today);
        let stalled_projects = self
            .projects()
            .into_iter()
            .filter(|name| !next.iter().any(|entry| entry.task.has_project(name)))
            .collect();

        let completed = Filter {
            show: Show::Completed,
            ..Filter::default()
        };
        let unarchived = self
            .query(&completed)
            .iter()
            .filter(|entry| *entry.list != ListKind::Done)
            .count();

        Some(Review {
            inbox,
            sections,
            stalled_projects,
            unarchived,
        })
    }
}

/// Returns the open tasks of a list.
fn open_tasks<'a>(vault: &'a Vault, kind: &ListKind) -> Vec<Entry<'a>> {
    vault
        .entries_in(kind)
        .into_iter()
        .filter(|entry| !entry.task.is_completed())
        .collect()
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
        ]);
        let vault = Vault::load(&storage).unwrap().with_rules(rules());
        let review = vault.review(today()).unwrap();

        assert_eq!(review.inbox, 1);
        let sections: Vec<(String, Vec<usize>)> = review
            .sections
            .iter()
            .map(|section| {
                let lines = section.entries.iter().map(|entry| entry.index).collect();
                (section.kind.title(), lines)
            })
            .collect();
        assert_eq!(
            sections,
            vec![
                ("Overdue".to_string(), vec![0]),
                ("Due in the next 7 days".to_string(), vec![3]),
                ("@waiting".to_string(), vec![2]),
                ("t".to_string(), vec![4]),
            ]
        );
        assert_eq!(review.stalled_projects, vec!["kitchen", "travel"]);
        assert_eq!(review.unarchived, 2);
    }

    #[test]
    fn an_empty_vault_has_an_empty_review() {
        let vault = Vault::load(&MemoryStorage::new())
            .unwrap()
            .with_rules(rules());
        let review = vault.review(today()).unwrap();
        assert_eq!(review.inbox, 0);
        assert!(review
            .sections
            .iter()
            .all(|section| section.entries.is_empty()));
        assert_eq!(review.sections.len(), 4);
        assert!(review.stalled_projects.is_empty());
        assert_eq!(review.unarchived, 0);
    }
}
