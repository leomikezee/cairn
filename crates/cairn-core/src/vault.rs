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

use std::fmt;
use std::str::FromStr;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::note::VAULT_DIRS;
use crate::query::Filter;
use crate::recur::next_occurrence;
use crate::storage::{SEPARATOR, Storage};
use crate::task::{DEFER_KEY, Task};
use crate::todo_file::TodoFile;

/// The file names of the three todo lists.
pub const INBOX_FILE: &str = "inbox.txt";
pub const TODO_FILE: &str = "todo.txt";
pub const DONE_FILE: &str = "done.txt";

/// The names of the three todo lists. A person types a name to choose a
/// list, and a task reference starts with it.
pub const INBOX_NAME: &str = "inbox";
pub const TODO_NAME: &str = "todo";
pub const DONE_NAME: &str = "done";

/// The character between the list and the line in a task reference.
const REF_SEPARATOR: char = ':';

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

/// The name and the file name of each list, in the order of the variants of
/// [`ListKind`]. This table is the one place that connects a kind with its
/// names.
const LISTS: [(ListKind, &str, &str); 3] = [
    (ListKind::Inbox, INBOX_NAME, INBOX_FILE),
    (ListKind::Todo, TODO_NAME, TODO_FILE),
    (ListKind::Done, DONE_NAME, DONE_FILE),
];

impl ListKind {
    /// The lists that every vault has.
    pub const ALL: [ListKind; 3] = [LISTS[0].0, LISTS[1].0, LISTS[2].0];

    /// Returns the position of the kind in [`ListKind::ALL`], in the table
    /// of the lists, and in the lists of a [`Vault`].
    fn position(self) -> usize {
        self as usize
    }

    pub fn file_name(&self) -> &'static str {
        LISTS[self.position()].2
    }

    /// Returns the name that a person types for the list, such as `todo`.
    pub fn name(&self) -> &'static str {
        LISTS[self.position()].1
    }
}

impl fmt::Display for ListKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ListKind {
    type Err = Error;

    /// Parses the name of a list: `inbox`, `todo`, or `done`.
    fn from_str(name: &str) -> Result<ListKind> {
        let found = LISTS.iter().find(|(_, list, _)| *list == name);
        found
            .map(|(kind, _, _)| *kind)
            .ok_or_else(|| Error::NoList(name.to_string()))
    }
}

/// A reference to one line of a list, in the form `LIST:LINE`, such as
/// `todo:3`. The line number in the text starts at 1 and counts blank
/// lines. `index` starts at 0, as the operations on a [`Vault`] expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskRef {
    pub list: ListKind,
    pub index: usize,
}

impl fmt::Display for TaskRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{REF_SEPARATOR}{}", self.list, self.index + 1)
    }
}

impl FromStr for TaskRef {
    type Err = Error;

    fn from_str(text: &str) -> Result<TaskRef> {
        let bad = || Error::BadTaskRef(text.to_string());
        let (list, line) = text.rsplit_once(REF_SEPARATOR).ok_or_else(bad)?;
        let line: usize = match line.parse() {
            Ok(line) if line >= 1 => line,
            _ => return Err(bad()),
        };
        Ok(TaskRef {
            list: list.parse()?,
            index: line - 1,
        })
    }
}

/// The characters of a line code, Crockford's base 32. It leaves out the
/// letters that look like digits.
const CODE_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
/// The number of characters of a line code.
const CODE_LENGTH: usize = 3;
/// The bits of the hash that one character of a line code takes.
const CODE_BITS: u32 = 5;
/// The start value and the factor of the FNV-1a hash of 64 bits.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Returns the code of a line: three characters made from its text, such as
/// `k7q`. A listing prints the code in the reference, as in `todo:3:k7q`. A
/// command that gets the reference with the code acts only if the line
/// still has the same text, so a line that another program changed after
/// the listing is safe.
///
/// The code is FNV-1a, written here and not taken from a crate. The code
/// must stay the same in every version of Cairn and on every platform. The
/// hasher of `std` does not promise that, and the hash is four lines.
pub fn line_code(task: &Task) -> String {
    let mut hash = FNV_OFFSET;
    for byte in task.to_string().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    (0..CODE_LENGTH)
        .map(|position| {
            let shift = CODE_BITS * position as u32;
            let digit = (hash >> shift) as usize % CODE_ALPHABET.len();
            char::from(CODE_ALPHABET[digit])
        })
        .collect()
}

/// A task reference as a person or a program types it: `LIST:LINE`, or
/// `LIST:LINE:CODE` with the code of the line from a listing. With the
/// code, [`Vault::check`] makes sure that the line did not change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedRef {
    pub task: TaskRef,
    /// The code of the line, from [`line_code`].
    pub code: Option<String>,
}

impl CheckedRef {
    /// Returns the reference of a task with the code of its line, as a
    /// listing shows it.
    pub fn of(list: ListKind, index: usize, task: &Task) -> CheckedRef {
        CheckedRef {
            task: TaskRef { list, index },
            code: Some(line_code(task)),
        }
    }
}

impl fmt::Display for CheckedRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.task)?;
        if let Some(code) = &self.code {
            write!(f, "{REF_SEPARATOR}{code}")?;
        }
        Ok(())
    }
}

impl FromStr for CheckedRef {
    type Err = Error;

