//! The rules of the views: the words that hide a task from the next
//! actions, from a plain list, and from the agenda.

use crate::date::Date;
use crate::task::{DEFER_KEY, Task};

/// The words that hide a task from one view. No context and no tag hides a
/// task on its own. The user names them in the settings file of the vault.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hide {
    /// Context names without the `@`. A task with one of these contexts is
    /// hidden.
    pub contexts: Vec<String>,
    /// Tag keys. A tag with a date as its value hides the task until that
    /// date. A tag with any other value always hides the task.
    /// [`Task::hidden_by_tag`] applies these rules.
    pub tags: Vec<String>,
}

impl Hide {
    /// Returns true if a context or a tag hides the task on the date
    /// `today`.
    pub fn hides(&self, task: &Task, today: Date) -> bool {
        self.contexts
            .iter()
            .any(|context| task.has_context(context))
            || self.tags.iter().any(|key| task.hidden_by_tag(key, today))
    }
}

/// The user's settings for every view of the tasks. A front end gets them
/// from [`Settings::rules`](crate::settings::Settings::rules) and passes them
/// to `Vault::with_rules`. The default value hides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// What the next actions hide. Typical values are the contexts
    /// `waiting` and `someday`, and the tag `t` for a defer date.
    pub next: Hide,
    /// What a plain list of tasks hides.
    pub list: Hide,
    /// What the agenda hides.
    pub agenda: Hide,
}

/// The context of a task that waits for another person, in the standard
/// rules. GTD calls it waiting for.
pub const WAITING_CONTEXT: &str = "waiting";
/// The context of a task that the person has not committed to, in the
/// standard rules. GTD calls it someday or maybe.
pub const SOMEDAY_CONTEXT: &str = "someday";

impl Rules {
    /// Returns the rules that every front end offers until the person
    /// changes them. They follow GTD:
    ///
    /// - The next actions are what the person can do now. They hide a task
    ///   that waits for another person, a task with no commitment, and a
    ///   task with a defer date in the future.
    /// - A plain list is the full view, so it hides nothing.
    /// - The agenda shows the dates that the person must meet. A due date on
    ///   a task with no commitment is not one. A waiting task and a deferred
    ///   task still have a due date to meet, so the agenda shows them.
    ///
    /// The format gives these words no meaning. These rules only give a
    /// front end the same start as every other front end.
    pub fn standard() -> Rules {
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        Rules {
            next: Hide {
                contexts: names(&[WAITING_CONTEXT, SOMEDAY_CONTEXT]),
                tags: names(&[DEFER_KEY]),
            },
            list: Hide::default(),
            agenda: Hide {
                contexts: names(&[SOMEDAY_CONTEXT]),
                tags: Vec::new(),
            },
        }
    }
}
