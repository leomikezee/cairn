//! The todo lists of a vault and the operations on them.
//!
//! A vault has three todo lists. All of them are files in the vault root.
//! `specs/vault-format.md` specifies them.
//!
//! | File        | List    | Contents                        |
//! |-------------|---------|---------------------------------|
//! | `inbox.txt` | Inbox   | Captures that are not processed |
//! | `todo.txt`  | Todo    | Every task that is processed    |
//! | `done.txt`  | Archive | Completed tasks                 |
//!
//! Words in a task say what the task belongs to. `+name` is a project, and
//! `@name` is a context. The caller chooses the contexts that hide a task
//! from the next actions.
//!
//! A [`Vault`] keeps the lists in memory. Only [`Vault::load`] and
//! [`Vault::save`] use the storage.

use crate::date::Date;
use crate::error::{Error, Result};
use crate::query::Filter;
use crate::recur::next_occurrence;
use crate::storage::Storage;
use crate::task::{TagKeys, Task};
use crate::todo_file::TodoFile;

/// The file names of the three todo lists.
pub const INBOX_FILE: &str = "inbox.txt";
pub const TODO_FILE: &str = "todo.txt";
pub const DONE_FILE: &str = "done.txt";

/// The kind of a todo list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListKind {
    /// Captures that the user has not processed.
    Inbox,
    /// Every task that the user has processed.
    Todo,
    /// The archive of completed tasks.
    Done,
}

impl ListKind {
    /// The lists that every vault has.
    pub const ALL: [ListKind; 3] = [ListKind::Inbox, ListKind::Todo, ListKind::Done];

    /// Returns the kind of the todo list with this file name. Returns `None`
    /// if the file is not a todo list.
    pub fn from_file_name(name: &str) -> Option<ListKind> {
        match name {
            INBOX_FILE => Some(ListKind::Inbox),
            TODO_FILE => Some(ListKind::Todo),
            DONE_FILE => Some(ListKind::Done),
            _ => None,
        }
    }

    pub fn file_name(&self) -> &'static str {
        match self {
            ListKind::Inbox => INBOX_FILE,
            ListKind::Todo => TODO_FILE,
            ListKind::Done => DONE_FILE,
        }
    }
}

/// One todo list in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoList {
    kind: ListKind,
    file: TodoFile,
    /// True if the list changed after the last load or save.
    dirty: bool,
}

impl TodoList {
    pub fn kind(&self) -> &ListKind {
        &self.kind
    }

    pub fn file(&self) -> &TodoFile {
        &self.file
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}

/// A task and its location. `index` is the position of the line in its
/// file, and the count includes blank lines. The operations that change a
/// task take this index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub list: &'a ListKind,
    pub index: usize,
    pub task: &'a Task,
}

/// The position in a list for a task that the caller adds or moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Top,
    Bottom,
}

/// The words that hide a task from one view. No context and no tag hides a
/// task on its own. The user names them in the settings of a front end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hide {
    /// Context names without the `@`. A task with one of these contexts is
    /// hidden.
    pub contexts: Vec<String>,
    /// Tag keys. [`Task::hidden_by_tag`] says when a tag hides a task: until
    /// the date in its value, or always if the value is not a date.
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

/// The user's settings for every view of the tasks. A front end reads them
/// from its settings and passes them to [`Vault::with_rules`]. The default
/// value hides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// What [`Vault::next_actions`] hides. Typical values are the contexts
    /// `waiting` and `someday`, and the tag `t` for a defer date.
    pub next: Hide,
    /// What a plain list of tasks hides. [`Vault::listed`] applies it.
    pub list: Hide,
    /// What [`Vault::agenda`] hides.
    pub agenda: Hide,
    /// The keys of the tags for the due date, the interval of a repeating
    /// task, the priority of a completed task, and the note of a task. The
    /// default value has the usual keys of todo.txt tools.
    pub tags: TagKeys,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    /// The lists in this order: the inbox, the todo list, and the archive.
    lists: Vec<TodoList>,
    rules: Rules,
}