    fn from_str(text: &str) -> Result<CheckedRef> {
        // The code is the part after the second separator.
        let (task, code) = match text.match_indices(REF_SEPARATOR).nth(1) {
            Some((at, _)) => (&text[..at], Some(&text[at + 1..])),
            None => (text, None),
        };
        if code.is_some_and(str::is_empty) {
            return Err(Error::BadTaskRef(text.to_string()));
        }
        Ok(CheckedRef {
            task: task.parse()?,
            code: code.map(str::to_string),
        })
    }
}

/// One todo list in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoList {
    kind: ListKind,
    file: TodoFile,
    /// True if the list changed after the last load or save.
    dirty: bool,
    /// The number of lines at the last load or save. [`Vault::save`]
    /// compares it with the current number to order the writes.
    saved_len: usize,
    /// The text of the file at the last load or save. [`Vault::save`]
    /// compares it with the storage, to find a change by another program.
    saved: String,
}

impl TodoList {
    /// Returns the number of lines that the list gained after the last load
    /// or save. The number is negative if the list lost lines.
    fn gain(&self) -> isize {
        self.file.len() as isize - self.saved_len as isize
    }

    pub fn file(&self) -> &TodoFile {
        &self.file
    }

    #[cfg(test)]
    fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Returns the tasks of the list, in file order. Skips blank lines.
    fn entries(&self) -> impl Iterator<Item = Entry<'_>> {
        self.file
            .tasks()
            .iter()
            .enumerate()
            .filter(|(_, task)| !task.is_blank())
            .map(move |(index, task)| Entry {
                list: self.kind,
                index,
                task,
            })
    }
}

/// A project with the counts that a list of projects shows. The text of a
/// summary is the name and the counts, for example `kitchen  2 open, 1 next`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectSummary<'a> {
    /// The name of the project, without the `+`.
    pub name: &'a str,
    /// The number of open tasks of the project in the todo list.
    pub open: usize,
    /// The number of those tasks that are next actions.
    pub next: usize,
}

impl fmt::Display for ProjectSummary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}  {} open, {} next", self.name, self.open, self.next)
    }
}

/// A task and its location. `index` is the position of the line in its
/// file, and the count includes blank lines. The operations that change a
/// task take this index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub list: ListKind,
    pub index: usize,
    pub task: &'a Task,
}

/// Where a task is after [`Vault::move_to`] or [`Vault::complete`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    /// The index of the task in the list that it moved to.
    pub index: usize,
    /// The index of the next task of a repeating task that was completed.
    /// The next task is in the list that the completed task left, on the
    /// line of the completed task.
    pub next: Option<usize>,
}

/// The position in a list for a task that the caller adds or moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Top,
    Bottom,
}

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
/// to [`Vault::with_rules`]. The default value hides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// What [`Vault::next_actions`] hides. Typical values are the contexts
    /// `waiting` and `someday`, and the tag `t` for a defer date.
    pub next: Hide,
    /// What a plain list of tasks hides. [`Vault::listed`] applies it.
    pub list: Hide,
    /// What [`Vault::agenda`] hides.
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

/// Creates the files and the folders of a new vault: the three todo lists
/// and [`VAULT_DIRS`]. Keeps every file and folder that already exists.
/// Returns the vault paths that this call created, files first. The path
/// of a folder ends with the separator.
pub fn create_vault<S: Storage + ?Sized>(storage: &mut S) -> Result<Vec<String>> {
    let mut created = Vec::new();
    for kind in ListKind::ALL {
        let name = kind.file_name();
        if !storage.exists(name)? {
            storage.write(name, "")?;
            created.push(name.to_string());
        }
    }
    for dir in VAULT_DIRS {
        if storage.create_dir(dir)? {
            created.push(format!("{dir}{SEPARATOR}"));
        }
    }
    Ok(created)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    /// The lists in this order: the inbox, the todo list, and the archive.
    lists: Vec<TodoList>,
    rules: Rules,
}

