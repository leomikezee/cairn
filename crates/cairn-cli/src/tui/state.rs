//! The state of the full-screen interface: the tab, the rows of its list,
//! and the selected row. This module does not draw and does not read keys,
//! so tests can drive it without a terminal.

use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX};
use cairn_core::{Date, Entry, ListKind, Note, NoteIndex, Rules, Storage, Task, Vault};

use crate::app::{task_ref, CliResult};

/// The character before a tag of a note in the details pane.
const NOTE_TAG_MARK: char = '#';

/// The number of days after today that the Agenda tab shows.
const AGENDA_DAYS: i64 = 30;
/// The number of lines of a note that the details pane shows.
const PREVIEW_LINES: usize = 12;
/// The line that starts and ends the front matter of a note.
const FENCE: &str = "---";

/// One tab of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Inbox,
    Next,
    All,
    Agenda,
    Projects,
    Notes,
}

impl Tab {
    /// The tabs from left to right.
    pub const ALL: [Tab; 6] = [
        Tab::Inbox,
        Tab::Next,
        Tab::All,
        Tab::Agenda,
        Tab::Projects,
        Tab::Notes,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Inbox => "Inbox",
            Tab::Next => "Next",
            Tab::All => "All",
            Tab::Agenda => "Agenda",
            Tab::Projects => "Projects",
            Tab::Notes => "Notes",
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

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Returns the position of the selected row. The value is 0 for an
    /// empty list.
    pub fn selected(&self) -> usize {
        self.selected[self.tab.index()]
    }

    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.selected())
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

    /// Completes the selected task and writes the change. Does nothing on a
    /// row that is not a task.
    pub fn complete<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some(Row {
            kind: RowKind::Task(kind, index),
            ..
        }) = self.current().cloned()
        else {
            self.message = "select a task to complete it".to_string();
            return Ok(());
        };
        // Keep the vault in memory as it is if the change fails.
        let mut changed = self.vault.clone();
        if let Err(error) = changed.complete(&kind, index, self.today) {
            self.message = error.to_string();
            return Ok(());
        }
        changed.save(storage)?;
        self.vault = changed;
        self.message = format!("completed {}", task_ref(&kind, index));
        self.refresh();
        Ok(())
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
            None => vec!["Nothing here.".to_string()],
        }
    }

    /// Builds the rows of the tab again and keeps the selection in range.
    fn refresh(&mut self) {
        self.rows = match self.tab {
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
        let selected = self.selected();
        self.select(selected);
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
        assert_eq!(app.tab(), Tab::Notes);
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
        assert_eq!(app.message, "select a task to complete it");
        assert_eq!(storage.read("todo.txt").unwrap().unwrap(), text);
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
