//! The state of the full-screen interface: the tab, the rows of its list,
//! the selected row, and the line that a person types. This module does not
//! draw and does not read keys, so tests can drive it without a terminal.

use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX};
use cairn_core::{
    Date, Entry, Filter, ListKind, Note, NoteIndex, Position, Rules, Show, Storage, Task, Vault,
};
use tui_input::Input;

use crate::app::{task_ref, CliResult};
use crate::task::{add_word, remove_word};

/// The character before a tag of a note in the details pane.
const NOTE_TAG_MARK: char = '#';

/// The number of days after today that the Agenda tab shows.
const AGENDA_DAYS: i64 = 30;
/// The number of lines of a note that the details pane shows.
const PREVIEW_LINES: usize = 12;
/// The line that starts and ends the front matter of a note.
const FENCE: &str = "---";
/// The text before a row that is below a title in the review.
const REVIEW_INDENT: &str = "  ";
/// The message when an action needs a task and the selected row is not one.
const NEEDS_TASK: &str = "select a task first";
/// The message after the file watcher reported a change.
const RELOADED_AFTER_CHANGE: &str = "another program changed the vault. Reloaded.";
/// The message when a file of the vault is not as the interface read it.
const CHANGED_ON_DISK: &str =
    "another program changed the vault. The lists are reloaded. Do the action again.";

/// The question that the input line answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    /// The text of a new task for the inbox.
    Add,
    /// The new text of the selected task.
    Edit,
    /// Words to add to the selected task.
    Tag,
    /// Words to remove from the selected task.
    Untag,
    /// The words that the rows of every tab must match.
    Filter,
}

impl Prompt {
    /// The text before the input line.
    pub fn label(self) -> &'static str {
        match self {
            Prompt::Add => "add to inbox",
            Prompt::Edit => "edit",
            Prompt::Tag => "tag",
            Prompt::Untag => "untag",
            Prompt::Filter => "filter",
        }
    }
}

/// The thing that the keys act on.
#[derive(Debug, Clone)]
pub enum Mode {
    /// The keys move the selection and start the actions.
    Normal,
    /// The keys go to the input line.
    Input { prompt: Prompt, input: Input },
    /// The interface waits for a yes or a no before it deletes a task.
    ConfirmDelete(ListKind, usize),
}

/// One tab of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Inbox,
    Next,
    All,
    Agenda,
    Projects,
    Notes,
    Review,
}

impl Tab {
    /// The tabs from left to right.
    pub const ALL: [Tab; 7] = [
        Tab::Inbox,
        Tab::Next,
        Tab::All,
        Tab::Agenda,
        Tab::Projects,
        Tab::Notes,
        Tab::Review,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Inbox => "Inbox",
            Tab::Next => "Next",
            Tab::All => "All",
            Tab::Agenda => "Agenda",
            Tab::Projects => "Projects",
            Tab::Notes => "Notes",
            Tab::Review => "Review",
        }
    }

    /// Returns the position of the tab, from 0 at the left.
    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }
}

/// The thing that a row of the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A task at a line of a list.
    Task(ListKind, usize),
    /// A project, by its name.
    Project(String),
    /// A note, by its position in the note index.
    Note(usize),
    /// A title or a count in the review. No action works on it.
    Heading,
}

/// One row of the list of a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The line that the list shows.
    pub text: String,
    pub kind: RowKind,
}

pub struct App {
    vault: Vault,
    notes: NoteIndex,
    today: Date,
    tab: Tab,
    /// The selected row of each tab, so a tab keeps its place.
    selected: [usize; Tab::ALL.len()],
    rows: Vec<Row>,
    mode: Mode,
    /// The words that the rows must match. An empty value shows every row.
    filter: String,
    /// A message for the status line, about the last action.
    pub message: String,
    pub quit: bool,
}

impl App {
    /// Reads the vault and opens the interface on the Next tab.
    pub fn load<S: Storage + ?Sized>(storage: &S, rules: Rules, today: Date) -> CliResult<App> {
        let mut app = App {
            vault: Vault::load(storage)?.with_rules(rules),
            notes: NoteIndex::load(storage)?,
            today,
            tab: Tab::Next,
            selected: [0; Tab::ALL.len()],
            rows: Vec::new(),
            mode: Mode::Normal,
            filter: String::new(),
            message: String::new(),
            quit: false,
        };
        app.refresh();
        Ok(app)
    }

    /// Reads the vault again, for changes that another program made.
    pub fn reload<S: Storage + ?Sized>(&mut self, storage: &S) -> CliResult<()> {
        let rules = self.vault.rules().clone();
        self.vault = Vault::load(storage)?.with_rules(rules);
        self.notes = NoteIndex::load(storage)?;
        self.refresh();
        self.message = "reloaded".to_string();
        Ok(())
    }