impl Vault {
    /// Reads the three todo lists. A list with no file is empty. The vault
    /// starts with empty rules, so no context and no tag hides a task.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> Result<Vault> {
        let mut lists = Vec::new();
        for kind in ListKind::ALL {
            let text = storage.read(kind.file_name())?.unwrap_or_default();
            let file = TodoFile::parse(&text);
            lists.push(TodoList {
                kind,
                saved_len: file.len(),
                file,
                dirty: false,
                saved: text,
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
    ///
    /// A list that gained lines goes to the storage before a list that lost
    /// lines. If a write fails after a task moved between two lists, the
    /// storage then has the task in both lists. No failure removes the task
    /// from both.
    ///
    /// Before the first write, `save` reads each file that it will write.
    /// If another program changed one of them after the last load or save,
    /// `save` writes nothing and returns [`Error::Changed`]. The lists in
    /// memory stay as they are. Load the vault again to continue.
    pub fn save<S: Storage + ?Sized>(&mut self, storage: &mut S) -> Result<usize> {
        let mut changed: Vec<&mut TodoList> =
            self.lists.iter_mut().filter(|list| list.dirty).collect();
        for list in &changed {
            let name = list.kind.file_name();
            if storage.read(name)?.unwrap_or_default() != list.saved {
                return Err(Error::Changed(name.to_string()));
            }
        }
        changed.sort_by_key(|list| std::cmp::Reverse(list.gain()));
        let mut written = 0;
        for list in changed {
            let text = list.file.to_string();
            storage.write(list.kind.file_name(), &text)?;
            list.dirty = false;
            list.saved_len = list.file.len();
            list.saved = text;
            written += 1;
        }
        Ok(written)
    }

    pub fn list(&self, kind: ListKind) -> &TodoList {
        // `load` creates one list for each kind, in the order of
        // `ListKind::ALL`.
        &self.lists[kind.position()]
    }

    /// Returns the [`TaskRef`] of a reference. If the reference has the code
    /// of its line, returns [`Error::LineChanged`] when the line has another
    /// text now, or no longer exists.
    pub fn check(&self, reference: &CheckedRef) -> Result<TaskRef> {
        if let Some(code) = &reference.code {
            let task = reference.task;
            let line = self.list(task.list).file().get(task.index);
            if line.is_none_or(|line| line_code(line) != *code) {
                return Err(Error::LineChanged(task));
            }
        }
        Ok(reference.task)
    }

    /// Returns the task of a reference, as [`Vault::check`] does, with the
    /// task on its line. Returns [`Error::NoTask`] for a blank line or a
    /// line past the end of the list.
    pub fn task(&self, reference: &CheckedRef) -> Result<(TaskRef, &Task)> {
        let task = self.check(reference)?;
        match self.list(task.list).file().get(task.index) {
            Some(line) if !line.is_blank() => Ok((task, line)),
            _ => Err(no_task(task.list, task.index)),
        }
    }

    /// Returns the names of the projects that have an open task in the todo
    /// list, in alphabetical order. A project exists while a task has its
    /// `+name` word.
    pub fn projects(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .open_in(ListKind::Todo)
            .into_iter()
            .flat_map(|entry| entry.task.projects())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Returns each project with its number of open tasks and its number of
    /// next actions on the date `today`, in alphabetical order.
    pub fn project_summaries(&self, today: Date) -> Vec<ProjectSummary<'_>> {
        let next = self.next_actions(today);
        self.projects()
            .into_iter()
            .map(|name| ProjectSummary {
                name,
                open: self.open_in_project(name).len(),
                next: next
                    .iter()
                    .filter(|entry| entry.task.has_project(name))
                    .count(),
            })
            .collect()
    }

    /// Returns every task in every list, in list order and then in file
    /// order. Skips blank lines.
    pub fn entries(&self) -> Vec<Entry<'_>> {
        self.lists.iter().flat_map(|list| list.entries()).collect()
    }

    /// Returns the tasks of one list, in file order.
    pub fn entries_in(&self, kind: ListKind) -> Vec<Entry<'_>> {
        self.list(kind).entries().collect()
    }

    /// Returns the open tasks of one list, in file order.
    pub fn open_in(&self, kind: ListKind) -> Vec<Entry<'_>> {
        self.list(kind)
            .entries()
            .filter(|entry| !entry.task.is_completed())
            .collect()
    }

