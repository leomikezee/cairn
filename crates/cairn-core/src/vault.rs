//! The todo lists of a vault and the operations on them.
//!
//! A vault has four fixed lists and one list for each project. All the
//! lists are files in the vault root. `specs/vault-format.md` specifies
//! them.
//!
//! | File               | List         | Contents                          |
//! |--------------------|--------------|-----------------------------------|
//! | `inbox.txt`        | Inbox        | Captures that are not processed   |
//! | `todo.txt`         | Next actions | Actions that belong to no project |
//! | `<name>.todo.txt`  | Project list | The actions of project `<name>`   |
//! | `someday.txt`      | Someday list | Things with no commitment yet     |
//! | `done.txt`         | Archive      | Completed tasks                   |
//!
//! A [`Vault`] keeps the lists in memory. Only [`Vault::load`] and
//! [`Vault::save`] use the storage.

use crate::date::Date;
use crate::error::{Error, Result};
use crate::query::Filter;
use crate::recur::next_occurrence;
use crate::storage::Storage;
use crate::task::Task;
use crate::todo_file::TodoFile;

const PROJECT_SUFFIX: &str = ".todo.txt";

/// The kind of a todo list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListKind {
    Inbox,
    Next,
    /// A project list. The project name is the file name without
    /// `.todo.txt`.
    Project(String),
    Someday,
    Done,
}

impl ListKind {
    /// Returns the project list for a project name. Returns an error if the
    /// name is not valid. A valid name is not empty, does not start with a
    /// dot, and contains no whitespace, no control characters, no `/`, and
    /// no `\`.
    pub fn project(name: &str) -> Result<ListKind> {
        if is_project_name(name) {
            Ok(ListKind::Project(name.to_string()))
        } else {
            Err(Error::Invalid(format!("{name:?} is not a valid project name")))
        }
    }

    /// Returns the kind of the todo list with this file name. Returns `None`
    /// if the file is not a todo list.
    pub fn from_file_name(name: &str) -> Option<ListKind> {
        match name {
            "inbox.txt" => Some(ListKind::Inbox),
            "todo.txt" => Some(ListKind::Next),
            "someday.txt" => Some(ListKind::Someday),
            "done.txt" => Some(ListKind::Done),
            _ => {
                let project = name.strip_suffix(PROJECT_SUFFIX)?;
                ListKind::project(project).ok()
            }
        }
    }

    pub fn file_name(&self) -> String {
        match self {
            ListKind::Inbox => "inbox.txt".to_string(),
            ListKind::Next => "todo.txt".to_string(),
            ListKind::Someday => "someday.txt".to_string(),
            ListKind::Done => "done.txt".to_string(),
            ListKind::Project(name) => format!("{name}{PROJECT_SUFFIX}"),
        }
    }

    /// Returns the project name of a project list. Returns `None` for the
    /// other kinds.
    pub fn project_name(&self) -> Option<&str> {
        match self {
            ListKind::Project(name) => Some(name),
            _ => None,
        }
    }

    /// Returns true for the lists that contain actions to do now. Those
    /// lists are the next actions and the project lists.
    pub fn is_actionable(&self) -> bool {
        matches!(self, ListKind::Next | ListKind::Project(_))
    }
}

fn is_project_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '\\')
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

impl Entry<'_> {
    /// Returns true if the task belongs to the project. A task belongs to a
    /// project if the task is in the project list or has the `+name` word.
    pub fn in_project(&self, name: &str) -> bool {
        self.list.project_name() == Some(name) || self.task.projects().contains(&name)
    }
}

/// The position in a list for a task that the caller adds or moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    /// The lists in this order: the inbox, the next actions, the project
    /// lists by name, the someday list, and the archive.
    lists: Vec<TodoList>,
}

