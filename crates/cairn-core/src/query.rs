//! The task filter. Every front end shows the same lists, so the rules that
//! decide which tasks match `@home +kitchen` are in this module.

use std::str::FromStr;

use crate::error::Error;
use crate::task::Word;
use crate::vault::{Entry, ListKind};

/// Selects open tasks, completed tasks, or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Open,
    Completed,
    All,
}

/// The word of each value of [`Show`], in the order of the values.
const SHOW_NAMES: [(Show, &str); 3] = [
    (Show::Open, "open"),
    (Show::Completed, "completed"),
    (Show::All, "all"),
];

impl Show {
    /// Returns the word that a person or a program writes for the value:
    /// `open`, `completed`, or `all`.
    pub fn name(&self) -> &'static str {
        match self {
            Show::Open => SHOW_NAMES[0].1,
            Show::Completed => SHOW_NAMES[1].1,
            Show::All => SHOW_NAMES[2].1,
        }
    }
}

impl FromStr for Show {
    type Err = Error;

    /// Parses `open`, `completed`, or `all`.
    fn from_str(name: &str) -> Result<Show, Error> {
        let found = SHOW_NAMES.iter().find(|(_, word)| *word == name);
        found
            .map(|(show, _)| *show)
            .ok_or_else(|| Error::BadShow(name.to_string()))
    }
}

/// The conditions that a task must meet. A task matches when it meets every
/// condition that is set. The default filter matches all open tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// The task is in one of these lists. An empty value allows every list.
    pub lists: Vec<ListKind>,
    /// The task has all of these contexts.
    pub contexts: Vec<String>,
    /// The task has the `+name` word of all of these projects.
    pub projects: Vec<String>,
    /// The body of the task contains all of these words. Case does not
    /// matter.
    pub words: Vec<String>,
    pub priority: Option<char>,
    pub show: Show,
}

impl Filter {
    /// Builds a filter from the text that a person types. For example,
    /// `@home +kitchen tiles` means the context `home`, the project
    /// `kitchen`, and the word `tiles`.
    pub fn from_query(query: &str) -> Filter {
        let mut filter = Filter::default();
        for word in query.split_whitespace() {
            match Word::parse(word) {
                Word::Context(name) => filter.contexts.push(name.to_string()),
                Word::Project(name) => filter.projects.push(name.to_string()),
                Word::Tag(..) | Word::Plain(_) => filter.words.push(word.to_string()),
            }
        }
        filter
    }

    /// Returns true if the task meets every condition.
    pub fn matches(&self, entry: &Entry<'_>) -> bool {
        let task = entry.task;
        (self.lists.is_empty() || self.lists.contains(&entry.list))
            && match self.show {
                Show::Open => !task.is_completed(),
                Show::Completed => task.is_completed(),
                Show::All => true,
            }
            && self
                .projects
                .iter()
                .all(|project| task.has_project(project))
            && self
                .contexts
                .iter()
                .all(|context| task.has_context(context))
            && self.words.iter().all(|word| task.contains_text(word))
            && self
                .priority
                .is_none_or(|priority| task.priority() == Some(priority))
    }
}

/// Returns true if the text contains every word of the query. Case does
/// not matter. The note search and the filter of the rows that are not
/// tasks use this rule.
pub fn has_every_word(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|word| text.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_has_every_word_of_a_query_in_any_case_and_order() {
        assert!(has_every_word("Sync design notes", "DESIGN sync"));
        assert!(has_every_word("Sync design notes", "sign"));
        assert!(has_every_word("Sync design notes", ""));
        assert!(!has_every_word("Sync design notes", "sync merge"));
    }
    use crate::storage::MemoryStorage;
    use crate::vault::Vault;

    fn vault() -> Vault {
        Vault::load(&MemoryStorage::with_files(&[
            ("inbox.txt", "Tiles idea @home\n"),
            (
                "todo.txt",
                "(A) Call Bob @phone due:2026-11-28\n\
                 Buy grout +kitchen @errands\n\
                 x 2026-11-20 Buy paint @errands\n\
                 Renew passport @home t:2026-12-15\n\
                 Measure the wall +kitchen @home\n\
                 Order TILES +kitchen @computer @home due:2026-12-05\n\
                 Quote from Ann +kitchen @waiting\n",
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
        assert_eq!(found(&Filter::default()).len(), 7);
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
                "Measure the wall +kitchen @home",
                "Order TILES +kitchen @computer @home due:2026-12-05",
            ]
        );
        assert_eq!(
            found(&Filter::from_query("+kitchen")),
            vec![
                "Buy grout +kitchen @errands",
                "Measure the wall +kitchen @home",
                "Order TILES +kitchen @computer @home due:2026-12-05",
                "Quote from Ann +kitchen @waiting",
            ]
        );
        assert_eq!(
            found(&Filter::from_query("@home +kitchen tiles")),
            vec!["Order TILES +kitchen @computer @home due:2026-12-05"]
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
        assert_eq!(found(&all).len(), 8);
    }

    #[test]
    fn a_word_says_which_tasks_to_show() {
        for (show, name) in SHOW_NAMES {
            assert_eq!(show.name(), name);
            assert_eq!(name.parse(), Ok(show));
        }
        let error = "every".parse::<Show>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "show is \"every\". Write open, completed, or all."
        );
    }
}