impl Vault {
    /// Reads the three todo lists. A list with no file is empty. The vault
    /// starts with empty rules: no context hides a task and no tag defers
    /// one.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<Vault> {
        let mut lists = Vec::new();
        for kind in ListKind::ALL {
            let text = storage.read(kind.file_name())?.unwrap_or_default();
            lists.push(TodoList {
                kind,
                file: TodoFile::parse(&text),
                dirty: false,
            });
        }
        Ok(Vault {
            lists,
            rules: Rules::default(),
        })
    }

    /// Returns the vault with the user's rules.
    pub fn with_rules(mut self, rules: Rules) -> Vault {
        self.rules = rules;
        self
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Writes the lists that changed. Returns the number of files written.
    pub fn save<S: Storage + ?Sized>(&mut self, storage: &mut S) -> Result<usize> {
        let mut written = 0;
        for list in &mut self.lists {
            if list.dirty {
                storage.write(list.kind.file_name(), &list.file.to_string())?;
                list.dirty = false;
                written += 1;
            }
        }
        Ok(written)
    }

    pub fn lists(&self) -> &[TodoList] {
        &self.lists
    }

    pub fn list(&self, kind: &ListKind) -> &TodoList {
        // `load` creates one list for each kind, in the order of
        // `ListKind::ALL`.
        match kind {
            ListKind::Inbox => &self.lists[0],
            ListKind::Todo => &self.lists[1],
            ListKind::Done => &self.lists[2],
        }
    }

    /// Returns the names of the projects that have an open task in the todo
    /// list, in alphabetical order. A project exists while a task has its
    /// `+name` word.
    pub fn projects(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .entries_in(&ListKind::Todo)
            .into_iter()
            .filter(|entry| !entry.task.is_completed())
            .flat_map(|entry| entry.task.projects())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Returns every task in every list, in list order and then in file
    /// order. Skips blank lines.
    pub fn entries(&self) -> Vec<Entry<'_>> {
        let mut entries = Vec::new();
        for list in &self.lists {
            for (index, task) in list.file.tasks().iter().enumerate() {
                if !task.is_blank() {
                    entries.push(Entry {
                        list: &list.kind,
                        index,
                        task,
                    });
                }
            }
        }
        entries
    }

    /// Returns the tasks of one list, in file order.
    pub fn entries_in(&self, kind: &ListKind) -> Vec<Entry<'_>> {
        self.entries()
            .into_iter()
            .filter(|entry| entry.list == kind)
            .collect()
    }

    /// Returns the tasks that a filter matches, in list order and then in
    /// file order.
    pub fn query(&self, filter: &Filter) -> Vec<Entry<'_>> {
        self.entries()
            .into_iter()
            .filter(|entry| filter.matches(entry, &self.rules.tags))
            .collect()
    }

    /// Returns the tasks that a filter matches and that the list rules do
    /// not hide on the date `today`, in list order and then in file order.
    pub fn listed(&self, filter: &Filter, today: Date) -> Vec<Entry<'_>> {
        self.query(filter)
            .into_iter()
            .filter(|entry| !self.rules.list.hides(entry.task, today))
            .collect()
    }

    /// Returns the tasks that the user can do on the date `today`, in file
    /// order. Those tasks are the open tasks in the todo list that the next
    /// rules do not hide.
    pub fn next_actions(&self, today: Date) -> Vec<Entry<'_>> {
        self.entries_in(&ListKind::Todo)
            .into_iter()
            .filter(|entry| !entry.task.is_completed())
            .filter(|entry| !self.rules.next.hides(entry.task, today))
            .collect()
    }

    /// Returns the open tasks with a due date on or before `until`, with the
    /// earliest due date first. The result includes overdue tasks, and
    /// excludes the archive and the tasks that the agenda rules hide on the
    /// date `today`. Tasks with the same due date stay in list order and
    /// then in file order.
    pub fn agenda(&self, today: Date, until: Date) -> Vec<(Date, Entry<'_>)> {
        let mut due: Vec<(Date, Entry<'_>)> = self
            .entries()
            .into_iter()
            .filter(|entry| *entry.list != ListKind::Done && !entry.task.is_completed())
            .filter(|entry| !self.rules.agenda.hides(entry.task, today))
            .filter_map(|entry| entry.task.due(&self.rules.tags).map(|date| (date, entry)))
            .filter(|(date, _)| *date <= until)
            .collect();
        // `sort_by_key` is stable, so tasks with equal dates keep their
        // order.
        due.sort_by_key(|(date, _)| *date);
        due
    }

    /// Adds a task from text that a person typed. If `today` is `Some` and
    /// the text has no creation date, sets the creation date to `today`.
    pub fn add(
        &mut self,
        kind: &ListKind,
        text: &str,
        today: Option<Date>,
        position: Position,
    ) -> Result<()> {
        let mut task = Task::new(text)?;
        if task.is_blank() {
            return Err(Error::Invalid("a task needs some text".into()));
        }
        if let Some(today) = today {
            if task.creation_date().is_none() && !task.is_completed() {
                task.set_creation_date(Some(today))?;
            }
        }
        let list = self.list_mut(kind);
        place(&mut list.file, task, position);
        list.dirty = true;
        Ok(())
    }

    /// Completes a task. For a repeating task, adds the next task on the
    /// line after the completed task. The completed task keeps its position
    /// until [`Vault::archive`] moves it to the archive.
    pub fn complete(&mut self, kind: &ListKind, index: usize, today: Date) -> Result<()> {
        // The tags that hide a task from the next actions hold its defer
        // dates. A repeating task moves those dates with its due date.
        let defer_tags = self.rules.next.tags.clone();
        let keys = self.rules.tags.clone();
        let list = self.list_mut(kind);
        let task = task_mut(list, index)?;
        if task.is_completed() {
            return Err(Error::Invalid("the task is already completed".into()));
        }
        task.complete(today, &keys);
        let next = next_occurrence(task, today, &defer_tags, &keys);
        if let Some(next) = next {
            list.file.insert(index + 1, next);
        }
        list.dirty = true;
        Ok(())
    }

    /// Reopens a completed task.
    pub fn uncomplete(&mut self, kind: &ListKind, index: usize) -> Result<()> {
        let keys = self.rules.tags.clone();
        let list = self.list_mut(kind);
        task_mut(list, index)?.uncomplete(&keys);
        list.dirty = true;
        Ok(())
    }

    /// Applies `edit` to a task. Keeps the change only if `edit` succeeds.
    pub fn edit<F>(&mut self, kind: &ListKind, index: usize, edit: F) -> Result<()>
    where
        F: FnOnce(&mut Task) -> Result<()>,
    {
        let list = self.list_mut(kind);
        let task = task_mut(list, index)?;
        let mut changed = task.clone();
        edit(&mut changed)?;
        *task = changed;
        list.dirty = true;
        Ok(())
    }

    /// Deletes a task and returns it.
    pub fn remove(&mut self, kind: &ListKind, index: usize) -> Result<Task> {
        let list = self.list_mut(kind);
        task_mut(list, index)?;
        let task = list
            .file
            .remove(index)
            .ok_or_else(|| no_task(&list.kind, index))?;
        list.dirty = true;
        Ok(task)
    }

    /// Moves a task from index `from` to index `to` in the same list.
    pub fn reorder(&mut self, kind: &ListKind, from: usize, to: usize) -> Result<()> {
        let list = self.list_mut(kind);
        if !list.file.move_task(from, to) {
            return Err(no_task(&list.kind, from.max(to)));
        }
        list.dirty = true;
        Ok(())
    }

    /// Moves a task to another list. To process the inbox, a front end
    /// moves each capture to the todo list.
    pub fn move_to(
        &mut self,
        from: &ListKind,
        index: usize,
        to: &ListKind,
        position: Position,
    ) -> Result<()> {
        if from == to {
            return Err(Error::Invalid("the task is already in that list".into()));
        }
        let task = self.remove(from, index)?;
        let list = self.list_mut(to);
        place(&mut list.file, task, position);
        list.dirty = true;
        Ok(())
    }

    /// Moves every completed task to the end of the archive, in list order
    /// and then in file order. Returns the number of tasks moved.
    pub fn archive(&mut self) -> usize {
        let mut completed = Vec::new();
        for list in &mut self.lists {
            if list.kind == ListKind::Done {
                continue;
            }
            let mut index = 0;
            while index < list.file.len() {
                if !list.file.tasks()[index].is_completed() {
                    index += 1;
                    continue;
                }
                if let Some(task) = list.file.remove(index) {
                    completed.push(task);
                    list.dirty = true;
                }
            }
        }
        let count = completed.len();
        if count > 0 {
            let done = self.list_mut(&ListKind::Done);
            for task in completed {
                done.file.push(task);
            }
            done.dirty = true;
        }
        count
    }

    fn list_mut(&mut self, kind: &ListKind) -> &mut TodoList {
        match kind {
            ListKind::Inbox => &mut self.lists[0],
            ListKind::Todo => &mut self.lists[1],
            ListKind::Done => &mut self.lists[2],
        }
    }
}