impl Vault {
    /// Reads every todo list in the vault root. The four fixed lists always
    /// exist in memory. A fixed list with no file is empty.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<Vault> {
        let mut lists = Vec::new();
        for name in storage.list_files("")? {
            let Some(kind) = ListKind::from_file_name(&name) else {
                continue;
            };
            // A sync tool can delete a file after `list_files` returns its
            // name. Skip a file that no longer exists.
            let Some(text) = storage.read(&name)? else {
                continue;
            };
            lists.push(TodoList {
                kind,
                file: TodoFile::parse(&text),
                dirty: false,
            });
        }
        for kind in [
            ListKind::Inbox,
            ListKind::Next,
            ListKind::Someday,
            ListKind::Done,
        ] {
            if !lists.iter().any(|list| list.kind == kind) {
                lists.push(TodoList {
                    kind,
                    file: TodoFile::new(),
                    dirty: false,
                });
            }
        }
        lists.sort_by(|a, b| a.kind.cmp(&b.kind));
        Ok(Vault { lists })
    }

    /// Writes the lists that changed. Returns the number of files written.
    pub fn save<S: Storage + ?Sized>(&mut self, storage: &mut S) -> Result<usize> {
        let mut written = 0;
        for list in &mut self.lists {
            if list.dirty {
                storage.write(&list.kind.file_name(), &list.file.to_string())?;
                list.dirty = false;
                written += 1;
            }
        }
        Ok(written)
    }

    pub fn lists(&self) -> &[TodoList] {
        &self.lists
    }

    pub fn list(&self, kind: &ListKind) -> Option<&TodoList> {
        self.lists.iter().find(|list| &list.kind == kind)
    }

    /// Returns the project names in alphabetical order.
    pub fn projects(&self) -> Vec<&str> {
        self.lists
            .iter()
            .filter_map(|list| list.kind.project_name())
            .collect()
    }

    /// Adds an empty project list. The next save creates the file.
    pub fn create_project(&mut self, name: &str) -> Result<()> {
        let kind = ListKind::project(name)?;
        if self.list(&kind).is_some() {
            return Err(Error::Invalid(format!("project {name:?} already exists")));
        }
        self.lists.push(TodoList {
            kind,
            file: TodoFile::new(),
            dirty: true,
        });
        self.lists.sort_by(|a, b| a.kind.cmp(&b.kind));
        Ok(())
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
            .filter(|entry| filter.matches(entry))
            .collect()
    }

    /// Returns the tasks that the user can do on the date `today`, in file
    /// order. Those tasks are the open tasks in the next actions and in the
    /// project lists that have no defer date after `today`.
    pub fn next_actions(&self, today: Date) -> Vec<Entry<'_>> {
        self.entries()
            .into_iter()
            .filter(|entry| entry.list.is_actionable())
            .filter(|entry| !entry.task.is_completed())
            .filter(|entry| entry.task.threshold().map_or(true, |date| date <= today))
            .collect()
    }

    /// Returns the open tasks with a due date on or before `until`, with the
    /// earliest due date first. The result includes overdue tasks and
    /// excludes the archive. Tasks with the same due date stay in list order
    /// and then in file order.
    pub fn agenda(&self, until: Date) -> Vec<(Date, Entry<'_>)> {
        let mut due: Vec<(Date, Entry<'_>)> = self
            .entries()
            .into_iter()
            .filter(|entry| *entry.list != ListKind::Done && !entry.task.is_completed())
            .filter_map(|entry| entry.task.due().map(|date| (date, entry)))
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
        let list = self.list_mut(kind)?;
        place(&mut list.file, task, position);
        list.dirty = true;
        Ok(())
    }

    /// Completes a task. For a repeating task, adds the next task on the
    /// line after the completed task. The completed task keeps its position
    /// until [`Vault::archive`] moves it to the archive.
    pub fn complete(&mut self, kind: &ListKind, index: usize, today: Date) -> Result<()> {
        let list = self.list_mut(kind)?;
        let task = task_mut(list, index)?;
        if task.is_completed() {
            return Err(Error::Invalid("the task is already completed".into()));
        }
        task.complete(today);
        let next = next_occurrence(task, today);
        if let Some(next) = next {
            list.file.insert(index + 1, next);
        }
        list.dirty = true;
        Ok(())
    }

    /// Reopens a completed task.
    pub fn uncomplete(&mut self, kind: &ListKind, index: usize) -> Result<()> {
        let list = self.list_mut(kind)?;
        task_mut(list, index)?.uncomplete();
        list.dirty = true;
        Ok(())
    }

    /// Applies `edit` to a task. Keeps the change only if `edit` succeeds.
    pub fn edit<F>(&mut self, kind: &ListKind, index: usize, edit: F) -> Result<()>
    where
        F: FnOnce(&mut Task) -> Result<()>,
    {
        let list = self.list_mut(kind)?;
        let task = task_mut(list, index)?;
        let mut changed = task.clone();
        edit(&mut changed)?;
        *task = changed;
        list.dirty = true;
        Ok(())
    }

    /// Deletes a task and returns it.
    pub fn remove(&mut self, kind: &ListKind, index: usize) -> Result<Task> {
        let list = self.list_mut(kind)?;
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
        let list = self.list_mut(kind)?;
        if !list.file.move_task(from, to) {
            return Err(no_task(&list.kind, from.max(to)));
        }
        list.dirty = true;
        Ok(())
    }

    /// Moves a task to another list. To process the inbox, a front end
    /// moves each capture to the next actions, a project list, or the
    /// someday list.
    ///
    /// Adds the `+project` word to a task that leaves a project list, so
    /// the task still names its project.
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
        // Check that the destination exists before the task is removed.
        // Otherwise a failure would lose the task.
        self.list_mut(to)?;
        let mut task = self.remove(from, index)?;
        if let Some(project) = from.project_name() {
            task.add_project(project);
        }
        let list = self.list_mut(to)?;
        place(&mut list.file, task, position);
        list.dirty = true;
        Ok(())
    }

    /// Moves every completed task to the end of the archive, in list order
    /// and then in file order. Adds the `+project` word to each task from a
    /// project list. Returns the number of tasks moved.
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
                if let Some(mut task) = list.file.remove(index) {
                    if let Some(project) = list.kind.project_name() {
                        task.add_project(project);
                    }
                    completed.push(task);
                    list.dirty = true;
                }
            }
        }
        let count = completed.len();
        if count > 0 {
            if let Some(done) = self.lists.iter_mut().find(|list| list.kind == ListKind::Done) {
                for task in completed {
                    done.file.push(task);
                }
                done.dirty = true;
            }
        }
        count
    }

    fn list_mut(&mut self, kind: &ListKind) -> Result<&mut TodoList> {
        self.lists
            .iter_mut()
            .find(|list| &list.kind == kind)
            .ok_or_else(|| Error::NotFound(format!("list {}", kind.file_name())))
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
    let kind = list.kind.clone();
    match list.file.get_mut(index) {
        Some(task) if !task.is_blank() => Ok(task),
        _ => Err(no_task(&kind, index)),
    }
}