    /// Reads the parts of the vault that another program changed, after a
    /// report from the file watcher. `lists` is true for a change of a todo
    /// file, and `notes` is true for a change of a note. Says nothing if the
    /// lists on disk are the lists in memory, which is the case after a
    /// write of the interface itself.
    pub fn reload_changed<S: Storage + ?Sized>(
        &mut self,
        storage: &S,
        lists: bool,
        notes: bool,
    ) -> CliResult<()> {
        let mut changed = false;
        if lists {
            let on_disk = Vault::load(storage)?.with_rules(self.vault.rules().clone());
            if on_disk != self.vault {
                self.vault = on_disk;
                changed = true;
            }
        }
        if notes {
            self.notes = NoteIndex::load(storage)?;
            changed = true;
        }
        if changed {
            self.refresh();
            self.message = RELOADED_AFTER_CHANGE.to_string();
        }
        Ok(())
    }

    /// Sets the date of today. The interface stays open, so the date can
    /// change while it runs.
    pub fn set_today(&mut self, today: Date) {
        if today != self.today {
            self.today = today;
            self.refresh();
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    /// Returns the words that the rows must match.
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Returns the position of the selected row. The value is 0 for an
    /// empty list.
    pub fn selected(&self) -> usize {
        self.selected[self.tab.index()]
    }

    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.selected())
    }

    /// Returns the list and the line of the selected task. Returns `None`
    /// if the selected row is not a task.
    pub fn current_task(&self) -> Option<(ListKind, usize)> {
        match self.current()?.kind {
            RowKind::Task(kind, index) => Some((kind, index)),
            _ => None,
        }
    }

    /// Returns the text of the selected task for the pomodoro timer: the
    /// body, without the priority and the dates at the start of the line.
    pub fn current_task_text(&self) -> Option<String> {
        let (kind, index) = self.current_task()?;
        let task = self.vault.list(&kind).file().get(index)?;
        Some(task.body().trim().to_string())
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.message.clear();
        self.refresh();
    }