    /// Returns the open tasks in the todo list that have the word `+name`,
    /// in file order.
    pub fn open_in_project(&self, name: &str) -> Vec<Entry<'_>> {
        self.list(ListKind::Todo)
            .entries()
            .filter(|entry| !entry.task.is_completed() && entry.task.has_project(name))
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
        self.open_in(ListKind::Todo)
            .into_iter()
            .filter(|entry| !self.rules.next.hides(entry.task, today))
            .collect()
    }

    /// Returns the open tasks that are due on a day, as the agenda shows
    /// them on the date `today`.
    pub fn due_on(&self, day: Date, today: Date) -> Vec<Entry<'_>> {
        self.agenda(today, day)
            .into_iter()
            .filter(|(date, _)| *date == day)
            .map(|(_, entry)| entry)
            .collect()
    }

    /// Returns the tasks that were completed on a day, from every list.
    pub fn completed_on(&self, day: Date) -> Vec<Entry<'_>> {
        self.entries()
            .into_iter()
            .filter(|entry| entry.task.completion_date() == Some(day))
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
            .filter(|entry| entry.list != ListKind::Done && !entry.task.is_completed())
            .filter(|entry| !self.rules.agenda.hides(entry.task, today))
            .filter_map(|entry| entry.task.due().map(|date| (date, entry)))
            .filter(|(date, _)| *date <= until)
            .collect();
        // `sort_by_key` is stable, so tasks with equal dates keep their
        // order.
        due.sort_by_key(|(date, _)| *date);
        due
    }

    /// Adds a task from text that a person typed. If `today` is `Some` and
    /// the text has no creation date, sets the creation date to `today`. A
    /// completed task keeps its dates. Returns the index of the new task.
    pub fn add(
        &mut self,
        kind: ListKind,
        text: &str,
        today: Option<Date>,
        position: Position,
    ) -> Result<usize> {
        let mut task = typed_task(text)?;
        if let Some(today) = today
            && task.creation_date().is_none()
            && !task.is_completed()
        {
            task.set_creation_date(Some(today))?;
        }
        let list = self.list_mut(kind);
        let index = place(&mut list.file, task, position);
        list.dirty = true;
        Ok(index)
    }

    /// Completes a task and moves it to the end of the archive, as
    /// [`Vault::move_to`] does. For a repeating task, the next task takes
    /// the line of the completed task. Returns an error for a completed
    /// task. [`Vault::archive`] moves the tasks that a person or another
    /// program completed in place.
    pub fn complete(&mut self, kind: ListKind, index: usize, today: Date) -> Result<Moved> {
        if task_mut(self.list_mut(kind), index)?.is_completed() {
            return Err(Error::AlreadyCompleted);
        }
        self.move_to(kind, index, ListKind::Done, Position::Bottom, today)
    }

    /// Reopens a completed task and returns where the task is. A task in the
    /// archive moves to the end of the todo list, as [`Vault::move_to`]
    /// does. A task in another list stays on its line. Returns an error for
    /// an open task, as [`Vault::complete`] does for a completed task.
    pub fn uncomplete(&mut self, kind: ListKind, index: usize) -> Result<TaskRef> {
        let list = self.list_mut(kind);
        let task = task_mut(list, index)?;
        if !task.is_completed() {
            return Err(Error::NotCompleted);
        }
        task.uncomplete();
        list.dirty = true;
        if kind != ListKind::Done {
            return Ok(TaskRef { list: kind, index });
        }
        let to = ListKind::Todo;
        let placed = self.relocate(kind, index, to, Position::Bottom)?;
        Ok(TaskRef {
            list: to,
            index: placed,
        })
    }

    /// Applies `edit` to a task. Keeps the change only if `edit` succeeds.
    pub fn edit<F>(&mut self, kind: ListKind, index: usize, edit: F) -> Result<()>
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

    /// Replaces the whole line of a task with text that a person typed. The
    /// text sets the priority, the dates, and the completion mark too. The
    /// task keeps its position.
    pub fn replace(&mut self, kind: ListKind, index: usize, text: &str) -> Result<()> {
        let replacement = typed_task(text)?;
        self.edit(kind, index, |task| {
            *task = replacement;
            Ok(())
        })
    }

    /// Deletes a task and returns it.
    pub fn remove(&mut self, kind: ListKind, index: usize) -> Result<Task> {
        let list = self.list_mut(kind);
        task_mut(list, index)?;
        let task = list.file.remove(index).expect("task_mut checked the index");
        list.dirty = true;
        Ok(task)
    }

    /// Moves a task from index `from` to index `to` in the same list.
    pub fn reorder(&mut self, kind: ListKind, from: usize, to: usize) -> Result<()> {
        let list = self.list_mut(kind);
        if !list.file.move_task(from, to) {
            return Err(no_task(list.kind, from.max(to)));
        }
        list.dirty = true;
        Ok(())
    }

    /// Moves a task to another list. To process the inbox, a front end
    /// moves each capture to the todo list.
    ///
    /// The archive holds completed tasks, so a move into it or out of it
    /// changes the completion mark:
    ///
    /// - An open task that moves to the archive is completed on the date
    ///   `today`. For a repeating task, the next task takes the line of the
    ///   completed task in the list that it leaves.
    /// - A completed task that leaves the archive is open again.
    /// - A move between the inbox and the todo list keeps the mark.
    pub fn move_to(
        &mut self,
        from: ListKind,
        index: usize,
        to: ListKind,
        position: Position,
        today: Date,
    ) -> Result<Moved> {
        if from == to {
            return Err(Error::SameList);
        }
        let task = task_mut(self.list_mut(from), index)?;
        let mut next = None;
        if to == ListKind::Done && !task.is_completed() {
            // Build the next task from the open task, which still has its
            // priority at the start of the line.
            next = next_occurrence(task, today);
            task.complete(today);
        } else if from == ListKind::Done && task.is_completed() {
            task.uncomplete();
        }
        let placed = self.relocate(from, index, to, position)?;
        let next = next.map(|next| {
            let list = self.list_mut(from);
            list.file.insert(index, next);
            index
        });
        Ok(Moved {
            index: placed,
            next,
        })
    }

    /// Moves a line to another list without a change to the line. Returns
    /// the index of the line in its new list.
    fn relocate(
        &mut self,
        from: ListKind,
        index: usize,
        to: ListKind,
        position: Position,
    ) -> Result<usize> {
        let task = self.remove(from, index)?;
        let list = self.list_mut(to);
        let placed = place(&mut list.file, task, position);
        list.dirty = true;
        Ok(placed)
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
            let done = self.list_mut(ListKind::Done);
            for task in completed {
                done.file.push(task);
            }
            done.dirty = true;
        }
        count
    }

    fn list_mut(&mut self, kind: ListKind) -> &mut TodoList {
        &mut self.lists[kind.position()]
    }
}

/// Parses the text that a person typed for a task. Returns an error if the
/// text has a line break or has no words, because a blank line is not a
/// task.
fn typed_task(text: &str) -> Result<Task> {
    let task = Task::new(text)?;
    if task.is_blank() {
        return Err(Error::BlankTask);
    }
    Ok(task)
}

/// Puts a task at a position of a file. Returns the index of the task.
fn place(file: &mut TodoFile, task: Task, position: Position) -> usize {
    match position {
        Position::Top => {
            file.insert(0, task);
            0
        }
        Position::Bottom => {
            file.push(task);
            file.len() - 1
        }
    }
}

/// Returns the task on a line. Returns an error for a blank line, because a
/// blank line is not a task.
fn task_mut(list: &mut TodoList, index: usize) -> Result<&mut Task> {
    let kind = list.kind;
    match list.file.get_mut(index) {
        Some(task) if !task.is_blank() => Ok(task),
        _ => Err(no_task(kind, index)),
    }
}