fn no_task(kind: &ListKind, index: usize) -> Error {
    Error::NotFound(format!("no task on line {} of {}", index + 1, kind.file_name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn project(name: &str) -> ListKind {
        ListKind::project(name).unwrap()
    }

    fn sample() -> MemoryStorage {
        MemoryStorage::with_files(&[
            ("inbox.txt", "idea about tiles\nread that article\n"),
            (
                "todo.txt",
                "(A) Call Bob @phone due:2026-11-28\n\nBuy milk @errands\nRenew passport t:2026-12-15 due:2027-01-10\n",
            ),
            (
                "kitchen.todo.txt",
                "Measure the wall @home\nOrder tiles @computer due:2026-11-25\n",
            ),
            ("someday.txt", "Learn to sail\n"),
            ("README.md", "not a list\n"),
            ("notes.txt", "not a list either\n"),
        ])
    }

    fn bodies(entries: &[Entry<'_>]) -> Vec<String> {
        entries.iter().map(|entry| entry.task.to_string()).collect()
    }

    #[test]
    fn file_names_map_to_lists_and_back() {
        let cases = [
            ("inbox.txt", ListKind::Inbox),
            ("todo.txt", ListKind::Next),
            ("someday.txt", ListKind::Someday),
            ("done.txt", ListKind::Done),
            ("kitchen.todo.txt", project("kitchen")),
            ("learn-rust.todo.txt", project("learn-rust")),
        ];
        for (name, kind) in cases {
            assert_eq!(ListKind::from_file_name(name), Some(kind.clone()), "{name}");
            assert_eq!(kind.file_name(), name);
        }
        for name in ["notes.txt", "README.md", ".todo.txt", "two words.todo.txt", "todo.txt.bak"] {
            assert_eq!(ListKind::from_file_name(name), None, "{name}");
        }
    }

    #[test]
    fn rejects_project_names_that_cannot_be_file_names_or_words() {
        for name in ["", "two words", "a/b", "a\\b", ".hidden", "tab\tname"] {
            assert!(ListKind::project(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn loads_lists_in_a_fixed_order() {
        let vault = Vault::load(&sample()).unwrap();
        let kinds: Vec<&ListKind> = vault.lists().iter().map(|list| list.kind()).collect();
        assert_eq!(
            kinds,
            vec![
                &ListKind::Inbox,
                &ListKind::Next,
                &project("kitchen"),
                &ListKind::Someday,
                &ListKind::Done,
            ]
        );
        assert_eq!(vault.projects(), vec!["kitchen"]);
    }

    #[test]
    fn an_empty_vault_has_the_fixed_lists_and_saves_nothing() {
        let mut storage = MemoryStorage::new();
        let mut vault = Vault::load(&storage).unwrap();
        assert_eq!(vault.lists().len(), 4);
        assert_eq!(vault.save(&mut storage).unwrap(), 0);
        assert_eq!(storage, MemoryStorage::new());
    }

    #[test]
    fn next_actions_skip_other_lists_done_and_deferred_tasks() {
        let mut vault = Vault::load(&sample()).unwrap();
        vault.complete(&ListKind::Next, 2, d("2026-11-27")).unwrap();

        let today = vault.next_actions(d("2026-11-27"));
        assert_eq!(
            bodies(&today),
            vec![
                "(A) Call Bob @phone due:2026-11-28",
                "Measure the wall @home",
                "Order tiles @computer due:2026-11-25",
            ]
        );
        // An index counts blank lines, so a caller can pass the index to an
        // operation that changes the task.
        assert_eq!(today[0].index, 0);
        assert_eq!(today[1].index, 0);

        let later = vault.next_actions(d("2026-12-15"));
        assert!(bodies(&later).contains(&"Renew passport t:2026-12-15 due:2027-01-10".to_string()));
    }

    #[test]
    fn agenda_is_sorted_by_due_date_and_includes_overdue_tasks() {
        let vault = Vault::load(&sample()).unwrap();
        let agenda = vault.agenda(d("2026-11-30"));
        let lines: Vec<String> = agenda
            .iter()
            .map(|(date, entry)| format!("{date} {}", entry.task.body()))
            .collect();
        assert_eq!(
            lines,
            vec![
                "2026-11-25 Order tiles @computer due:2026-11-25",
                "2026-11-28 Call Bob @phone due:2026-11-28",
            ]
        );
    }

    #[test]
    fn entries_know_their_project() {
        let vault = Vault::load(&MemoryStorage::with_files(&[
            ("todo.txt", "Buy grout +kitchen\nBuy milk\n"),
            ("kitchen.todo.txt", "Measure the wall\n"),
        ]))
        .unwrap();
        let in_kitchen: Vec<String> = vault
            .entries()
            .into_iter()
            .filter(|entry| entry.in_project("kitchen"))
            .map(|entry| entry.task.to_string())
            .collect();
        assert_eq!(in_kitchen, vec!["Buy grout +kitchen", "Measure the wall"]);
    }

    #[test]
    fn adding_stamps_the_creation_date_and_respects_position() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .add(&ListKind::Inbox, "(B) new at the bottom", Some(d("2026-11-27")), Position::Bottom)
            .unwrap();
        vault
            .add(&ListKind::Inbox, "2026-01-01 new at the top", Some(d("2026-11-27")), Position::Top)
            .unwrap();
        vault.add(&ListKind::Inbox, "no date", None, Position::Bottom).unwrap();
        assert!(vault.add(&ListKind::Inbox, "   ", None, Position::Bottom).is_err());
        assert!(vault.add(&ListKind::Inbox, "two\nlines", None, Position::Bottom).is_err());
        assert!(vault.add(&project("missing"), "x", None, Position::Bottom).is_err());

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
        assert_eq!(storage.read("todo.txt").unwrap(), before.read("todo.txt").unwrap());
        assert_eq!(storage.read("done.txt").unwrap(), None);
    }

    #[test]
    fn completing_a_repeating_task_leaves_the_next_one_after_it() {
        let mut storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "first\n(A) Water plants due:2026-11-27 rec:1w\nlast\n",
        )]);
        let mut vault = Vault::load(&storage).unwrap();
        vault.complete(&ListKind::Next, 1, d("2026-11-27")).unwrap();
        assert!(vault.complete(&ListKind::Next, 1, d("2026-11-27")).is_err());
        vault.save(&mut storage).unwrap();
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "first\nx 2026-11-27 Water plants due:2026-11-27 rec:1w pri:A\n(A) Water plants due:2026-12-04 rec:1w\nlast\n"
        );
    }

    #[test]
    fn blank_lines_and_missing_lines_are_not_tasks() {
        let mut vault = Vault::load(&sample()).unwrap();
        assert!(vault.complete(&ListKind::Next, 1, d("2026-11-27")).is_err());
        assert!(vault.complete(&ListKind::Next, 99, d("2026-11-27")).is_err());
        assert!(vault.remove(&ListKind::Next, 1).is_err());
        assert!(vault.reorder(&ListKind::Next, 0, 99).is_err());
    }

    #[test]
    fn a_failed_edit_changes_nothing() {
        let mut vault = Vault::load(&sample()).unwrap();
        let result = vault.edit(&ListKind::Next, 0, |task| {
            task.set_body("changed")?;
            task.set_priority(Some('?'))
        });
        assert!(result.is_err());
        let list = vault.list(&ListKind::Next).unwrap();
        assert_eq!(list.file().tasks()[0].to_string(), "(A) Call Bob @phone due:2026-11-28");
        assert!(!list.is_dirty());

        vault
            .edit(&ListKind::Next, 0, |task| task.set_priority(Some('B')))
            .unwrap();
        let list = vault.list(&ListKind::Next).unwrap();
        assert_eq!(list.file().tasks()[0].to_string(), "(B) Call Bob @phone due:2026-11-28");
    }

    #[test]
    fn processing_the_inbox_moves_tasks_to_other_lists() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .move_to(&ListKind::Inbox, 0, &project("kitchen"), Position::Top)
            .unwrap();
        vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Someday, Position::Bottom)
            .unwrap();
        assert!(vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Next, Position::Bottom)
            .is_err());
        vault.save(&mut storage).unwrap();

        assert_eq!(storage.read("inbox.txt").unwrap().unwrap(), "");
        assert_eq!(
            storage.read("kitchen.todo.txt").unwrap().unwrap(),
            "idea about tiles\nMeasure the wall @home\nOrder tiles @computer due:2026-11-25\n"
        );
        assert_eq!(
            storage.read("someday.txt").unwrap().unwrap(),
            "Learn to sail\nread that article\n"
        );
    }

    #[test]
    fn a_move_to_a_missing_list_keeps_the_task() {
        let mut vault = Vault::load(&sample()).unwrap();
        assert!(vault
            .move_to(&ListKind::Inbox, 0, &project("missing"), Position::Bottom)
            .is_err());
        assert!(vault
            .move_to(&ListKind::Inbox, 0, &ListKind::Inbox, Position::Bottom)
            .is_err());
        assert_eq!(vault.entries_in(&ListKind::Inbox).len(), 2);
    }

    #[test]
    fn a_task_leaving_a_project_list_keeps_the_project_name() {
        let mut vault = Vault::load(&sample()).unwrap();
        vault
            .move_to(&project("kitchen"), 0, &ListKind::Someday, Position::Bottom)
            .unwrap();
        assert_eq!(
            bodies(&vault.entries_in(&ListKind::Someday)),
            vec!["Learn to sail", "Measure the wall @home +kitchen"]
        );
    }

    #[test]
    fn archiving_moves_completed_tasks_to_done_in_order() {
        let mut storage = sample();
        let mut vault = Vault::load(&storage).unwrap();
        vault.complete(&project("kitchen"), 1, d("2026-11-27")).unwrap();
        vault.complete(&ListKind::Next, 0, d("2026-11-26")).unwrap();
        assert_eq!(vault.archive(), 2);
        assert_eq!(vault.archive(), 0);
        vault.save(&mut storage).unwrap();

        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-26 Call Bob @phone due:2026-11-28 pri:A\nx 2026-11-27 Order tiles @computer due:2026-11-25 +kitchen\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "\nBuy milk @errands\nRenew passport t:2026-12-15 due:2027-01-10\n"
        );
        assert_eq!(
            storage.read("kitchen.todo.txt").unwrap().unwrap(),
            "Measure the wall @home\n"
        );
    }

    #[test]
    fn creates_projects() {
        let mut storage = MemoryStorage::new();
        let mut vault = Vault::load(&storage).unwrap();
        vault.create_project("learn-rust").unwrap();
        assert!(vault.create_project("learn-rust").is_err());
        assert!(vault.create_project("two words").is_err());
        vault
            .add(&project("learn-rust"), "Read the book", None, Position::Bottom)
            .unwrap();
        vault.save(&mut storage).unwrap();
        assert_eq!(
            storage.read("learn-rust.todo.txt").unwrap().unwrap(),
            "Read the book\n"
        );
    }
}