    /// Moves to the tab at the right, and from the last tab to the first.
    pub fn next_tab(&mut self) {
        let next = (self.tab.index() + 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    /// Moves to the tab at the left, and from the first tab to the last.
    pub fn previous_tab(&mut self) {
        let previous = (self.tab.index() + Tab::ALL.len() - 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[previous]);
    }

    /// Selects a row. A position after the last row selects the last row.
    pub fn select(&mut self, index: usize) {
        let last = self.rows.len().saturating_sub(1);
        self.selected[self.tab.index()] = index.min(last);
    }

    /// Moves the selection down by `delta` rows, or up for a negative
    /// number. The selection stops at the first row and at the last row.
    pub fn move_by(&mut self, delta: isize) {
        let target = self.selected().saturating_add_signed(delta);
        self.select(target);
    }

    pub fn select_first(&mut self) {
        self.select(0);
    }

    pub fn select_last(&mut self) {
        self.select(usize::MAX);
    }

    /// Opens the input line for a question. The questions about a task need
    /// a selected task.
    pub fn ask(&mut self, prompt: Prompt) {
        let text = match prompt {
            Prompt::Add | Prompt::Tag | Prompt::Untag => String::new(),
            Prompt::Filter => self.filter.clone(),
            // A person changes the line as it is in the file.
            Prompt::Edit => match self.current_task() {
                Some((kind, index)) => match self.vault.list(&kind).file().get(index) {
                    Some(task) => task.to_string(),
                    None => String::new(),
                },
                None => String::new(),
            },
        };
        let needs_task = matches!(prompt, Prompt::Edit | Prompt::Tag | Prompt::Untag);
        if needs_task && self.current_task().is_none() {
            self.message = NEEDS_TASK.to_string();
            return;
        }
        self.message.clear();
        self.mode = Mode::Input {
            prompt,
            input: Input::new(text),
        };
    }

    /// Returns the input line while it is open.
    pub fn input_mut(&mut self) -> Option<&mut Input> {
        match &mut self.mode {
            Mode::Input { input, .. } => Some(input),
            _ => None,
        }
    }

    /// Closes the input line or the question without an action.
    pub fn cancel(&mut self) {
        self.mode = Mode::Normal;
        self.message.clear();
    }

    /// Closes the input line and does the action with its text. An empty
    /// line does nothing, except that an empty filter shows every row.
    pub fn submit<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Mode::Input { prompt, input } = std::mem::replace(&mut self.mode, Mode::Normal) else {
            return Ok(());
        };
        let text = input.value().trim().to_string();
        if prompt == Prompt::Filter {
            self.filter = text;
            self.refresh();
            return Ok(());
        }
        if text.is_empty() {
            return Ok(());
        }
        let today = self.today;
        match prompt {
            Prompt::Add => {
                let kind = ListKind::Inbox;
                self.change(storage, |vault| {
                    vault.add(&kind, &text, Some(today), Position::Bottom)?;
                    let index = vault.list(&kind).file().len().saturating_sub(1);
                    Ok(format!("added {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Edit => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(());
                };
                self.change(storage, |vault| {
                    let replacement = Task::new(&text)?;
                    if replacement.is_blank() {
                        return Err(cairn_core::Error::Invalid("a task needs some text".into()));
                    }
                    vault.edit(&kind, index, |task| {
                        *task = replacement;
                        Ok(())
                    })?;
                    Ok(format!("edited {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Tag | Prompt::Untag => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(());
                };
                let word: fn(&mut Task, &str) -> cairn_core::Result<()> = if prompt == Prompt::Tag {
                    add_word
                } else {
                    remove_word
                };
                self.change(storage, |vault| {
                    vault.edit(&kind, index, |task| {
                        text.split_whitespace()
                            .try_for_each(|item| word(task, item))
                    })?;
                    Ok(format!("changed {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Filter => {}
        }
        Ok(())
    }

    /// Removes the filter. Returns false if no filter was set.
    pub fn clear_filter(&mut self) -> bool {
        if self.filter.is_empty() {
            return false;
        }
        self.filter.clear();
        self.message.clear();
        self.refresh();
        true
    }

    /// Completes the selected task and writes the change.
    pub fn complete<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        let today = self.today;
        self.change(storage, |vault| {
            vault.complete(&kind, index, today)?;
            Ok(format!("completed {}", task_ref(&kind, index)))
        })?;
        Ok(())
    }

    /// Asks for a yes or a no before the selected task is deleted.
    pub fn ask_delete(&mut self) {
        match self.current_task() {
            Some((kind, index)) => {
                self.message.clear();
                self.mode = Mode::ConfirmDelete(kind, index);
            }
            None => self.message = NEEDS_TASK.to_string(),
        }
    }

    /// Deletes the task that [`App::ask_delete`] asked about.
    pub fn confirm_delete<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Mode::ConfirmDelete(kind, index) = std::mem::replace(&mut self.mode, Mode::Normal)
        else {
            return Ok(());
        };
        self.change(storage, |vault| {
            let removed = vault.remove(&kind, index)?;
            Ok(format!("deleted  {}", removed.body().trim()))
        })?;
        Ok(())
    }

    /// Moves the selected task in its file to the place of the row above
    /// it, for -1, or of the row below it, for 1. The selection follows the
    /// task.
    pub fn move_task<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        delta: isize,
    ) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        // These tabs do not show the tasks in the order of the file, so a
        // move by one row has no clear meaning.
        if matches!(self.tab, Tab::Agenda | Tab::Review) {
            self.message = "this tab is not in the order of the file".to_string();
            return Ok(());
        }
        let neighbour = self
            .selected()
            .checked_add_signed(delta)
            .and_then(|position| self.rows.get(position));
        let Some(Row {
            kind: RowKind::Task(other_kind, other),
            ..
        }) = neighbour
        else {
            // The task is at the end of the list.
            return Ok(());
        };
        let (other_kind, other) = (*other_kind, *other);
        if other_kind != kind {
            self.message =
                "the next row is in another list. Use m to move an inbox task.".to_string();
            return Ok(());
        }
        let moved = self.change(storage, |vault| {
            vault.reorder(&kind, index, other)?;
            Ok(format!("moved to {}", task_ref(&kind, other)))
        })?;
        if moved {
            self.select_task(&kind, other);
        }
        Ok(())
    }

    /// Moves the selected task from the inbox to the end of the todo list.
    pub fn move_to_todo<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        if kind != ListKind::Inbox {
            self.message = "only an inbox task moves to the todo list".to_string();
            return Ok(());
        }
        self.change(storage, |vault| {
            let to = ListKind::Todo;
            vault.move_to(&kind, index, &to, Position::Bottom)?;
            let placed = vault.list(&to).file().len().saturating_sub(1);
            Ok(format!("moved to {}", task_ref(&to, placed)))
        })?;
        Ok(())
    }

    /// Applies a change to the lists and writes it. `edit` returns the
    /// message for the status line. Returns true if the change was written.
    ///
    /// The interface holds the lists in memory, and another program can
    /// change a file in the meantime. A write of the lists in memory would
    /// then remove the lines of the other program. So this function reads
    /// the files first, and it does not write if they differ from the lists
    /// in memory.
    fn change<S, F>(&mut self, storage: &mut S, edit: F) -> CliResult<bool>
    where
        S: Storage + ?Sized,
        F: FnOnce(&mut Vault) -> cairn_core::Result<String>,
    {
        let on_disk = Vault::load(storage)?.with_rules(self.vault.rules().clone());
        if on_disk != self.vault {
            self.vault = on_disk;
            self.refresh();
            self.message = CHANGED_ON_DISK.to_string();
            return Ok(false);
        }
        // Keep the lists in memory as they are if the change fails.
        let mut changed = self.vault.clone();
        match edit(&mut changed) {
            Ok(message) => {
                changed.save(storage)?;
                self.vault = changed;
                self.message = message;
                self.refresh();
                Ok(true)
            }
            Err(error) => {
                self.message = error.to_string();
                Ok(false)
            }
        }
    }

    /// Selects the row of a task, if the tab shows the task.
    fn select_task(&mut self, kind: &ListKind, index: usize) {
        let wanted = RowKind::Task(*kind, index);
        if let Some(position) = self.rows.iter().position(|row| row.kind == wanted) {
            self.select(position);
        }
    }

    /// Returns true if a row matches the filter. A task matches as it does
    /// for `cairn task list`. Another row matches if its line contains
    /// every word of the filter.
    fn matches_filter(&self, filter: &Filter, row: &Row) -> bool {
        if let RowKind::Task(kind, index) = &row.kind {
            if let Some(task) = self.vault.list(kind).file().get(*index) {
                let entry = Entry {
                    list: kind,
                    index: *index,
                    task,
                };
                return filter.matches(&entry, &self.vault.rules().tags);
            }
        }
        // The titles of the review stay, so that the rows keep their place.
        if row.kind == RowKind::Heading {
            return true;
        }
        let line = row.text.to_lowercase();
        self.filter
            .split_whitespace()
            .all(|word| line.contains(&word.to_lowercase()))
    }

    /// Returns the lines of the details pane for the selected row.
    pub fn detail(&self) -> Vec<String> {
        match self.current().map(|row| &row.kind) {
            Some(RowKind::Task(kind, index)) => match self.vault.list(kind).file().get(*index) {
                Some(task) => self.task_detail(kind, *index, task),
                None => Vec::new(),
            },
            Some(RowKind::Project(name)) => self.project_detail(name),
            Some(RowKind::Note(index)) => match self.notes.notes().get(*index) {
                Some(note) => self.note_detail(note),
                None => Vec::new(),
            },
            Some(RowKind::Heading) => Vec::new(),
            None => vec!["Nothing here.".to_string()],
        }
    }

    /// Builds the rows of the tab again and keeps the selection in range.
    fn refresh(&mut self) {
        let mut rows = match self.tab {
            Tab::Inbox => task_rows(&self.vault.entries_in(&ListKind::Inbox)),
            Tab::Next => task_rows(&self.vault.next_actions(self.today)),
            Tab::All => {
                let open: Vec<Entry<'_>> = self
                    .vault
                    .entries()
                    .into_iter()
                    .filter(|entry| *entry.list != ListKind::Done)
                    .filter(|entry| !entry.task.is_completed())
                    .collect();
                task_rows(&open)
            }
            Tab::Agenda => self.agenda_rows(),
            Tab::Review => self.review_rows(),
            Tab::Projects => self.project_rows(),
            Tab::Notes => self
                .notes
                .notes()
                .iter()
                .enumerate()
                .map(|(index, note)| Row {
                    text: format!("{}  {}", note.id, note.title),
                    kind: RowKind::Note(index),
                })
                .collect(),
        };
        if !self.filter.is_empty() {
            let mut filter = Filter::from_query(&self.filter);
            // The tab decides if it shows completed tasks. The filter only
            // selects by the words.
            filter.show = Show::All;
            rows.retain(|row| self.matches_filter(&filter, row));
        }
        self.rows = rows;
        let selected = self.selected();
        self.select(selected);
    }

    /// Returns the rows of the weekly review: a title with a count for each
    /// group, and the tasks or the projects of the group below it.
    fn review_rows(&self) -> Vec<Row> {
        let Some(review) = self.vault.review(self.today) else {
            return Vec::new();
        };
        let heading = |text: String| Row {
            text,
            kind: RowKind::Heading,
        };
        let mut rows = vec![heading(format!("Inbox: {} to process", review.inbox))];
        for section in &review.sections {
            rows.push(heading(format!(
                "{}: {}",
                section.kind.title(),
                section.entries.len()
            )));
            rows.extend(task_rows(&section.entries).into_iter().map(indented));
        }
        rows.push(heading(format!(
            "Projects with no next action: {}",
            review.stalled_projects.len()
        )));
        for name in &review.stalled_projects {
            rows.push(indented(Row {
                text: format!("{PROJECT_PREFIX}{name}"),
                kind: RowKind::Project((*name).to_string()),
            }));
        }
        rows.push(heading(format!(
            "Completed and not archived: {}",
            review.unarchived
        )));
        rows
    }

    fn agenda_rows(&self) -> Vec<Row> {
        let Some(until) = self.today.add_days(AGENDA_DAYS) else {
            return Vec::new();
        };
        self.vault
            .agenda(self.today, until)
            .into_iter()
            .map(|(date, entry)| Row {
                text: format!(
                    "{date}  {}  {}",
                    relative_day(self.today.days_until(date)),
                    entry.task.body()
                ),
                kind: RowKind::Task(*entry.list, entry.index),
            })
            .collect()
    }

    fn project_rows(&self) -> Vec<Row> {
        let next = self.vault.next_actions(self.today);
        self.vault
            .projects()
            .into_iter()
            .map(|name| {
                let open = self.project_tasks(name).len();
                let ready = next
                    .iter()
                    .filter(|entry| entry.task.has_project(name))
                    .count();
                Row {
                    text: format!("{PROJECT_PREFIX}{name}  {open} open, {ready} next"),
                    kind: RowKind::Project(name.to_string()),
                }
            })
            .collect()
    }

    /// Returns the open tasks in the todo list that have the word `+name`.
    fn project_tasks(&self, name: &str) -> Vec<Entry<'_>> {
        self.vault
            .entries_in(&ListKind::Todo)
            .into_iter()
            .filter(|entry| !entry.task.is_completed() && entry.task.has_project(name))
            .collect()
    }

    fn task_detail(&self, kind: &ListKind, index: usize, task: &Task) -> Vec<String> {
        let keys = &self.vault.rules().tags;
        let mut lines = vec![task.body().trim().to_string(), String::new()];
        let mut field = |label: &str, value: String| {
            if !value.is_empty() {
                lines.push(format!("{label:<9} {value}"));
            }
        };
        field("list", task_ref(kind, index));
        if let Some(priority) = task.priority(keys) {
            field("priority", priority.to_string());
        }
        field("projects", prefixed(&task.projects(), PROJECT_PREFIX));
        field("contexts", prefixed(&task.contexts(), CONTEXT_PREFIX));
        if let Some(due) = task.due(keys) {
            let days = relative_day(self.today.days_until(due));
            field("due", format!("{due} ({days})"));
        }
        if let Some(created) = task.creation_date() {
            field("created", created.to_string());
        }
        let tags: Vec<String> = task
            .tags()
            .iter()
            .map(|(key, value)| format!("{key}:{value}"))
            .collect();
        field("tags", tags.join(" "));
        if let Some(note) = task.note_id(keys).and_then(|id| self.notes.resolve(id)) {
            field("note", format!("{}  {}", note.id, note.title));
        }
        lines
    }

    fn project_detail(&self, name: &str) -> Vec<String> {
        let mut lines = vec![format!("{PROJECT_PREFIX}{name}"), String::new()];
        for entry in self.project_tasks(name) {
            lines.push(format!(
                "{}  {}",
                task_ref(entry.list, entry.index),
                entry.task.body().trim()
            ));
        }
        lines
    }

    fn note_detail(&self, note: &Note) -> Vec<String> {
        let mut lines = vec![note.title.clone()];
        if let Some(kind) = &note.kind {
            lines.push(format!("type  {kind}"));
        }
        if !note.tags.is_empty() {
            let tags: Vec<String> = note
                .tags
                .iter()
                .map(|tag| format!("{NOTE_TAG_MARK}{tag}"))
                .collect();
            lines.push(tags.join(" "));
        }
        lines.push(String::new());
        lines.extend(
            body_lines(&note.text)
                .take(PREVIEW_LINES)
                .map(str::to_string),
        );
        lines.push(String::new());
        if !note.links.is_empty() {
            lines.push(format!("Links to ({})", note.links.len()));
            for link in &note.links {
                let title = self.notes.resolve(link).map_or_else(
                    || format!("{link} (no such note)"),
                    |target| target.title.clone(),
                );
                lines.push(format!("  {title}"));
            }
        }
        let backlinks = self.notes.backlinks(note);
        if !backlinks.is_empty() {
            lines.push(format!("Linked from ({})", backlinks.len()));
            for other in backlinks {
                lines.push(format!("  {}", other.title));
            }
        }
        lines
    }
}

/// Returns a row with its line moved to the right, for a row below a title.
fn indented(row: Row) -> Row {
    Row {
        text: format!("{REVIEW_INDENT}{}", row.text),
        kind: row.kind,
    }
}

/// Returns one row for each task, with its reference and its text.
fn task_rows(entries: &[Entry<'_>]) -> Vec<Row> {
    entries
        .iter()
        .map(|entry| Row {
            text: format!("{}  {}", task_ref(entry.list, entry.index), entry.task),
            kind: RowKind::Task(*entry.list, entry.index),
        })
        .collect()
}

/// Returns the names with a prefix before each one, as in `+kitchen +house`.
fn prefixed(names: &[&str], prefix: char) -> String {
    let words: Vec<String> = names.iter().map(|name| format!("{prefix}{name}")).collect();
    words.join(" ")
}

/// Returns a number of days from today in words.
fn relative_day(days: i64) -> String {
    match days {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        -1 => "yesterday".to_string(),
        days if days > 0 => format!("in {days} days"),
        days => format!("{} days ago", -days),
    }
}

/// Returns the lines of a note after its front matter, without the blank
/// lines at the start.
fn body_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut lines = text.lines().peekable();
    if lines.peek().is_some_and(|line| line.trim_end() == FENCE) {
        lines.next();
        // Skip to the line after the fence that ends the front matter.
        for line in lines.by_ref() {
            if line.trim_end() == FENCE {
                break;
            }
        }
    }
    lines.skip_while(|line| line.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::MemoryStorage;

    fn today() -> Date {
        Date::new(2026, 11, 27).unwrap()
    }

    fn storage() -> MemoryStorage {
        MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\nAnother idea\n"),
            (
                "todo.txt",
                "(A) Call Bob @phone due:2026-11-28\n\
                 Order tiles +kitchen note:202611271030\n\
                 Quote from Ann +kitchen @waiting due:2026-11-20\n\
                 Renew passport +travel t:2026-12-15\n",
            ),
            (
                "notes/202611271030-tile-choices.md",
                "---\nid: \"202611271030\"\ntitle: Tile choices\ntype: permanent\ntags: [kitchen]\n---\n\nWhite or grey.\nSee [[Grout]] and [[missing]].\n",
            ),
            ("notes/grout.md", "# Grout\n\nBack to [[Tile choices]].\n"),
        ])
    }

    fn app() -> App {
        App::load(&storage(), Config::default().rules(), today()).unwrap()
    }

    fn texts(app: &App) -> Vec<&str> {
        app.rows().iter().map(|row| row.text.as_str()).collect()
    }

    #[test]
    fn opens_on_the_next_actions() {
        let app = app();
        assert_eq!(app.tab(), Tab::Next);
        assert_eq!(
            texts(&app),
            vec![
                "todo:1  (A) Call Bob @phone due:2026-11-28",
                "todo:2  Order tiles +kitchen note:202611271030",
            ]
        );
    }

    #[test]
    fn each_tab_has_its_rows() {
        let mut app = app();
        app.set_tab(Tab::Inbox);
        assert_eq!(
            texts(&app),
            vec!["inbox:1  An idea", "inbox:2  Another idea"]
        );
        app.set_tab(Tab::All);
        assert_eq!(app.rows().len(), 6);
        app.set_tab(Tab::Agenda);
        assert_eq!(
            texts(&app),
            vec![
                "2026-11-20  7 days ago  Quote from Ann +kitchen @waiting due:2026-11-20",
                "2026-11-28  tomorrow  Call Bob @phone due:2026-11-28",
            ]
        );
        app.set_tab(Tab::Projects);
        assert_eq!(
            texts(&app),
            vec!["+kitchen  2 open, 1 next", "+travel  1 open, 0 next"]
        );
        app.set_tab(Tab::Notes);
        assert_eq!(
            texts(&app),
            vec!["202611271030  Tile choices", "grout  Grout"]
        );
    }

    #[test]
    fn the_selection_stays_in_the_list_and_each_tab_keeps_its_place() {
        let mut app = app();
        app.move_by(-1);
        assert_eq!(app.selected(), 0);
        app.move_by(1);
        assert_eq!(app.selected(), 1);
        app.move_by(5);
        assert_eq!(app.selected(), 1);
        app.select_first();
        assert_eq!(app.selected(), 0);
        app.select_last();
        assert_eq!(app.selected(), 1);

        app.next_tab();
        assert_eq!(app.tab(), Tab::All);
        assert_eq!(app.selected(), 0);
        app.select(4);
        app.previous_tab();
        assert_eq!(app.tab(), Tab::Next);
        assert_eq!(app.selected(), 1);
        app.set_tab(Tab::All);
        assert_eq!(app.selected(), 4);

        // The tabs wrap at both ends.
        app.set_tab(Tab::Inbox);
        app.previous_tab();
        assert_eq!(app.tab(), Tab::Review);
        app.next_tab();
        assert_eq!(app.tab(), Tab::Inbox);
    }

    #[test]
    fn completing_a_task_writes_the_file_and_updates_the_list() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:1");
        assert_eq!(
            texts(&app),
            vec!["todo:2  Order tiles +kitchen note:202611271030"]
        );
        let text = storage.read("todo.txt").unwrap().unwrap();
        assert!(
            text.starts_with("x 2026-11-27 Call Bob @phone due:2026-11-28 pri:A\n"),
            "{text}"
        );

        // A row that is not a task changes nothing.
        app.set_tab(Tab::Notes);
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);
        assert_eq!(storage.read("todo.txt").unwrap().unwrap(), text);
    }

    /// Opens the input line for a question, types a text, and presses
    /// Enter.
    fn answer(app: &mut App, storage: &mut MemoryStorage, prompt: Prompt, text: &str) {
        app.ask(prompt);
        *app.input_mut().expect("the input line is open") = Input::new(text.to_string());
        app.submit(storage).unwrap();
    }

    fn todo(storage: &MemoryStorage) -> String {
        storage.read("todo.txt").unwrap().unwrap()
    }

    #[test]
    fn adds_a_task_to_the_inbox() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        answer(&mut app, &mut storage, Prompt::Add, "Buy grout +kitchen");
        assert_eq!(app.message, "added inbox:3");
        assert!(matches!(app.mode(), Mode::Normal));
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "An idea\nAnother idea\n2026-11-27 Buy grout +kitchen\n"
        );

        // An empty line adds nothing.
        answer(&mut app, &mut storage, Prompt::Add, "   ");
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap().lines().count(),
            3
        );
    }