fn no_task(kind: ListKind, index: usize) -> Error {
    Error::NoTask(TaskRef { list: kind, index })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    #[test]
    fn creates_the_lists_and_the_note_folders_once_and_keeps_existing_files() {
        let mut storage = MemoryStorage::with_files(&[("todo.txt", "Keep me\n")]);
        assert_eq!(
            create_vault(&mut storage).unwrap(),
            vec![
                "inbox.txt",
                "done.txt",
                "notes/",
                "journal/",
                "notes/templates/"
            ]
        );
        assert_eq!(storage.read("inbox.txt").unwrap().as_deref(), Some(""));
        assert_eq!(storage.read("done.txt").unwrap().as_deref(), Some(""));
        assert_eq!(
            storage.read("todo.txt").unwrap().as_deref(),
            Some("Keep me\n")
        );
        assert!(create_vault(&mut storage).unwrap().is_empty());
    }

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
    fn each_list_has_its_file() {
        assert_eq!(ListKind::Inbox.file_name(), "inbox.txt");
        assert_eq!(ListKind::Todo.file_name(), "todo.txt");
        assert_eq!(ListKind::Done.file_name(), "done.txt");
    }

    #[test]
    fn list_names_and_task_references_round_trip() {
        // The table of the lists is in the order of the kinds, because the
        // position of a kind is its place in the table.
        for (position, (kind, name, file)) in LISTS.iter().enumerate() {
            assert_eq!(kind.position(), position);
            assert_eq!(ListKind::ALL[position], *kind);
            assert_eq!(kind.name(), *name);
            assert_eq!(kind.file_name(), *file);
            assert_eq!(name.parse(), Ok(*kind));
            assert_eq!(kind.to_string(), *name);
        }
        // A project is a word in a task, not a list.
        let error = "kitchen".parse::<ListKind>().unwrap_err();
        assert!(error.to_string().contains("+kitchen"), "{error}");

        let reference = TaskRef {
            list: ListKind::Todo,
            index: 2,
        };
        assert_eq!(reference.to_string(), "todo:3");
        assert_eq!("todo:3".parse(), Ok(reference));
        for text in ["todo", "todo:", "todo:0", "todo:x", "kitchen:1", ":1", "3"] {
            assert!(text.parse::<TaskRef>().is_err(), "{text}");
        }
    }

    #[test]
    fn the_standard_rules_follow_gtd() {
        let vault = Vault::load(&sample())
            .unwrap()
            .with_rules(Rules::standard());
        let today = d("2026-11-27");
        // The next actions hide the waiting task, the task with no
        // commitment, and the task with a defer date in the future.
        assert_eq!(
            bodies(&vault.next_actions(today)),
            vec![
                "(A) Call Bob @phone due:2026-11-28",
                "Buy milk @errands",
                "Measure the wall +kitchen @home",
                "Order tiles +kitchen @computer due:2026-11-25",
            ]
        );
        // The agenda hides only the task with no commitment.
        let agenda: Vec<String> = vault
            .agenda(today, d("2027-12-31"))
            .iter()
            .map(|(_, entry)| entry.task.to_string())
            .collect();
        assert_eq!(
            agenda,
            vec![
                "Order tiles +kitchen @computer due:2026-11-25",
                "(A) Call Bob @phone due:2026-11-28",
                "Quote from Ann +kitchen @waiting due:2026-11-30",
                "Renew passport t:2026-12-15 due:2027-01-10",
            ]
        );
        // A plain list hides nothing.
        assert_eq!(Rules::standard().list, Hide::default());
    }

    #[test]
    fn a_line_code_stays_the_same_in_every_version() {
        // A listing and a later command can come from two versions of
        // Cairn, so the codes are fixed values.
        assert_eq!(line_code(&Task::parse("Call Bob")), "a5a");
        assert_eq!(
            line_code(&Task::parse("(A) Call Bob @phone due:2026-11-28")),
            "87z"
        );
    }

    #[test]
    fn a_checked_reference_refuses_a_line_that_changed() {
        let mut vault = Vault::load(&sample()).unwrap();
        let todo = ListKind::Todo;
        let first = TaskRef {
            list: todo,
            index: 0,
        };
        let reference: CheckedRef = "todo:1:87z".parse().unwrap();
        assert_eq!(reference.to_string(), "todo:1:87z");
        assert_eq!(vault.check(&reference), Ok(first));

        // A reference without a code has no check.
        let plain: CheckedRef = "todo:1".parse().unwrap();
        assert_eq!(plain.code, None);
        assert_eq!(plain.to_string(), "todo:1");

        // A line past the end and a line with another text fail the check.
        let gone: CheckedRef = "todo:99:87z".parse().unwrap();
        assert!(matches!(vault.check(&gone), Err(Error::LineChanged(_))));
        vault
            .edit(todo, 0, |task| task.set_body("Call Ann @phone"))
            .unwrap();
        assert_eq!(vault.check(&reference), Err(Error::LineChanged(first)));
        assert_eq!(vault.check(&plain), Ok(first));

        for text in ["todo:1:", "kitchen:1:87z", "todo:0:87z"] {
            assert!(text.parse::<CheckedRef>().is_err(), "{text}");
        }
    }

    #[test]
    fn loads_the_three_lists_and_ignores_other_files() {
        let vault = Vault::load(&sample()).unwrap();
        assert_eq!(vault.entries_in(ListKind::Inbox).len(), 2);
        assert_eq!(vault.entries_in(ListKind::Todo).len(), 7);
        assert!(vault.entries_in(ListKind::Done).is_empty());
    }

    #[test]
    fn an_empty_vault_has_the_three_lists_and_saves_nothing() {
        let mut storage = MemoryStorage::new();
        let mut vault = Vault::load(&storage).unwrap();
        for kind in ListKind::ALL {
            assert!(vault.list(kind).file().is_empty(), "{kind}");
        }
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
        vault.complete(ListKind::Todo, 1, d("2026-11-27")).unwrap();
        assert_eq!(vault.projects(), vec!["house", "kitchen"]);
    }

    #[test]
    fn a_project_summary_counts_the_open_tasks_and_the_next_actions() {
        let rules = Rules {
            next: hide(&["waiting"], &[]),
            ..Rules::default()
        };
        let vault = Vault::load(&sample()).unwrap().with_rules(rules);
        let today = d("2026-11-27");
        let summaries = vault.project_summaries(today);
        assert_eq!(
            summaries,
            vec![ProjectSummary {
                name: "kitchen",
                open: 3,
                next: 2,
            }]
        );
        assert_eq!(summaries[0].to_string(), "kitchen  3 open, 2 next");
        assert_eq!(
            bodies(&vault.open_in_project("kitchen")),
            vec![
                "Measure the wall +kitchen @home",
                "Order tiles +kitchen @computer due:2026-11-25",
                "Quote from Ann +kitchen @waiting due:2026-11-30",
            ]
        );
        assert_eq!(vault.open_in(ListKind::Inbox).len(), 2);
        assert!(vault.open_in(ListKind::Done).is_empty());
    }

    #[test]
    fn next_actions_skip_deferred_tasks_and_hidden_contexts() {
        let rules = Rules {
            next: hide(&["waiting", "someday"], &["t"]),
            ..Rules::default()
        };
        let mut vault = Vault::load(&sample()).unwrap().with_rules(rules);
        vault.complete(ListKind::Todo, 2, d("2026-11-27")).unwrap();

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
        // operation that changes the task. The completed task left the
        // todo list.
        assert_eq!(today[0].index, 0);
        assert_eq!(today[1].index, 3);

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
    fn a_repeating_task_moves_the_defer_tags_and_not_the_hide_tags() {
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "File taxes due:2026-04-15 t:2026-04-01 start:2026-04-05 rec:+1y\n",
        )]);
        let next_task = |rules: Rules| {
            let mut vault = Vault::load(&storage).unwrap().with_rules(rules);
            vault.complete(ListKind::Todo, 0, d("2026-04-10")).unwrap();
            vault.list(ListKind::Todo).file().tasks()[0].to_string()
        };

        // The default defer tag is `t`. The settings of a view do not
        // change what moves. With no hide tag, `t` still moves, and the
        // hide tag `start` does not move.
        assert_eq!(
            next_task(Rules::default()),
            "File taxes due:2027-04-15 t:2027-04-01 start:2026-04-05 rec:+1y"
        );
        assert_eq!(
            next_task(Rules {
                next: hide(&[], &["start"]),
                ..Rules::default()
            }),
            "File taxes due:2027-04-15 t:2027-04-01 start:2026-04-05 rec:+1y"
        );
    }

    #[test]
    fn a_day_has_its_due_tasks_and_its_completed_tasks() {
        let mut vault = Vault::load(&sample()).unwrap();
        let today = d("2026-11-27");
        assert_eq!(
            bodies(&vault.due_on(d("2026-11-28"), today)),
            vec!["(A) Call Bob @phone due:2026-11-28"]
        );
        assert!(vault.due_on(d("2026-11-29"), today).is_empty());
        assert!(vault.completed_on(today).is_empty());

        vault.complete(ListKind::Todo, 2, today).unwrap();
        assert_eq!(
            bodies(&vault.completed_on(today)),
            vec!["x 2026-11-27 Buy milk @errands"]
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
            .edit(ListKind::Todo, 4, |task| task.add_word("@waiting"))
            .unwrap();
        vault
            .edit(ListKind::Todo, 6, |task| {
                task.remove_word("@waiting");
                Ok(())
            })
            .unwrap();
        assert!(
            vault
                .edit(ListKind::Todo, 1, |task| task.add_word("@waiting"))
                .is_err()
        );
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
        let bottom = vault
            .add(
                ListKind::Inbox,
                "(B) new at the bottom",
                Some(d("2026-11-27")),
                Position::Bottom,
            )
            .unwrap();
        let top = vault
            .add(
                ListKind::Inbox,
                "2026-01-01 new at the top",
                Some(d("2026-11-27")),
                Position::Top,
            )
            .unwrap();
        // Each call returns the index of the new task at that moment.
        assert_eq!((bottom, top), (2, 0));
        vault
            .add(ListKind::Inbox, "no date", None, Position::Bottom)
            .unwrap();
        assert!(
            vault
                .add(ListKind::Inbox, "   ", None, Position::Bottom)
                .is_err()
        );
        assert!(
            vault
                .add(ListKind::Inbox, "two\nlines", None, Position::Bottom)
                .is_err()
        );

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

        vault.reorder(ListKind::Inbox, 1, 0).unwrap();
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

    /// A storage that accepts a number of writes and fails the later ones.
    struct FailingStorage {
        inner: MemoryStorage,
        writes_left: usize,
    }

    impl Storage for FailingStorage {
        fn list(&self, dir: &str) -> Result<Vec<crate::storage::DirEntry>> {
            self.inner.list(dir)
        }

        fn read(&self, path: &str) -> Result<Option<String>> {
            self.inner.read(path)
        }

        fn write(&mut self, path: &str, contents: &str) -> Result<()> {
            if self.writes_left == 0 {
                return Err(Error::Storage("the disk is full".into()));
            }
            self.writes_left -= 1;
            self.inner.write(path, contents)
        }

        fn remove(&mut self, path: &str) -> Result<()> {
            self.inner.remove(path)
        }

        fn create_dir(&mut self, dir: &str) -> Result<bool> {
            self.inner.create_dir(dir)
        }
    }

    #[test]
    fn a_failed_save_keeps_a_moved_task_in_both_lists() {
        let mut storage = FailingStorage {
            inner: MemoryStorage::with_files(&[
                ("inbox.txt", "idea about tiles\n"),
                ("todo.txt", "x 2026-11-26 Call Bob\n"),
            ]),
            writes_left: 1,
        };
        let mut vault = Vault::load(&storage).unwrap();
        vault
            .move_to(
                ListKind::Inbox,
                0,
                ListKind::Todo,
                Position::Bottom,
                d("2026-11-27"),
            )
            .unwrap();
        assert!(vault.save(&mut storage).is_err());
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "idea about tiles\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "x 2026-11-26 Call Bob\nidea about tiles\n"
        );

        // The second save writes only the list that the first save did not
        // write.
        storage.writes_left = 1;
        assert_eq!(vault.save(&mut storage).unwrap(), 1);
        assert_eq!(storage.read("inbox.txt").unwrap().unwrap(), "");
    }

    #[test]
    fn saving_writes_nothing_when_another_program_changed_a_list() {
        let mut storage = MemoryStorage::with_files(&[
            ("inbox.txt", "idea about tiles\n"),
            ("todo.txt", "Call Bob\n"),
        ]);
        let mut vault = Vault::load(&storage).unwrap();
        storage.write("todo.txt", "Call Bob\nBuy milk\n").unwrap();
        let today = d("2026-11-27");
        vault
            .move_to(ListKind::Inbox, 0, ListKind::Todo, Position::Bottom, today)
            .unwrap();
        assert_eq!(
            vault.save(&mut storage),
            Err(Error::Changed("todo.txt".to_string()))
        );
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "idea about tiles\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "Call Bob\nBuy milk\n"
        );

        // A change to a list that the save does not write is no conflict.
        let mut vault = Vault::load(&storage).unwrap();
        storage.write("done.txt", "x 2026-11-26 Old\n").unwrap();
        vault
            .move_to(ListKind::Inbox, 0, ListKind::Todo, Position::Bottom, today)
            .unwrap();
        assert_eq!(vault.save(&mut storage), Ok(2));
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "Call Bob\nBuy milk\nidea about tiles\n"
        );
    }

    #[test]
    fn a_failed_save_keeps_an_archived_task_in_both_lists() {
        let mut storage = FailingStorage {
            inner: MemoryStorage::with_files(&[("todo.txt", "x 2026-11-26 Call Bob\nBuy milk\n")]),
            writes_left: 1,
        };
        let mut vault = Vault::load(&storage).unwrap();
        assert_eq!(vault.archive(), 1);
        assert!(vault.save(&mut storage).is_err());
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-26 Call Bob\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "x 2026-11-26 Call Bob\nBuy milk\n"
        );
    }

    #[test]
    fn completing_moves_the_task_to_the_archive_and_leaves_the_next_one_in_its_place() {
        let mut storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "first\n(A) Water plants due:2026-11-27 rec:1w\nlast\n",
        )]);
        let mut vault = Vault::load(&storage).unwrap();
        let today = d("2026-11-27");
        // The call returns the line of the task in the archive, and the line
        // of the next task. A task that does not repeat has no next task.
        assert_eq!(
            vault.complete(ListKind::Todo, 1, today),
            Ok(Moved {
                index: 0,
                next: Some(1)
            })
        );
        assert_eq!(
            vault.complete(ListKind::Todo, 0, today),
            Ok(Moved {
                index: 1,
                next: None
            })
        );
        assert_eq!(
            vault.complete(ListKind::Done, 0, today),
            Err(Error::AlreadyCompleted)
        );
        vault.save(&mut storage).unwrap();
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "(A) Water plants due:2026-12-04 rec:1w\nlast\n"
        );
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 Water plants due:2026-11-27 rec:1w pri:A\nx 2026-11-27 first\n"
        );
    }

    #[test]
    fn a_move_to_the_archive_completes_and_a_move_out_reopens() {
        let mut storage = MemoryStorage::with_files(&[
            ("inbox.txt", "(B) Call Ann\n"),
            ("todo.txt", "Water plants due:2026-11-27 rec:1w\nlast\n"),
            ("done.txt", "x 2026-11-20 Old task pri:C\n"),
        ]);
        let mut vault = Vault::load(&storage).unwrap();
        let today = d("2026-11-27");
        let (inbox, todo, done) = (ListKind::Inbox, ListKind::Todo, ListKind::Done);
        // An open task that moves to the archive is completed.
        assert_eq!(
            vault.move_to(inbox, 0, done, Position::Bottom, today),
            Ok(Moved {
                index: 1,
                next: None
            })
        );
        // A repeating task leaves its next task on its line.
        assert_eq!(
            vault.move_to(todo, 0, done, Position::Top, today),
            Ok(Moved {
                index: 0,
                next: Some(0)
            })
        );
        // A task that leaves the archive is open again, with its priority.
        assert_eq!(
            vault.move_to(done, 1, inbox, Position::Bottom, today),
            Ok(Moved {
                index: 0,
                next: None
            })
        );
        vault.save(&mut storage).unwrap();
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "(C) Old task\n"
        );
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "Water plants due:2026-12-04 rec:1w\nlast\n"
        );
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 Water plants due:2026-11-27 rec:1w\nx 2026-11-27 Call Ann pri:B\n"
        );
    }

    #[test]
    fn blank_lines_and_missing_lines_are_not_tasks() {
        let mut vault = Vault::load(&sample()).unwrap();
        assert!(vault.complete(ListKind::Todo, 1, d("2026-11-27")).is_err());
        assert!(vault.complete(ListKind::Todo, 99, d("2026-11-27")).is_err());
        assert!(vault.remove(ListKind::Todo, 1).is_err());
        assert!(vault.reorder(ListKind::Todo, 0, 99).is_err());
    }

    #[test]
    fn replacing_a_task_sets_the_whole_line_and_keeps_the_position() {
        let mut vault = Vault::load(&sample()).unwrap();
        let todo = ListKind::Todo;
        vault
            .replace(todo, 0, "(B) 2026-11-01 Call Ann @phone")
            .unwrap();
        assert_eq!(
            vault.list(todo).file().tasks()[0].to_string(),
            "(B) 2026-11-01 Call Ann @phone"
        );

        // Text that is not a task changes nothing, and so does a line that
        // is not a task.
        assert!(vault.replace(todo, 0, "   ").is_err());
        assert!(vault.replace(todo, 0, "two\nlines").is_err());
        assert!(vault.replace(todo, 1, "on a blank line").is_err());
        assert!(vault.replace(todo, 99, "past the end").is_err());
        assert_eq!(
            vault.list(todo).file().tasks()[0].to_string(),
            "(B) 2026-11-01 Call Ann @phone"
        );
        assert_eq!(vault.list(todo).file().tasks()[1].to_string(), "");
    }

    #[test]
    fn reopening_an_open_task_is_an_error_and_changes_nothing() {
        let mut vault = Vault::load(&sample()).unwrap();
        let todo = ListKind::Todo;
        assert_eq!(vault.uncomplete(todo, 0), Err(Error::NotCompleted));
        assert!(!vault.list(todo).is_dirty());
    }

    #[test]
    fn reopening_moves_a_task_out_of_the_archive_and_keeps_another_in_place() {
        let mut vault = Vault::load(&sample()).unwrap();
        let (todo, done) = (ListKind::Todo, ListKind::Done);
        // A task that a person completed in the todo list stays on its line.
        vault.replace(todo, 2, "x 2026-11-26 Buy milk").unwrap();
        assert_eq!(
            vault.uncomplete(todo, 2),
            Ok(TaskRef {
                list: todo,
                index: 2
            })
        );
        assert_eq!(vault.list(todo).file().tasks()[2].to_string(), "Buy milk");

        // A task of the archive goes to the end of the todo list.
        vault.complete(todo, 0, d("2026-11-27")).unwrap();
        assert_eq!(
            vault.uncomplete(done, 0),
            Ok(TaskRef {
                list: todo,
                index: 7
            })
        );
        assert_eq!(
            vault.list(todo).file().tasks()[7].to_string(),
            "(A) Call Bob @phone due:2026-11-28"
        );
        assert!(vault.list(done).file().is_empty());
    }

    #[test]
    fn a_failed_edit_changes_nothing() {
        let mut vault = Vault::load(&sample()).unwrap();
        let result = vault.edit(ListKind::Todo, 0, |task| {
            task.set_body("changed")?;
            task.set_priority(Some('?'))
        });
        assert!(result.is_err());
        let list = vault.list(ListKind::Todo);
        assert_eq!(
            list.file().tasks()[0].to_string(),
            "(A) Call Bob @phone due:2026-11-28"
        );
        assert!(!list.is_dirty());

        vault
            .edit(ListKind::Todo, 0, |task| task.set_priority(Some('B')))
            .unwrap();
        let list = vault.list(ListKind::Todo);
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
        let today = d("2026-11-27");
        let (inbox, todo) = (ListKind::Inbox, ListKind::Todo);
        let top = vault.move_to(inbox, 0, todo, Position::Top, today).unwrap();
        let bottom = vault
            .move_to(inbox, 0, todo, Position::Bottom, today)
            .unwrap();
        // Each call returns the index of the task in the todo list.
        assert_eq!((top.index, bottom.index), (0, 2));
        assert!(
            vault
                .move_to(inbox, 0, todo, Position::Bottom, today)
                .is_err()
        );
        assert!(
            vault
                .move_to(todo, 0, todo, Position::Bottom, today)
                .is_err()
        );
        vault.save(&mut storage).unwrap();

        assert_eq!(storage.read("inbox.txt").unwrap().unwrap(), "");
        assert_eq!(
            storage.read("todo.txt").unwrap().unwrap(),
            "idea about tiles\nCall Bob\nread that article\n"
        );
    }

    #[test]
    fn archiving_moves_completed_tasks_to_done_in_order() {
        // Another program, or a person in an editor, completed these tasks
        // on their lines.
        let mut storage = MemoryStorage::with_files(&[
            (
                "inbox.txt",
                "idea about tiles\nx 2026-11-27 read that article\n",
            ),
            (
                "todo.txt",
                "x 2026-11-26 Call Bob @phone due:2026-11-28 pri:A\n\
                 \n\
                 Buy milk @errands\n\
                 x 2026-11-27 Order tiles +kitchen @computer due:2026-11-25\n",
            ),
        ]);
        let mut vault = Vault::load(&storage).unwrap();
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
            "\nBuy milk @errands\n"
        );
    }
}
