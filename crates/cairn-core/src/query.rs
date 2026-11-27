//! The task filter. Every front end shows the same lists, so the rules that
//! decide which tasks match `@home +kitchen` are in this module.

use crate::date::Date;
use crate::vault::{Entry, ListKind};

/// Selects open tasks, completed tasks, or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Open,
    Completed,
    All,
}

/// The conditions that a task must meet. A task matches when it meets every
/// condition that is set. The default filter matches all open tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// The task is in one of these lists. An empty value allows every list.
    pub lists: Vec<ListKind>,
    /// The task has all of these contexts.
    pub contexts: Vec<String>,
    /// The task belongs to all of these projects. A task belongs to a
    /// project through its list or through a `+name` word.
    pub projects: Vec<String>,
    /// The body of the task contains all of these words. Case does not
    /// matter.
    pub words: Vec<String>,
    pub priority: Option<char>,
    pub show: Show,
    /// The task has no defer date after this date.
    pub available_on: Option<Date>,
    /// The task has a due date on or before this date.
    pub due_by: Option<Date>,
}

impl Filter {
    /// Builds a filter from the text that a person types. For example,
    /// `@home +kitchen tiles` means the context `home`, the project
    /// `kitchen`, and the word `tiles`.
    pub fn from_query(query: &str) -> Filter {
        let mut filter = Filter::default();
        for word in query.split_whitespace() {
            if let Some(context) = word.strip_prefix('@').filter(|name| !name.is_empty()) {
                filter.contexts.push(context.to_string());
            } else if let Some(project) = word.strip_prefix('+').filter(|name| !name.is_empty()) {
                filter.projects.push(project.to_string());
            } else {
                filter.words.push(word.to_string());
            }
        }
        filter
    }

    pub fn matches(&self, entry: &Entry<'_>) -> bool {
        let task = entry.task;
        if !self.lists.is_empty() && !self.lists.contains(entry.list) {
            return false;
        }
        match self.show {
            Show::Open if task.is_completed() => return false,
            Show::Completed if !task.is_completed() => return false,
            _ => {}
        }
        if !self.projects.iter().all(|project| entry.in_project(project)) {
            return false;
        }
        let contexts = task.contexts();
        if !self
            .contexts
            .iter()
            .all(|context| contexts.contains(&context.as_str()))
        {
            return false;
        }
        if !self.words.iter().all(|word| task.contains_text(word)) {
            return false;
        }
        if let Some(priority) = self.priority {
            if task.priority() != Some(priority) {
                return false;
            }
        }
        if let Some(today) = self.available_on {
            if task.threshold().is_some_and(|date| date > today) {
                return false;
            }
        }
        if let Some(day) = self.due_by {
            if !task.due().is_some_and(|date| date <= day) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;
    use crate::vault::Vault;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn vault() -> Vault {
        Vault::load(&MemoryStorage::with_files(&[
            ("inbox.txt", "Tiles idea @home\n"),
            (
                "todo.txt",
                "(A) Call Bob @phone due:2026-11-28\nBuy grout +kitchen @errands\nx 2026-11-20 Buy paint @errands\nRenew passport @home t:2026-12-15\n",
            ),
            (
                "kitchen.todo.txt",
                "Measure the wall @home\nOrder TILES @computer @home due:2026-12-05\n",
            ),
        ]))
        .unwrap()
    }

    fn found(filter: &Filter) -> Vec<String> {
        vault()
            .query(filter)
            .iter()
            .map(|entry| entry.task.to_string())
            .collect()
    }

    #[test]
    fn the_default_filter_matches_every_open_task() {
        assert_eq!(found(&Filter::default()).len(), 6);
    }

    #[test]
    fn reads_a_typed_query() {
        let filter = Filter::from_query("  @home +kitchen tiles @ + ");
        assert_eq!(filter.contexts, vec!["home"]);
        assert_eq!(filter.projects, vec!["kitchen"]);
        assert_eq!(filter.words, vec!["tiles", "@", "+"]);
    }

    #[test]
    fn filters_by_context_project_and_text_together() {
        assert_eq!(
            found(&Filter::from_query("@home")),
            vec![
                "Tiles idea @home",
                "Renew passport @home t:2026-12-15",
                "Measure the wall @home",
                "Order TILES @computer @home due:2026-12-05",
            ]
        );
        assert_eq!(
            found(&Filter::from_query("+kitchen")),
            vec![
                "Buy grout +kitchen @errands",
                "Measure the wall @home",
                "Order TILES @computer @home due:2026-12-05",
            ]
        );
        assert_eq!(
            found(&Filter::from_query("@home +kitchen tiles")),
            vec!["Order TILES @computer @home due:2026-12-05"]
        );
        assert!(found(&Filter::from_query("@home @phone")).is_empty());
    }

    #[test]
    fn filters_by_list_priority_and_completion() {
        let in_inbox = Filter {
            lists: vec![ListKind::Inbox],
            ..Filter::default()
        };
        assert_eq!(found(&in_inbox), vec!["Tiles idea @home"]);

        let top = Filter {
            priority: Some('A'),
            ..Filter::default()
        };
        assert_eq!(found(&top), vec!["(A) Call Bob @phone due:2026-11-28"]);

        let completed = Filter {
            show: Show::Completed,
            ..Filter::default()
        };
        assert_eq!(found(&completed), vec!["x 2026-11-20 Buy paint @errands"]);

        let all = Filter {
            show: Show::All,
            ..Filter::default()
        };
        assert_eq!(found(&all).len(), 7);
    }

    #[test]
    fn filters_by_dates() {
        let available = Filter {
            available_on: Some(d("2026-11-27")),
            ..Filter::from_query("@home")
        };
        assert_eq!(
            found(&available),
            vec![
                "Tiles idea @home",
                "Measure the wall @home",
                "Order TILES @computer @home due:2026-12-05",
            ]
        );

        let due = Filter {
            due_by: Some(d("2026-11-30")),
            ..Filter::default()
        };
        assert_eq!(found(&due), vec!["(A) Call Bob @phone due:2026-11-28"]);
    }
}