fn place(file: &mut TodoFile, task: Task, position: Position) {
    match position {
        Position::Top => file.insert(0, task),
        Position::Bottom => file.push(task),
    }
}

/// Returns the task on a line. Returns an error for a blank line, because a
/// blank line is not a task.
fn task_mut(list: &mut TodoList, index: usize) -> Result<&mut Task> {
    let kind = list.kind;
    match list.file.get_mut(index) {
        Some(task) if !task.is_blank() => Ok(task),
        _ => Err(no_task(&kind, index)),
    }
}

fn no_task(kind: &ListKind, index: usize) -> Error {
    Error::NotFound(format!(
        "no task on line {} of {}",
        index + 1,
        kind.file_name()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn sample() -> MemoryStorage {
        MemoryStorage::with_files(&[
            ("inbox.txt", "idea about tiles\nread that article\n"),
            (
                "todo.txt",
                "(A) Call Bob @phone due:2026-11-28\n\
                 \n\
                 Buy milk @errands\n\
                 Renew passport t:2026-12-15 due:2027-01-10\n\
                 Measure the wall +kitchen @home\n\
                 Order tiles +kitchen @computer due:2026-11-25\n\
                 Quote from Ann +kitchen @waiting due:2026-11-30\n\
                 Learn to sail @someday\n",
            ),
            ("README.md", "not a list\n"),
            ("kitchen.todo.txt", "not a list in this format\n"),
        ])
    }

    fn bodies(entries: &[Entry<'_>]) -> Vec<String> {
        entries.iter().map(|entry| entry.task.to_string()).collect()
    }

    /// Builds the rules of one view from context names and tag keys.
    fn hide(contexts: &[&str], tags: &[&str]) -> Hide {
        Hide {
            contexts: contexts.iter().map(|name| name.to_string()).collect(),
            tags: tags.iter().map(|key| key.to_string()).collect(),
        }
    }

    #[test]
    fn file_names_map_to_lists_and_back() {
        let cases = [
            ("inbox.txt", ListKind::Inbox),
            ("todo.txt", ListKind::Todo),
            ("done.txt", ListKind::Done),
        ];
        for (name, kind) in cases {
            assert_eq!(ListKind::from_file_name(name), Some(kind), "{name}");
            assert_eq!(kind.file_name(), name);
        }
        for name in ["notes.txt", "README.md", "kitchen.todo.txt", "todo.txt.bak"] {
            assert_eq!(ListKind::from_file_name(name), None, "{name}");
        }
    }

    #[test]
    fn loads_the_three_lists_and_ignores_other_files() {
        let vault = Vault::load(&sample()).unwrap();
        let kinds: Vec<ListKind> = vault.lists().iter().map(|list| *list.kind()).collect();
        assert_eq!(kinds, ListKind::ALL);
        assert_eq!(vault.entries_in(&ListKind::Inbox).len(), 2);
        assert_eq!(vault.entries_in(&ListKind::Todo).len(), 7);
        assert!(vault.entries_in(&ListKind::Done).is_empty());
    }

    #[test]
    fn an_empty_vault_has_the_three_lists_and_saves_nothing() {
        let mut storage = MemoryStorage::new();
        let mut vault = Vault::load(&storage).unwrap();
        assert_eq!(vault.lists().len(), 3);
        assert_eq!(vault.save(&mut storage).unwrap(), 0);
        assert_eq!(storage, MemoryStorage::new());
    }

    #[test]
    fn projects_come_from_the_open_tasks() {
        let mut vault = Vault::load(&MemoryStorage::with_files(&[
            ("inbox.txt", "Idea +unprocessed\n"),
            (
                "todo.txt",
                "Buy grout +kitchen\nRead book +learn-rust\nMeasure +kitchen +house\nx 2026-11-20 Old +finished\n",
            ),
        ]))
        .unwrap();
        assert_eq!(vault.projects(), vec!["house", "kitchen", "learn-rust"]);

        // A project ends when its last open task is completed.
        vault.complete(&ListKind::Todo, 1, d("2026-11-27")).unwrap();
        assert_eq!(vault.projects(), vec!["house", "kitchen"]);
    }

    #[test]
    fn next_actions_skip_deferred_tasks_and_hidden_contexts() {
        let rules = Rules {
            next: hide(&["waiting", "someday"], &["t"]),
            ..Rules::default()
        };
        let mut vault = Vault::load(&sample()).unwrap().with_rules(rules);
        vault.complete(&ListKind::Todo, 2, d("2026-11-27")).unwrap();

        let today = vault.next_actions(d("2026-11-27"));
        assert_eq!(
            bodies(&today),
            vec![
                "(A) Call Bob @phone due:2026-11-28",
                "Measure the wall +kitchen @home",
                "Order tiles +kitchen @computer due:2026-11-25",
            ]
        );
        // An index counts blank lines, so a caller can pass the index to an
        // operation that changes the task.
        assert_eq!(today[0].index, 0);
        assert_eq!(today[1].index, 4);

        let later = vault.next_actions(d("2026-12-15"));
        assert!(bodies(&later).contains(&"Renew passport t:2026-12-15 due:2027-01-10".to_string()));

        // No context and no tag has a meaning of its own. With empty rules,
        // every open task in the todo list is a next action.
        let vault = vault.with_rules(Rules::default());
        assert_eq!(
            bodies(&vault.next_actions(d("2026-11-27"))),
            vec![
                "(A) Call Bob @phone due:2026-11-28",
                "Renew passport t:2026-12-15 due:2027-01-10",
                "Measure the wall +kitchen @home",
                "Order tiles +kitchen @computer due:2026-11-25",
                "Quote from Ann +kitchen @waiting due:2026-11-30",
                "Learn to sail @someday",
            ]
        );

        // Any context can hide a task, and any tag can defer one.
        let vault = vault.with_rules(Rules {
            next: hide(&["phone"], &["due"]),
            ..Rules::default()
        });
        assert_eq!(
            bodies(&vault.next_actions(d("2026-11-27"))),
            vec![
                "Measure the wall +kitchen @home",
                "Order tiles +kitchen @computer due:2026-11-25",
                "Learn to sail @someday",
            ]
        );
    }

    #[test]
    fn a_repeating_task_moves_only_the_defer_tags_of_the_rules() {
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "File taxes due:2026-04-15 t:2026-04-01 rec:+1y\n",
        )]);
        let mut plain = Vault::load(&storage).unwrap();
        plain.complete(&ListKind::Todo, 0, d("2026-04-10")).unwrap();
        assert_eq!(
            plain.list(&ListKind::Todo).file().tasks()[1].to_string(),
            "File taxes due:2027-04-15 t:2026-04-01 rec:+1y"
        );

        let mut with_rules = Vault::load(&storage).unwrap().with_rules(Rules {
            next: hide(&[], &["t"]),
            ..Rules::default()
        });
        with_rules
            .complete(&ListKind::Todo, 0, d("2026-04-10"))
            .unwrap();
        assert_eq!(
            with_rules.list(&ListKind::Todo).file().tasks()[1].to_string(),
            "File taxes due:2027-04-15 t:2027-04-01 rec:+1y"
        );
    }

    #[test]
    fn agenda_is_sorted_by_due_date_and_includes_overdue_tasks() {
        let vault = Vault::load(&sample()).unwrap();
        let agenda = vault.agenda(d("2026-11-27"), d("2026-11-30"));
        let lines: Vec<String> = agenda
            .iter()
            .map(|(date, entry)| format!("{date} {}", entry.task.body()))
            .collect();
        assert_eq!(
            lines,
            vec![
                "2026-11-25 Order tiles +kitchen @computer due:2026-11-25",
                "2026-11-28 Call Bob @phone due:2026-11-28",
                "2026-11-30 Quote from Ann +kitchen @waiting due:2026-11-30",
            ]
        );
    }

    #[test]
    fn each_view_hides_by_its_own_rules() {
        let rules = Rules {
            next: hide(&["waiting"], &["t"]),
            list: hide(&["someday"], &[]),
            agenda: hide(&["waiting"], &["t"]),
            ..Rules::default()
        };
        let vault = Vault::load(&sample()).unwrap().with_rules(rules);
        let today = d("2026-11-27");

        // The agenda hides the waiting task, and it hides the deferred task
        // until its defer date.
        let due = |until: &str| -> Vec<String> {
            vault
                .agenda(today, d(until))
                .iter()
                .map(|(_, entry)| entry.task.body().to_string())
                .collect()
        };
        assert_eq!(
            due("2027-12-31"),
            vec![
                "Order tiles +kitchen @computer due:2026-11-25",
                "Call Bob @phone due:2026-11-28",
            ]
        );
        let on_defer_date = vault.agenda(d("2026-12-15"), d("2027-12-31"));
        assert_eq!(on_defer_date.len(), 3);

        // The list hides only the someday task.
        let listed = bodies(&vault.listed(&Filter::default(), today));
        assert_eq!(listed.len(), 8);
        assert!(!listed.contains(&"Learn to sail @someday".to_string()));
        assert!(listed.contains(&"Quote from Ann +kitchen @waiting due:2026-11-30".to_string()));

        // The next actions keep the someday task, because the next rules do
        // not name it.
        let next = bodies(&vault.next_actions(today));
        assert!(next.contains(&"Learn to sail @someday".to_string()));
        assert!(!next.contains(&"Quote from Ann +kitchen @waiting due:2026-11-30".to_string()));
    }

    #[test]
    fn adding_and_removing_words_edits_the_task_in_place() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .edit(&ListKind::Todo, 4, |task| task.add_word("@waiting"))
            .unwrap();
        vault
            .edit(&ListKind::Todo, 6, |task| {
                task.remove_word("@waiting");
                Ok(())
            })
            .unwrap();
        assert!(vault
            .edit(&ListKind::Todo, 1, |task| task.add_word("@waiting"))
            .is_err());
        vault.save(&mut storage).unwrap();

        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "(A) Call Bob @phone due:2026-11-28\n\
             \n\
             Buy milk @errands\n\
             Renew passport t:2026-12-15 due:2027-01-10\n\
             Measure the wall +kitchen @home @waiting\n\
             Order tiles +kitchen @computer due:2026-11-25\n\
             Quote from Ann +kitchen due:2026-11-30\n\
             Learn to sail @someday\n"
        );
    }

    #[test]
    fn adding_stamps_the_creation_date_and_respects_position() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .add(
                &ListKind::Inbox,
                "(B) new at the bottom",
                Some(d("2026-11-27")),
                Position::Bottom,
            )
            .unwrap();
        vault
            .add(
                &ListKind::Inbox,
                "2026-01-01 new at the top",
                Some(d("2026-11-27")),
                Position::Top,
            )
            .unwrap();
        vault
            .add(&ListKind::Inbox, "no date", None, Position::Bottom)
            .unwrap();
        assert!(vault
            .add(&ListKind::Inbox, "   ", None, Position::Bottom)
            .is_err());
        assert!(vault
            .add(&ListKind::Inbox, "two\nlines", None, Position::Bottom)
            .is_err());

        assert_eq!(vault.save(&mut storage).unwrap(), 1);
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "2026-01-01 new at the top\nidea about tiles\nread that article\n(B) 2026-11-27 new at the bottom\nno date\n"
        );
    }

    #[test]
    fn saving_writes_only_changed_lists_and_keeps_other_files() {
        let mut storage = sample();
        let before = storage.clone();
        let mut vault = Vault::load(&storage).unwrap();
        assert_eq!(vault.save(&mut storage).unwrap(), 0);
        assert_eq!(storage, before);

        vault.reorder(&ListKind::Inbox, 1, 0).unwrap();
        assert_eq!(vault.save(&mut storage).unwrap(), 1);
        assert_eq!(vault.save(&mut storage).unwrap(), 0);
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "read that article\nidea about tiles\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap(),
            before.read("todo.txt").unwrap()
        );
        assert_eq!(storage.read("done.txt").unwrap(), None);
        assert_eq!(
            storage.read("kitchen.todo.txt").unwrap(),
            before.read("kitchen.todo.txt").unwrap()
        );
    }

    #[test]
    fn completing_a_repeating_task_leaves_the_next_one_after_it() {
        let mut storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "first\n(A) Water plants due:2026-11-27 rec:1w\nlast\n",
        )]);
        let mut vault = Vault::load(&storage).unwrap();
        vault.complete(&ListKind::Todo, 1, d("2026-11-27")).unwrap();
        assert!(vault.complete(&ListKind::Todo, 1, d("2026-11-27")).is_err());
        vault.save(&mut storage).unwrap();
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "first\nx 2026-11-27 Water plants due:2026-11-27 rec:1w pri:A\n(A) Water plants due:2026-12-04 rec:1w\nlast\n"
        );
    }

    #[test]
    fn blank_lines_and_missing_lines_are_not_tasks() {
        let mut vault = Vault::load(&sample()).unwrap();
        assert!(vault.complete(&ListKind::Todo, 1, d("2026-11-27")).is_err());
        assert!(vault
            .complete(&ListKind::Todo, 99, d("2026-11-27"))
            .is_err());
        assert!(vault.remove(&ListKind::Todo, 1).is_err());
        assert!(vault.reorder(&ListKind::Todo, 0, 99).is_err());
    }

    #[test]
    fn a_failed_edit_changes_nothing() {
        let mut vault = Vault::load(&sample()).unwrap();
        let result = vault.edit(&ListKind::Todo, 0, |task| {
            task.set_body("changed")?;
            task.set_priority(Some('?'), &TagKeys::default())
        });
        assert!(result.is_err());
        let list = vault.list(&ListKind::Todo);
        assert_eq!(
            list.file().tasks()[0].to_string(),
            "(A) Call Bob @phone due:2026-11-28"
        );
        assert!(!list.is_dirty());

        vault
            .edit(&ListKind::Todo, 0, |task| {
                task.set_priority(Some('B'), &TagKeys::default())
            })
            .unwrap();
        let list = vault.list(&ListKind::Todo);
        assert_eq!(
            list.file().tasks()[0].to_string(),
            "(B) Call Bob @phone due:2026-11-28"
        );
    }

    #[test]
    fn processing_the_inbox_moves_tasks_to_the_todo_list() {
        let mut storage = MemoryStorage::with_files(&[
            ("inbox.txt", "idea about tiles\nread that article\n"),
            ("todo.txt", "Call Bob\n"),
        ]);
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Todo, Position::Top)
            .unwrap();
        vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Todo, Position::Bottom)
            .unwrap();
        assert!(vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Todo, Position::Bottom)
            .is_err());
        assert!(vault
            .move_to(&ListKind::Todo, 0, &ListKind::Todo, Position::Bottom)
            .is_err());
        vault.save(&mut storage).unwrap();

        assert_eq!(storage.read("inbox.txt").unwrap().unwrap(), "");
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "idea about tiles\nCall Bob\nread that article\n"
        );
    }

    #[test]
    fn archiving_moves_completed_tasks_to_done_in_order() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault.complete(&ListKind::Todo, 5, d("2026-11-27")).unwrap();
        vault.complete(&ListKind::Todo, 0, d("2026-11-26")).unwrap();
        vault
            .complete(&ListKind::Inbox, 1, d("2026-11-27"))
            .unwrap();
        assert_eq!(vault.archive(), 3);
        assert_eq!(vault.archive(), 0);
        vault.save(&mut storage).unwrap();

        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 read that article\n\
             x 2026-11-26 Call Bob @phone due:2026-11-28 pri:A\n\
             x 2026-11-27 Order tiles +kitchen @computer due:2026-11-25\n"
        );
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "idea about tiles\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "\n\
             Buy milk @errands\n\
             Renew passport t:2026-12-15 due:2027-01-10\n\
             Measure the wall +kitchen @home\n\
             Quote from Ann +kitchen @waiting due:2026-11-30\n\
             Learn to sail @someday\n"
        );
    }
}