    #[test]
    fn edits_the_line_of_the_selected_task() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.ask(Prompt::Edit);
        // The input line starts with the line of the file.
        assert_eq!(
            app.input_mut().unwrap().value(),
            "(A) Call Bob @phone due:2026-11-28"
        );
        app.cancel();
        answer(&mut app, &mut storage, Prompt::Edit, "(B) Call Bob at noon");
        assert_eq!(app.message, "edited todo:1");
        assert!(todo(&storage).starts_with("(B) Call Bob at noon\nOrder tiles"));
    }

    #[test]
    fn tags_and_untags_the_selected_task() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        answer(
            &mut app,
            &mut storage,
            Prompt::Tag,
            "@errand due:2026-12-01",
        );
        let text = todo(&storage);
        let line = text.lines().next().unwrap();
        assert!(line.contains("@errand"), "{line}");
        assert!(line.contains("due:2026-12-01"), "{line}");
        assert!(!line.contains("due:2026-11-28"), "{line}");

        answer(&mut app, &mut storage, Prompt::Untag, "@phone due");
        let text = todo(&storage);
        let line = text.lines().next().unwrap();
        assert!(!line.contains("@phone"), "{line}");
        assert!(!line.contains("due:"), "{line}");
        assert!(line.contains("@errand"), "{line}");

        // A word that is not a project, a context, or a tag changes nothing.
        answer(&mut app, &mut storage, Prompt::Tag, "plain");
        assert!(app.message.contains("plain"), "{}", app.message);
        assert_eq!(todo(&storage), text);

        // A question about a task needs a task.
        app.set_tab(Tab::Notes);
        app.ask(Prompt::Tag);
        assert!(matches!(app.mode(), Mode::Normal));
        assert_eq!(app.message, NEEDS_TASK);
    }

    #[test]
    fn deletes_a_task_only_after_a_yes() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        let before = todo(&storage);
        app.ask_delete();
        assert!(matches!(app.mode(), Mode::ConfirmDelete(ListKind::Todo, 0)));
        app.cancel();
        assert_eq!(todo(&storage), before);

        app.ask_delete();
        app.confirm_delete(&mut storage).unwrap();
        assert_eq!(app.message, "deleted  Call Bob @phone due:2026-11-28");
        assert!(todo(&storage).starts_with("Order tiles"));
        assert_eq!(todo(&storage).lines().count(), 3);
    }

    #[test]
    fn moves_a_task_in_its_file_and_from_the_inbox() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The All tab shows the two inbox tasks and then the todo tasks.
        app.set_tab(Tab::All);
        app.select(2);
        app.move_task(&mut storage, -1).unwrap();
        assert!(app.message.contains("another list"), "{}", app.message);

        app.move_task(&mut storage, 1).unwrap();
        assert_eq!(app.message, "moved to todo:2");
        assert!(todo(&storage).starts_with("Order tiles +kitchen note:202611271030\n(A) Call Bob"));
        // The selection follows the task.
        assert_eq!(app.selected(), 3);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

        // The agenda keeps its order.
        app.set_tab(Tab::Agenda);
        let before = todo(&storage);
        app.move_task(&mut storage, 1).unwrap();
        assert_eq!(todo(&storage), before);

        app.set_tab(Tab::Inbox);
        app.move_to_todo(&mut storage).unwrap();
        assert_eq!(app.message, "moved to todo:5");
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "Another idea\n"
        );
        assert!(todo(&storage).ends_with("\nAn idea\n"));
    }

    #[test]
    fn the_filter_selects_rows_in_every_tab() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        answer(&mut app, &mut storage, Prompt::Filter, "+kitchen");
        assert_eq!(app.filter(), "+kitchen");
        assert_eq!(
            texts(&app),
            vec!["todo:2  Order tiles +kitchen note:202611271030"]
        );
        app.set_tab(Tab::All);
        assert_eq!(app.rows().len(), 2);

        // A row that is not a task matches by the words of its line.
        answer(&mut app, &mut storage, Prompt::Filter, "GROUT");
        app.set_tab(Tab::Notes);
        assert_eq!(texts(&app), vec!["grout  Grout"]);

        assert!(app.clear_filter());
        assert_eq!(app.rows().len(), 2);
        assert!(!app.clear_filter());
    }

    #[test]
    fn a_change_from_another_program_stops_the_write() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        storage.write("todo.txt", "Task from a phone\n").unwrap();
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, CHANGED_ON_DISK);
        assert_eq!(todo(&storage), "Task from a phone\n");
        assert_eq!(texts(&app), vec!["todo:1  Task from a phone"]);

        // The second try works on the lists as they are now.
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:1");
        assert_eq!(todo(&storage), "x 2026-11-27 Task from a phone\n");
    }

    #[test]
    fn the_review_tab_shows_each_group_below_its_title() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Review);
        assert_eq!(
            texts(&app),
            vec![
                "Inbox: 2 to process",
                "Overdue: 1",
                "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
                "Due in the next 7 days: 1",
                "  todo:1  (A) Call Bob @phone due:2026-11-28",
                "@waiting: 1",
                "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
                "@someday: 0",
                "t:: 1",
                "  todo:4  Renew passport +travel t:2026-12-15",
                "Projects with no next action: 1",
                "  +travel",
                "Completed and not archived: 0",
            ]
        );

        // A title is not a task, and it has no details.
        assert_eq!(app.current_task(), None);
        assert!(app.detail().is_empty());
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);

        // The actions work on a task of the review.
        app.select(2);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:3");
        assert_eq!(app.rows()[1].text, "Overdue: 0");

        // The titles stay when a filter is set.
        answer(&mut app, &mut storage, Prompt::Filter, "passport");
        let rows = texts(&app);
        assert!(rows.contains(&"Overdue: 0"), "{rows:?}");
        assert!(rows.contains(&"  todo:4  Renew passport +travel t:2026-12-15"));
        assert!(!rows.iter().any(|row| row.contains("Call Bob")), "{rows:?}");
    }

    #[test]
    fn a_change_on_disk_shows_after_a_reload_from_the_watcher() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // A reload without a change says nothing.
        app.reload_changed(&storage, true, false).unwrap();
        assert_eq!(app.message, "");

        storage.write("todo.txt", "Task from a phone\n").unwrap();
        app.reload_changed(&storage, true, false).unwrap();
        assert_eq!(texts(&app), vec!["todo:1  Task from a phone"]);
        assert_eq!(app.message, RELOADED_AFTER_CHANGE);

        storage.write("notes/new.md", "# A new note\n").unwrap();
        app.set_tab(Tab::Notes);
        assert_eq!(app.rows().len(), 2);
        app.reload_changed(&storage, false, true).unwrap();
        assert_eq!(app.rows().len(), 3);
    }

    #[test]
    fn the_timer_gets_the_body_of_the_selected_task() {
        let mut app = app();
        assert_eq!(
            app.current_task_text().as_deref(),
            Some("Call Bob @phone due:2026-11-28")
        );
        app.set_tab(Tab::Projects);
        assert_eq!(app.current_task_text(), None);
    }

    #[test]
    fn the_details_show_the_parts_of_a_task() {
        let mut app = app();
        assert_eq!(
            app.detail(),
            vec![
                "Call Bob @phone due:2026-11-28",
                "",
                "list      todo:1",
                "priority  A",
                "contexts  @phone",
                "due       2026-11-28 (tomorrow)",
                "tags      due:2026-11-28",
            ]
        );
        app.move_by(1);
        let detail = app.detail();
        assert!(
            detail.contains(&"projects  +kitchen".to_string()),
            "{detail:?}"
        );
        assert!(
            detail.contains(&"note      202611271030  Tile choices".to_string()),
            "{detail:?}"
        );
    }

    #[test]
    fn the_details_show_a_project_and_a_note() {
        let mut app = app();
        app.set_tab(Tab::Projects);
        assert_eq!(
            app.detail(),
            vec![
                "+kitchen",
                "",
                "todo:2  Order tiles +kitchen note:202611271030",
                "todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
            ]
        );
        app.set_tab(Tab::Notes);
        assert_eq!(
            app.detail(),
            vec![
                "Tile choices",
                "type  permanent",
                "#kitchen",
                "",
                "White or grey.",
                "See [[Grout]] and [[missing]].",
                "",
                "Links to (2)",
                "  Grout",
                "  missing (no such note)",
                "Linked from (1)",
                "  Grout",
            ]
        );
    }

    #[test]
    fn an_empty_list_has_no_selection() {
        let mut app = App::load(&MemoryStorage::new(), Config::default().rules(), today()).unwrap();
        assert!(app.rows().is_empty());
        assert_eq!(app.current(), None);
        app.move_by(3);
        assert_eq!(app.selected(), 0);
        assert_eq!(app.detail(), vec!["Nothing here."]);
    }

    #[test]
    fn names_a_day_from_today() {
        let days = [0, 1, -1, 8, -3].map(relative_day);
        assert_eq!(
            days,
            ["today", "tomorrow", "yesterday", "in 8 days", "3 days ago"]
        );
    }
}
