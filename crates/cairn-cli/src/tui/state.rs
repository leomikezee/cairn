//! The state of the full-screen interface: the tab, the rows of its list,
//! the selected row, and the line that a person types. This module does not
//! draw and does not read keys, so tests can drive it without a terminal.
//!
//! This file has the state itself, the reload, the tabs, the focus, and
//! the selection. The other parts are in the modules below it:
//!
//! - [`actions`] has the input line and the changes to the todo files.
//! - [`agenda`] has the views of the Agenda tab.
//! - [`layout`] has the lines between the panes and the drags.
//! - [`notes`] has the folders, the preview, and the details of a note.
//! - [`rows`] has the rows and the functions that build them.

use cairn_core::browse::{self, Item};
use cairn_core::calendar::Period;
use cairn_core::pomodoro::{Session, read_log};
use cairn_core::query::has_every_word;
use cairn_core::storage::SEPARATOR;
use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX};
use cairn_core::{
    Date, Entry, Filter, ListKind, Note, NoteIndex, Rules, Section, Show, Storage, Task, TaskRef,
    Vault,
};
use ratatui::text::Line;
use tui_input::Input;

use crate::app::{CliResult, task_ref};

mod actions;
mod agenda;
mod layout;
mod notes;
mod rows;

pub use self::rows::{Row, RowKind};
use self::rows::{
    clamp_row, heading, indented, labeled, note_text, prefixed, relative_day, task_rows, title,
};
use super::theme::Theme;

/// The line of the details pane for a note that has no link, no project,
/// and no task.
const NOTHING_RELATED: &str = "Nothing belongs to this note.";
/// The message when no other pane can take the focus.
const NOTHING_TO_SELECT: &str = "the details have nothing to select";
const NO_PANE_THERE: &str = "no pane on that side";
/// The message when an action needs a task and the selected row is not one.
const NEEDS_TASK: &str = "select a task first";
/// The message after the file watcher reported a change.
const RELOADED_AFTER_CHANGE: &str = "another program changed the vault. Reloaded.";
/// The message after a reload in which the selected task or note is gone.
/// The keys for a task or a note wait until the person selects a row.
const SELECTION_LOST: &str =
    "another program changed or removed the selected row. Select a row again.";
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
    /// The words that the rows of every tab must match.
    Filter,
    /// The title of a new note.
    NewNote,
    /// The title of a new note created from a chosen template.
    NewNoteFromTemplate,
    /// The name of a new note template in `notes/templates/`.
    NewTemplate,
    /// The name of a new folder, in the folder of a new note.
    NewFolder,
}

impl Prompt {
    /// The text before the input line.
    pub fn label(self) -> &'static str {
        match self {
            Prompt::Add => "add to inbox",
            Prompt::Edit => "edit",
            Prompt::Filter => "filter",
            Prompt::NewNote => "new note",
            Prompt::NewNoteFromTemplate => "new note from template",
            Prompt::NewTemplate => "new template",
            Prompt::NewFolder => "new folder",
        }
    }
}

/// The thing that the keys act on.
#[derive(Debug, Clone)]
pub enum Mode {
    /// The keys move the selection and start the actions.
    Normal,
    /// The keys go to the input line. `template` is the template chosen in
    /// [`Mode::PickTemplate`], for [`Prompt::NewNoteFromTemplate`].
    Input {
        prompt: Prompt,
        input: Input,
        template: Option<String>,
    },
    /// The interface waits for a yes or a no before it deletes a task.
    ConfirmDelete(ListKind, usize),
    /// The interface waits for the list that a task moves to.
    MoveTo(ListKind, usize),
    /// The interface waits for the person to choose a note template.
    PickTemplate {
        templates: Vec<String>,
        selected: usize,
    },
}

/// One tab of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Inbox,
    Next,
    Agenda,
    Projects,
    Notes,
    Review,
}

impl Tab {
    /// The tabs from left to right.
    pub const ALL: [Tab; 6] = [
        Tab::Inbox,
        Tab::Next,
        Tab::Agenda,
        Tab::Projects,
        Tab::Notes,
        Tab::Review,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Inbox => "Inbox",
            Tab::Next => "Next",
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

/// A pane that can have the focus. The keys that move the selection and
/// the keys for a task work on the pane that has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The first column of the Notes tab. It shows the folder above the
    /// shown folder.
    Parent,
    /// The list of the tab.
    List,
    /// The preview of a note, above the details. A person reads it and
    /// scrolls it. It has no rows to select.
    Preview,
    /// The details of the selected row of the list. Below the preview of a
    /// note, the details are the things that belong to the note.
    Detail,
}

/// A line between two panes that a person can drag with the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    /// The line at the left of the details pane.
    Detail,
    /// The line at the right of the first column of the Notes tab.
    Parent,
}

/// A scrollbar that a person can drag with the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    /// The scrollbar of the list of the tab.
    List,
    /// The scrollbar of the preview of a note.
    Preview,
}

/// The thing that the mouse drags while a button is down on it. The mouse
/// drags one thing at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    /// A line between two panes.
    Divider(Divider),
    /// A scrollbar.
    Bar(Bar),
    /// A task, to another place of its list: the row where the drag
    /// started, and the row under the mouse.
    Row { from: usize, over: usize },
}

/// What the last drawing of the screen measured. The state needs the
/// numbers to stop a scroll at the last row. They depend on the size of the
/// terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    /// The number of rows that the preview of a note can scroll down.
    pub preview_limit: usize,
    /// The number of rows that the help screen can scroll down.
    pub help_limit: usize,
}

/// The places of the lines between the panes, in thousandths of the width
/// of the screen from its left side. A person moves a line with the mouse.
/// Each kind of layout has its own lines, so a wide month grid does not
/// change the width of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Splits {
    /// The right side of the list, in a tab with a list and a details pane.
    pub list: u16,
    /// The right side of a grid of days, in the Agenda tab.
    pub grid: u16,
    /// The right side of the first column of the Notes tab.
    pub parent: u16,
    /// The right side of the second column of the Notes tab.
    pub folder: u16,
}

impl Splits {
    /// The whole width of the screen.
    pub const WHOLE: u16 = 1000;
    /// The smallest width of a pane. A line stops here, so that a drag
    /// cannot close a pane.
    const MIN_PANE: u16 = 100;
}

impl Default for Splits {
    fn default() -> Splits {
        Splits {
            list: 550,
            grid: 650,
            parent: 200,
            folder: 500,
        }
    }
}

/// One view of the Agenda tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgendaView {
    /// The list of the tasks with a due date, in the order of the dates.
    Schedule,
    /// The tasks, the journal note, and the pomodoro sessions of one day.
    Day,
    /// The same for each day of one week.
    Week,
    /// A grid of the days of one month.
    Month,
    /// A grid of the days of each month of one year.
    Year,
}

impl AgendaView {
    /// The views in the order of the bar below the tabs.
    pub const ALL: [AgendaView; 5] = [
        AgendaView::Schedule,
        AgendaView::Day,
        AgendaView::Week,
        AgendaView::Month,
        AgendaView::Year,
    ];

    pub fn title(self) -> &'static str {
        match self {
            AgendaView::Schedule => "Schedule",
            AgendaView::Day => "Day",
            AgendaView::Week => "Week",
            AgendaView::Month => "Month",
            AgendaView::Year => "Year",
        }
    }

    /// Returns the unit that `[` and `]` move the selected day by in this
    /// view. Returns `None` for the schedule, which has no selected day.
    pub fn period(self) -> Option<Period> {
        match self {
            AgendaView::Schedule => None,
            AgendaView::Day => Some(Period::Day),
            AgendaView::Week => Some(Period::Week),
            AgendaView::Month => Some(Period::Month),
            AgendaView::Year => Some(Period::Year),
        }
    }

    /// Returns true for a view with a selected day. Every view except the
    /// schedule has one.
    pub fn is_dated(self) -> bool {
        self.period().is_some()
    }
}

/// A selected row, in a form that the interface can find again after
/// another program changed the files.
enum Kept {
    /// A task: its list, its old position in the file, and its line.
    Task(ListKind, usize, String),
    /// A note, by its path. The position of a note in the index changes
    /// when another note comes or goes.
    Note(String),
    /// A folder or a project.
    Row(RowKind),
}

impl Kept {
    /// Returns true for a task or a note. The keys act on these, so if one
    /// is gone, the interface must not act on the row that took its place.
    fn is_target(&self) -> bool {
        matches!(self, Kept::Task(..) | Kept::Note(_))
    }
}

/// The selected rows of the list and of the details pane before a reload.
struct KeptSelection {
    list: Option<Kept>,
    /// The row of the details pane, only while that pane has the focus.
    detail: Option<Kept>,
}

pub struct App {
    vault: Vault,
    notes: NoteIndex,
    /// The folders of notes on disk, so the Notes tab shows a folder that
    /// has no note yet. They change with the note index.
    folders: Vec<String>,
    today: Date,
    tab: Tab,
    /// The selected row of each tab, so a tab keeps its place.
    selected: [usize; Tab::ALL.len()],
    rows: Vec<Row>,
    /// The rows of the details pane, for the selected row of the list or
    /// for the selected day of a grid. [`App::refresh`] and
    /// [`App::select_list`] build them, as they change with the list.
    detail_rows: Vec<Row>,
    /// The rows of the first column of the Notes tab, which shows the
    /// folder above the shown folder. [`App::refresh`] builds them.
    parent_rows: Vec<Row>,
    mode: Mode,
    /// The words that the rows must match. An empty value shows every row.
    filter: String,
    /// The folder that the Notes tab shows, as a path from the vault folder.
    folder: String,
    /// The view of the Agenda tab.
    view: AgendaView,
    /// The selected day of the views of the Agenda tab.
    day: Date,
    /// True if the Agenda tab shows the 干支 calendar.
    ganzhi: bool,
    /// The pomodoro log, for the day view, the week view, and the grids of
    /// days.
    sessions: Vec<Session>,
    /// The colors and the styles.
    theme: Theme,
    /// The pane that the keys work on.
    focus: Focus,
    /// The selected row of the details pane.
    detail_selected: usize,
    /// A reload removed the selected task or note. Until the person
    /// selects a row, no row is the current row, so that a key does not act
    /// on the row that took its place.
    selection_lost: bool,
    /// The selected row of the first column of the Notes tab, while that
    /// column has the focus.
    parent_cursor: usize,
    /// The number of lines that the preview of a note is scrolled down.
    preview_scroll: usize,
    /// The largest value of `preview_scroll`, from the size of the pane.
    preview_limit: usize,
    /// The preview of the selected note from the program that the config
    /// file names. It is `None` for the built-in preview.
    external_preview: Option<Vec<Line<'static>>>,
    /// The first row that the list shows, after the mouse wheel scrolled
    /// the list away from the selected row. It is `None` while the list
    /// follows the selection.
    list_scroll: Option<usize>,
    /// The places of the lines between the panes.
    splits: Splits,
    /// The thing that the mouse drags, while a button is down on it.
    drag: Option<Drag>,
    /// A message for the status line, about the last action.
    pub message: String,
    /// The text of the last error. The message is an error while it is
    /// this text, see [`App::message_is_error`]. Another message replaces
    /// the error, and it is not an error then.
    error: String,
    /// The help screen with every key is open. It covers the panes. Esc
    /// or a click closes it.
    help: bool,
    /// The number of rows that the help screen is scrolled down.
    help_scroll: usize,
    /// The largest value of `help_scroll`, from the size of the screen.
    help_limit: usize,
    /// The screen is too narrow for the panes beside the list, so the
    /// list is the only pane that shows and that can have the focus.
    narrow: bool,
    /// A pomodoro timer is stored. A phase runs, or a phase is over and not
    /// yet logged. The bottom rows then offer to stop it.
    timer: bool,
    pub quit: bool,
}

impl App {
    /// Reads the vault and opens the interface on the Next tab.
    pub fn load<S: Storage + ?Sized>(storage: &S, rules: Rules, today: Date) -> CliResult<App> {
        let mut app = App {
            vault: Vault::load(storage)?.with_rules(rules),
            notes: NoteIndex::load(storage)?,
            folders: browse::note_folders(storage)?,
            today,
            tab: Tab::Next,
            selected: [0; Tab::ALL.len()],
            rows: Vec::new(),
            detail_rows: Vec::new(),
            parent_rows: Vec::new(),
            mode: Mode::Normal,
            filter: String::new(),
            folder: browse::HOME.to_string(),
            view: AgendaView::Schedule,
            day: today,
            ganzhi: false,
            sessions: read_log(storage)?,
            theme: Theme::default(),
            focus: Focus::List,
            detail_selected: 0,
            selection_lost: false,
            parent_cursor: 0,
            preview_scroll: 0,
            // Without a screen, the preview has no limit.
            preview_limit: usize::MAX,
            external_preview: None,
            list_scroll: None,
            splits: Splits::default(),
            drag: None,
            message: String::new(),
            error: String::new(),
            help: false,
            help_scroll: 0,
            // Without a screen, the help screen does not scroll.
            help_limit: 0,
            narrow: false,
            timer: false,
            quit: false,
        };
        app.refresh();
        Ok(app)
    }

    /// Returns true while the help screen is open.
    pub fn help_open(&self) -> bool {
        self.help
    }

    /// Opens or closes the help screen. It opens at its first row.
    pub fn set_help(&mut self, open: bool) {
        self.help = open;
        self.help_scroll = 0;
    }

    /// Returns the number of rows that the help screen is scrolled down.
    pub fn help_scroll(&self) -> usize {
        self.help_scroll
    }

    /// Scrolls the help screen by a number of rows, down or up. It stops
    /// at its last row.
    pub fn scroll_help(&mut self, delta: isize) {
        self.help_scroll = self
            .help_scroll
            .saturating_add_signed(delta)
            .min(self.help_limit);
    }

    /// Takes what the drawing of the screen measured. That is how far the
    /// preview of a note and the help screen can scroll down. The event
    /// loop sets it after each drawing, because it depends on the size of
    /// the terminal. A scroll that is past its limit goes back to the limit.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.preview_limit = viewport.preview_limit;
        self.preview_scroll = self.preview_scroll.min(viewport.preview_limit);
        self.help_limit = viewport.help_limit;
        self.help_scroll = self.help_scroll.min(viewport.help_limit);
    }

    /// Shows an error in the status line. An error looks different from
    /// the other messages, and it stays until another message replaces it.
    pub fn show_error(&mut self, text: String) {
        self.error.clone_from(&text);
        self.message = text;
    }

    /// Returns true if the message of the status line is an error, which
    /// [`App::show_error`] set.
    pub fn message_is_error(&self) -> bool {
        !self.message.is_empty() && self.message == self.error
    }

    /// Returns the label for an open input prompt.
    pub fn prompt_label(&self, prompt: Prompt) -> String {
        if prompt == Prompt::NewNoteFromTemplate
            && let Mode::Input {
                template: Some(template),
                ..
            } = &self.mode
        {
            return format!("new note ({template})");
        }
        // The line says where the folder goes. That is the folder that the
        // tab shows, or `notes/` from another tab.
        if prompt == Prompt::NewFolder {
            return format!("new folder in {}{SEPARATOR}", self.target_note_dir());
        }
        prompt.label().to_string()
    }

    /// Reads the vault again, for changes that another program made. If
    /// the interface cannot read a file, it keeps everything that it shows.
    pub fn reload<S: Storage + ?Sized>(&mut self, storage: &S) -> CliResult<()> {
        let rules = self.vault.rules().clone();
        self.reload_with_rules(storage, rules)
    }

    /// Reads the vault again with updated view and tag rules.
    pub fn reload_with_rules<S: Storage + ?Sized>(
        &mut self,
        storage: &S,
        rules: Rules,
    ) -> CliResult<()> {
        // Read every part before the first assignment. The rows hold the
        // positions of tasks, so they must not stay beside new lists.
        let vault = Vault::load(storage)?.with_rules(rules);
        let notes = NoteIndex::load(storage)?;
        let folders = browse::note_folders(storage)?;
        let sessions = read_log(storage)?;
        let kept = self.kept_selection();
        self.vault = vault;
        self.notes = notes;
        self.folders = folders;
        self.sessions = sessions;
        self.refresh_after_reload(kept, "reloaded");
        Ok(())
    }

    /// Reads the parts of the vault that another program changed, after a
    /// report from the file watcher. `lists` is true for a change of a todo
    /// file, and `notes` is true for a change of a note. After a write of
    /// the interface itself, the lists on disk are the lists in memory.
    /// This function then keeps the rows and says nothing. If the interface
    /// cannot read a file, it keeps everything that it shows.
    pub fn reload_changed<S: Storage + ?Sized>(
        &mut self,
        storage: &S,
        lists: bool,
        notes: bool,
    ) -> CliResult<()> {
        // Read every part before the first assignment, as `reload` does.
        let kept = self.kept_selection();
        let read_lists = lists
            .then(|| -> CliResult<_> {
                let on_disk = Vault::load(storage)?.with_rules(self.vault.rules().clone());
                Ok((read_log(storage)?, on_disk))
            })
            .transpose()?;
        let read_notes = notes
            .then(|| -> CliResult<_> {
                Ok((NoteIndex::load(storage)?, browse::note_folders(storage)?))
            })
            .transpose()?;
        let mut changed = false;
        if let Some((sessions, on_disk)) = read_lists {
            // The pomodoro log changes when the interface itself logs a
            // session, so a new log needs no message.
            self.sessions = sessions;
            if on_disk != self.vault {
                self.vault = on_disk;
                changed = true;
            }
        }
        if let Some((index, folders)) = read_notes {
            self.notes = index;
            self.folders = folders;
            changed = true;
        }
        if changed {
            self.refresh_after_reload(kept, RELOADED_AFTER_CHANGE);
        } else if lists {
            // The details of a day show the pomodoro sessions.
            self.detail_rows = self.build_detail_rows();
        }
        Ok(())
    }

    /// Returns what the list and the details pane have selected, in a form
    /// that is still right after another program changed the files. The
    /// position of a task in its file changes when a line above it comes or
    /// goes, so a task is its line of text. A note is its path.
    fn kept_selection(&self) -> KeptSelection {
        let list = self
            .rows
            .get(self.selected())
            .and_then(|row| self.keep(row));
        let detail = if self.focus == Focus::Detail {
            self.detail_rows()
                .get(self.detail_selected())
                .and_then(|row| self.keep(row))
        } else {
            None
        };
        KeptSelection { list, detail }
    }

    /// Returns a row in the form of [`Kept`]. Returns `None` for a title or
    /// a line of text, which is not a thing to find again.
    fn keep(&self, row: &Row) -> Option<Kept> {
        match &row.kind {
            RowKind::Task(kind, index) => {
                let task = self.vault.list(*kind).file().get(*index)?;
                Some(Kept::Task(*kind, *index, task.to_string()))
            }
            RowKind::Note(index) => {
                let note = self.notes.notes().get(*index)?;
                Some(Kept::Note(note.path.clone()))
            }
            kind if kind.is_text() => None,
            kind => Some(Kept::Row(kind.clone())),
        }
    }

    /// Returns the position of a kept row in `rows`, or `None` if the rows
    /// no longer have it.
    fn find_kept(&self, rows: &[Row], kept: &Kept) -> Option<usize> {
        match kept {
            Kept::Task(kind, old_index, line) => rows
                .iter()
                .enumerate()
                .filter_map(|(position, row)| match &row.kind {
                    RowKind::Task(list, index) if list == kind => {
                        let task = self.vault.list(*list).file().get(*index)?;
                        (task.to_string() == *line).then_some((position, *index))
                    }
                    _ => None,
                })
                // Two tasks can have the same text. The one that is nearest
                // to the old line is the most likely to be the same task.
                .min_by_key(|(_, index)| index.abs_diff(*old_index))
                .map(|(position, _)| position),
            Kept::Note(path) => rows.iter().position(|row| match &row.kind {
                RowKind::Note(index) => self
                    .notes
                    .notes()
                    .get(*index)
                    .is_some_and(|note| note.path == *path),
                _ => false,
            }),
            Kept::Row(kind) => rows.iter().position(|row| row.kind == *kind),
        }
    }

    /// Builds the rows again after a reload, and selects the rows of the
    /// list and of the details pane that were selected before the reload.
    /// Without this step, a selection would stay at its position, on
    /// another task, and the next key would act on that task.
    ///
    /// If the selected task or note is gone, no row takes its place. The
    /// keys for a task or a note do nothing until the person selects a row
    /// again, and the status line says so. Otherwise it says `message`.
    fn refresh_after_reload(&mut self, kept: KeptSelection, message: &str) {
        // A drag holds positions of rows too. They are not right any more.
        if matches!(self.drag, Some(Drag::Row { .. })) {
            self.drag = None;
        }
        self.refresh();
        let mut lost = false;
        if let Some(kept) = &kept.list {
            match self.find_kept(&self.rows, kept) {
                Some(position) => {
                    if position != self.selected() {
                        self.select_list(position);
                    }
                }
                None => lost |= kept.is_target(),
            }
        }
        if let Some(kept) = &kept.detail {
            match self.find_kept(&self.detail_rows, kept) {
                Some(position) => self.detail_selected = position,
                None => lost |= kept.is_target(),
            }
            self.settle_detail();
        }
        self.selection_lost = lost;
        self.message = if lost { SELECTION_LOST } else { message }.to_string();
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

    /// Returns the selected row of the pane that has the focus: a row of
    /// the list, of the details pane, or of the first column of the Notes
    /// tab. The keys for a task work on this row.
    pub fn current(&self) -> Option<Row> {
        if self.selection_lost {
            return None;
        }
        match self.focus {
            Focus::Parent => self.parent_rows.get(self.parent_cursor()).cloned(),
            Focus::List => self.list_row().cloned(),
            // The preview has no rows.
            Focus::Preview => None,
            Focus::Detail => self.detail_rows.get(self.detail_selected()).cloned(),
        }
    }

    /// Returns the selected row of the list.
    fn list_row(&self) -> Option<&Row> {
        self.rows.get(self.selected())
    }

    /// Returns the pane that has the focus.
    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// Gives the focus to a pane. The details pane takes the focus only if
    /// it has a row that a key can work on.
    pub fn set_focus(&mut self, focus: Focus) {
        self.message.clear();
        self.selection_lost = false;
        self.focus = focus;
        self.settle_detail();
        if focus == Focus::Detail && self.focus != Focus::Detail {
            self.message = NOTHING_TO_SELECT.to_string();
        }
        if focus == Focus::Preview && self.focus != Focus::Preview {
            self.message = "only a note has a preview".to_string();
        }
        // The first column starts on the folder that the list shows.
        if self.focus == Focus::Parent {
            self.parent_cursor = self.parent_selected().unwrap_or(0);
        }
    }

    /// Keeps the selection of the details pane on a row that a key can
    /// work on. A title is not such a row. The selection goes to the
    /// nearest such row above it, or else below it. If the details have no
    /// such row, the focus goes back to the list.
    fn settle_detail(&mut self) {
        // The preview has the focus only while the list shows a note, and
        // the first column of the Notes tab only while it has rows.
        if self.focus == Focus::Preview && self.preview_note().is_none() {
            self.focus = Focus::List;
        }
        if self.focus == Focus::Parent && self.parent_rows.is_empty() {
            self.focus = Focus::List;
        }
        if self.focus != Focus::Detail {
            return;
        }
        let found = {
            let rows = &self.detail_rows;
            let selectable =
                |index: &usize| rows.get(*index).is_some_and(|row| !row.kind.is_text());
            let from = clamp_row(self.detail_selected, rows.len());
            (0..=from)
                .rev()
                .find(selectable)
                .or_else(|| (from..rows.len()).find(selectable))
        };
        match found {
            Some(index) => self.detail_selected = index,
            None => {
                self.focus = Focus::List;
                self.detail_selected = 0;
            }
        }
    }

    /// Returns the panes that can have the focus now, in the order of the
    /// round: the list, the preview of a note, the details, and the first
    /// column of the Notes tab. A pane that does not show, or that has
    /// nothing to select, is not in the round.
    pub fn panes(&self) -> Vec<Focus> {
        let mut panes = vec![Focus::List];
        if self.narrow {
            return panes;
        }
        if self.preview_note().is_some() {
            panes.push(Focus::Preview);
        }
        if self.can_focus_detail() {
            panes.push(Focus::Detail);
        }
        if !self.parent_rows.is_empty() {
            panes.push(Focus::Parent);
        }
        panes
    }

    /// Tells the state if the screen is too narrow for the panes beside
    /// the list. The list is then the only pane, and a pane that loses its
    /// place on the screen gives the focus back to the list.
    pub fn set_narrow(&mut self, narrow: bool) {
        self.narrow = narrow;
        if narrow && self.focus != Focus::List {
            self.set_focus(Focus::List);
        }
    }

    /// Tells the state if a pomodoro timer is stored. The event loop reads
    /// the timer at each tick, because another program can start or stop
    /// it.
    pub fn set_timer(&mut self, timer: bool) {
        self.timer = timer;
    }

    /// Returns true if a pomodoro timer is stored.
    pub fn timer(&self) -> bool {
        self.timer
    }

    /// Gives the focus to the next pane of the round, or to the pane
    /// before for a negative step. If the list is the only pane, the
    /// message says why the focus stays.
    pub fn cycle_focus(&mut self, step: isize) {
        let panes = self.panes();
        if panes.len() < 2 {
            self.message = NOTHING_TO_SELECT.to_string();
            return;
        }
        self.set_focus(cycle(&panes, self.focus, step));
    }

    /// Returns the pane at the left of the pane that has the focus, for a
    /// step of -1, or at its right, for 1. Returns `None` if no pane that
    /// can have the focus is there.
    ///
    /// The panes stand in three columns. The first column has the folder
    /// above, in the Notes tab. The second column has the list. The third
    /// column has the preview of a note above the details. To the right of
    /// the list, the preview comes before the details.
    pub fn side_pane(&self, step: isize) -> Option<Focus> {
        let column = |pane: Focus| -> usize {
            match pane {
                Focus::Parent => 0,
                Focus::List => 1,
                Focus::Preview | Focus::Detail => 2,
            }
        };
        let target = column(self.focus).checked_add_signed(step)?;
        self.panes()
            .into_iter()
            .find(|pane| column(*pane) == target)
    }

    /// Gives the focus to the pane at the left or at the right, see
    /// [`App::side_pane`]. Without a pane there, the message says so.
    pub fn focus_side(&mut self, step: isize) {
        match self.side_pane(step) {
            Some(pane) => self.set_focus(pane),
            None => self.message = NO_PANE_THERE.to_string(),
        }
    }

    /// Returns the position of the selected row of the first column of the
    /// Notes tab.
    pub fn parent_cursor(&self) -> usize {
        clamp_row(self.parent_cursor, self.parent_rows.len())
    }

    /// Opens the selected row of the first column of the Notes tab. A
    /// folder becomes the shown folder, and a note becomes the selected
    /// note of the folder above. The list has the focus after it.
    fn open_parent_row(&mut self) {
        let Some(row) = self.current() else {
            return;
        };
        match row.kind {
            RowKind::Folder(path) => self.open_folder(path),
            RowKind::Note(_) => {
                // The first column shows the folder above, so that folder
                // exists.
                if let Some(above) = browse::parent(&self.folder).map(str::to_string) {
                    self.show_in_notes(above, &row.kind);
                }
            }
            _ => {}
        }
    }

    /// Returns the number of lines that the preview of a note is scrolled
    /// down.
    pub fn preview_scroll(&self) -> usize {
        self.preview_scroll
    }

    /// Scrolls the preview of a note to a line. The preview stops at the
    /// limit that the last drawing of the screen measured. A drag of the
    /// scrollbar of the preview uses this function.
    pub fn scroll_preview_to(&mut self, line: usize) {
        // The screen knows how many rows do not fit in the pane, and the
        // preview does not scroll past them.
        self.preview_scroll = line.min(self.preview_limit);
    }

    /// Scrolls the preview of a note by a number of lines, down or up. The
    /// mouse wheel uses it, also while another pane has the focus.
    pub fn scroll_preview(&mut self, delta: isize) {
        self.scroll_preview_to(self.preview_scroll.saturating_add_signed(delta));
    }

    /// Returns the preview of the selected note from another program, if
    /// the config file names one.
    pub fn external_preview(&self) -> Option<&[Line<'static>]> {
        self.external_preview.as_deref()
    }

    /// Sets the preview of the selected note from another program. The
    /// event loop sets it before each drawing.
    pub fn set_external_preview(&mut self, lines: Option<Vec<Line<'static>>>) {
        self.external_preview = lines;
    }

    /// Returns the number of rows that the preview of a note can scroll
    /// down, as the last drawing of the screen set it.
    pub fn preview_limit(&self) -> usize {
        self.preview_limit
    }

    /// Returns the first row that the list shows after the mouse wheel
    /// scrolled it. Returns `None` while the list follows the selection.
    pub fn list_scroll(&self) -> Option<usize> {
        self.list_scroll
    }

    /// Scrolls the list by a number of rows, down or up, and keeps the
    /// selected row as it is. `offset` is the first row that the list
    /// shows now, and `height` is the number of rows of its pane. A list
    /// that fits in its pane does not scroll.
    pub fn scroll_list(&mut self, delta: isize, offset: usize, height: usize) {
        self.scroll_list_to(offset.saturating_add_signed(delta), height);
    }

    /// Scrolls the list so that it shows the row at `offset` first, and
    /// keeps the selected row as it is. The list stops when its last row is
    /// in view. A list that fits in its pane does not scroll. A drag of its
    /// scrollbar uses it.
    pub fn scroll_list_to(&mut self, offset: usize, height: usize) {
        let Some(last) = self.rows.len().checked_sub(height).filter(|last| *last > 0) else {
            return;
        };
        self.list_scroll = Some(offset.min(last));
    }

    /// Returns the position of the selected row of the details pane.
    pub fn detail_selected(&self) -> usize {
        clamp_row(self.detail_selected, self.detail_rows.len())
    }

    /// Does the action of the Enter key:
    ///
    /// - In the details pane, it goes to the selected note, folder, or
    ///   project.
    /// - In the first column of the Notes tab, it opens the selected row.
    /// - In a grid of days, it opens the view with more detail.
    /// - On a folder of the list, it opens the folder.
    /// - In the preview and on another row of the list, it gives the focus
    ///   to the next pane.
    pub fn enter(&mut self) {
        if self.focus == Focus::Detail {
            self.go_to_selected();
        } else if self.focus == Focus::Parent {
            self.open_parent_row();
        } else if self.focus == Focus::Preview {
            // The next pane after the preview is the details, if they
            // have a row to select.
            self.cycle_focus(1);
        } else if self.grid_day().is_some() {
            self.zoom_in();
        } else if matches!(
            self.list_row().map(|row| &row.kind),
            Some(RowKind::Folder(_))
        ) {
            self.open_selected();
        } else {
            // The next pane is the preview of a note, or the details.
            self.cycle_focus(1);
        }
    }

    /// Goes to the thing that the selected row of the details pane shows: a
    /// note or a folder in the Notes tab, or a project in the Projects tab.
    /// A task has no other place, so nothing happens on a task.
    fn go_to_selected(&mut self) {
        let Some(row) = self.current() else {
            return;
        };
        match row.kind {
            RowKind::Note(index) => {
                let Some(note) = self.notes.notes().get(index) else {
                    return;
                };
                let folder = browse::parent(&note.path)
                    .unwrap_or(browse::HOME)
                    .to_string();
                self.show_in_notes(folder, &RowKind::Note(index));
            }
            RowKind::Folder(path) => {
                let above = browse::parent(&path).unwrap_or(browse::HOME).to_string();
                self.show_in_notes(above, &RowKind::Folder(path));
            }
            RowKind::Project(name) => {
                self.focus = Focus::List;
                self.filter.clear();
                self.set_tab(Tab::Projects);
                self.select_kind(&RowKind::Project(name));
            }
            RowKind::Task(..) | RowKind::Heading | RowKind::Indented | RowKind::Title => {}
        }
    }

    /// Opens a folder in the Notes tab and selects a row of it. A filter
    /// would show one list of notes and no folders, so the filter goes.
    fn show_in_notes(&mut self, folder: String, wanted: &RowKind) {
        self.focus = Focus::List;
        self.filter.clear();
        self.folder = folder;
        self.set_tab(Tab::Notes);
        self.select_kind(wanted);
    }

    /// Selects the row of the list that shows a thing, if the list has it.
    pub(super) fn select_kind(&mut self, wanted: &RowKind) {
        if let Some(position) = self.rows.iter().position(|row| row.kind == *wanted) {
            self.select_list(position);
        }
    }

    /// Handles a click on a row of a pane. The first click selects the row
    /// and gives the pane the focus. A click on the selected row of the
    /// pane that has the focus opens the row.
    ///
    /// - In the details pane, the pane takes the focus only if it has a
    ///   row to select.
    /// - In the list, a second click opens a folder, and the press can be
    ///   the start of a drag that moves a task.
    pub fn click(&mut self, pane: Focus, index: usize) {
        match pane {
            Focus::Detail => {
                if self.focus == Focus::Detail && index == self.detail_selected() {
                    self.enter();
                } else {
                    self.set_focus(Focus::Detail);
                    if self.focus == Focus::Detail {
                        self.select(index);
                    }
                }
            }
            Focus::Parent => {
                if self.focus == Focus::Parent && index == self.parent_cursor() {
                    self.enter();
                } else {
                    self.set_focus(Focus::Parent);
                    self.select(index);
                }
            }
            Focus::List => {
                self.set_focus(Focus::List);
                if index == self.selected() {
                    self.open_selected();
                } else {
                    self.select(index);
                }
                self.start_row_drag(index);
            }
            // The preview has no rows. A click gives it the focus.
            Focus::Preview => self.set_focus(Focus::Preview),
        }
    }

    /// Handles a click on a day of a grid of days. The first click selects
    /// the day, and a click on the selected day opens the view with more
    /// detail. The grid has the focus after the click.
    pub fn click_day(&mut self, clicked: Date) {
        self.set_focus(Focus::List);
        if self.grid_day() == Some(clicked) {
            self.zoom_in();
        } else {
            self.select_day(clicked);
        }
    }

    /// Returns the list and the line of the selected task. Returns `None`
    /// if the selected row is not a task.
    pub fn current_task(&self) -> Option<(ListKind, usize)> {
        match self.current()?.kind {
            RowKind::Task(kind, index) => Some((kind, index)),
            _ => None,
        }
    }

    /// Returns the selected task for the pomodoro timer. `cairn-core` makes
    /// the text of the timer from it, the same text for every front end.
    pub fn current_task_line(&self) -> Option<Task> {
        let (kind, index) = self.current_task()?;
        let entry = self.vault.entry(TaskRef::new(kind, index))?;
        Some(entry.task.clone())
    }

    /// Returns the text of a task without its markers, for the question
    /// before a delete. Returns `None` if the list has no task at that
    /// position.
    pub fn task_text(&self, kind: ListKind, index: usize) -> Option<String> {
        let task = self.vault.list(kind).file().get(index)?;
        Some(task.body().trim().to_string())
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = Focus::List;
        self.detail_selected = 0;
        self.selection_lost = false;
        self.preview_scroll = 0;
        self.list_scroll = None;
        self.message.clear();
        self.refresh();
    }

    /// Moves to the tab at the right, and from the last tab to the first.
    pub fn next_tab(&mut self) {
        self.set_tab(cycle(&Tab::ALL, self.tab, 1));
    }

    /// Moves to the tab at the left, and from the first tab to the last.
    pub fn previous_tab(&mut self) {
        self.set_tab(cycle(&Tab::ALL, self.tab, -1));
    }

    /// Selects a row of the pane that has the focus. A position after the
    /// last row selects the last row.
    pub fn select(&mut self, index: usize) {
        self.selection_lost = false;
        match self.focus {
            Focus::Parent => self.parent_cursor = clamp_row(index, self.parent_rows.len()),
            Focus::List => self.select_list(index),
            Focus::Preview => self.scroll_preview_to(index),
            Focus::Detail => {
                self.detail_selected = clamp_row(index, self.detail_rows.len());
                self.settle_detail();
            }
        }
    }

    /// Selects a row of the list. The details pane then shows another
    /// thing, so its selection starts again at the top.
    fn select_list(&mut self, index: usize) {
        self.selection_lost = false;
        self.selected[self.tab.index()] = clamp_row(index, self.rows.len());
        self.detail_rows = self.build_detail_rows();
        self.detail_selected = 0;
        self.preview_scroll = 0;
        // The list follows the selection again.
        self.list_scroll = None;
    }

    /// Moves the selection of the pane that has the focus down by `delta`
    /// rows, or up for a negative number. The selection stops at the first
    /// row and at the last row.
    pub fn move_by(&mut self, delta: isize) {
        self.selection_lost = false;
        if self.focus == Focus::List {
            let target = self.selected().saturating_add_signed(delta);
            self.select_list(target);
            return;
        }
        // The preview has no rows, so the keys scroll it.
        if self.focus == Focus::Preview {
            self.scroll_preview(delta);
            return;
        }
        if self.focus == Focus::Parent {
            let target = self.parent_cursor().saturating_add_signed(delta);
            self.select(target);
            return;
        }
        // In the details pane, the selection steps over the titles.
        let rows = &self.detail_rows;
        let step = delta.signum();
        let mut left = delta.unsigned_abs();
        let mut index = self.detail_selected();
        let mut target = index;
        while left > 0 {
            let Some(next) = index
                .checked_add_signed(step)
                .filter(|next| *next < rows.len())
            else {
                break;
            };
            index = next;
            if !rows[index].kind.is_text() {
                target = index;
                left -= 1;
            }
        }
        self.detail_selected = target;
    }

    /// Selects the first row of the pane that has the focus. No key does
    /// this. The tests use it to set up a selection.
    #[cfg(test)]
    pub fn select_first(&mut self) {
        self.select(0);
    }

    /// Selects the last row of the pane that has the focus. No key does
    /// this. The tests use it to set up a selection.
    #[cfg(test)]
    pub fn select_last(&mut self) {
        self.select(usize::MAX);
    }

    /// Returns true if a row matches the filter. A task matches as it does
    /// for `cairn task list`. Another row matches if its line contains
    /// every word of the filter.
    fn matches_filter(&self, filter: &Filter, row: &Row) -> bool {
        if let RowKind::Task(kind, index) = &row.kind
            && let Some(task) = self.vault.list(*kind).file().get(*index)
        {
            let entry = Entry {
                list: *kind,
                index: *index,
                task,
            };
            return filter.matches(&entry);
        }
        // The titles of the review stay, so that the rows keep their place.
        if row.kind.is_text() {
            return true;
        }
        has_every_word(&row.text, &self.filter)
    }

    /// Returns the lines of the details pane, as text. The tests compare
    /// the text. The drawing uses the rows, which have styles.
    #[cfg(test)]
    pub fn detail(&self) -> Vec<String> {
        self.detail_rows
            .iter()
            .map(|row| row.text.clone())
            .collect()
    }

    /// Returns the rows of the details pane for the selected row of the
    /// list. A row is a title, or a task, a note, a folder, or a project
    /// that a person can select and work on.
    pub fn detail_rows(&self) -> &[Row] {
        &self.detail_rows
    }

    /// Builds the rows of the details pane, see [`App::detail_rows`].
    fn build_detail_rows(&self) -> Vec<Row> {
        // A grid has no selected row. Its details pane shows the selected
        // day.
        if let Some(day) = self.grid_day() {
            return self.day_rows(day);
        }
        match self.list_row().map(|row| &row.kind) {
            Some(RowKind::Task(kind, index)) => match self.vault.list(*kind).file().get(*index) {
                Some(task) => self.task_detail(*kind, *index, task),
                None => Vec::new(),
            },
            Some(RowKind::Project(name)) => self.project_detail(name),
            Some(RowKind::Note(index)) => match self.notes.notes().get(*index) {
                Some(note) => self.note_detail(note),
                None => Vec::new(),
            },
            Some(RowKind::Heading | RowKind::Indented | RowKind::Title) => Vec::new(),
            Some(RowKind::Folder(path)) => self.folder_detail(path),
            None => vec![heading("Nothing here.".to_string())],
        }
    }

    /// Returns the row of a note, with its id and its label.
    fn note_row(&self, note: &Note) -> Row {
        let position = self
            .notes
            .notes()
            .iter()
            .position(|other| std::ptr::eq(other, note));
        Row {
            text: note_text(note),
            // Every note comes from the note index, so it has a position.
            kind: position.map_or(RowKind::Heading, RowKind::Note),
            lead: 0,
        }
    }

    /// Builds the rows of the tab again and keeps the selection in range.
    fn refresh(&mut self) {
        let mut rows = match self.tab {
            Tab::Inbox => task_rows(&self.vault.entries_in(ListKind::Inbox)),
            Tab::Next => task_rows(&self.vault.next_actions(self.today)),
            Tab::Agenda => match self.view {
                AgendaView::Schedule => self.agenda_rows(),
                AgendaView::Day => self.day_rows(self.day),
                AgendaView::Week => self.week_rows(self.day),
                // A grid has no rows. The keys move the selected day.
                AgendaView::Month | AgendaView::Year => Vec::new(),
            },
            Tab::Review => self.review_rows(),
            Tab::Projects => self.project_rows(),
            // A filter looks in every folder, so it shows one list of notes.
            Tab::Notes if !self.filter.is_empty() => (0..self.notes.notes().len())
                .map(|index| self.item_row(&Item::Note(index)))
                .collect(),
            Tab::Notes => {
                // A reload can remove the folder. Show the nearest folder
                // above it that is still on disk or still has notes, or the
                // home folder. An empty folder on disk stays.
                let nearest =
                    browse::nearest_existing(self.notes.notes(), &self.folders, &self.folder);
                if nearest != self.folder {
                    self.folder = nearest.to_string();
                }
                self.folder_rows(&self.folder)
            }
        };
        if !self.filter.is_empty() {
            let mut filter = Filter::from_query(&self.filter);
            // The tab decides if it shows completed tasks. The filter only
            // selects by the words.
            filter.show = Show::All;
            rows.retain(|row| self.matches_filter(&filter, row));
        }
        self.rows = rows;
        // Keep the selections in range. The selected row of the details
        // pane stays near its place, so that an action on it does not move
        // the selection to the top.
        self.selected[self.tab.index()] = clamp_row(self.selected(), self.rows.len());
        self.detail_rows = self.build_detail_rows();
        self.parent_rows = self.build_parent_rows();
        self.settle_detail();
    }

    /// Returns the colors and the styles.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Sets the colors and the styles, from the settings.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Returns the rows of the weekly review: a title with a count for each
    /// group, and the tasks or the projects of the group below it.
    fn review_rows(&self) -> Vec<Row> {
        let Some(review) = self.vault.review(self.today) else {
            return Vec::new();
        };
        let section_rows = |section: &Section<'_>| {
            let mut rows = vec![title(format!(
                "{}: {}",
                section.kind.title(),
                section.entries.len()
            ))];
            rows.extend(task_rows(&section.entries).into_iter().map(indented));
            rows
        };
        let mut rows: Vec<Row> = review.sections.iter().flat_map(section_rows).collect();
        rows.push(title(format!(
            "Projects with no next action: {}",
            review.stalled_projects.len()
        )));
        for name in &review.stalled_projects {
            rows.push(indented(Row {
                text: format!("{PROJECT_PREFIX}{name}"),
                kind: RowKind::Project((*name).to_string()),
                lead: 0,
            }));
        }
        rows.extend(section_rows(&review.done));
        rows
    }

    fn project_rows(&self) -> Vec<Row> {
        self.vault
            .project_summaries(self.today)
            .into_iter()
            .map(|summary| Row {
                text: format!("{PROJECT_PREFIX}{summary}"),
                kind: RowKind::Project(summary.name.to_string()),
                lead: 0,
            })
            .collect()
    }

    fn task_detail(&self, kind: ListKind, index: usize, task: &Task) -> Vec<Row> {
        // A line of text with a label before it.
        let field = |label: &str, value: String| labeled(label, &value, RowKind::Heading);
        let mut rows = vec![
            heading(task.body().trim().to_string()),
            heading(String::new()),
            field("list", task_ref(kind, index)),
        ];
        if let Some(priority) = task.priority() {
            rows.push(field("priority", priority.to_string()));
        }
        // A project is a row that a person can select, to go to the
        // project.
        for name in task.projects() {
            rows.push(labeled(
                "project",
                &format!("{PROJECT_PREFIX}{name}"),
                RowKind::Project(name.to_string()),
            ));
        }
        let contexts = prefixed(&task.contexts(), CONTEXT_PREFIX);
        if !contexts.is_empty() {
            rows.push(field("contexts", contexts));
        }
        if let Some(due) = task.due() {
            let days = relative_day(self.today.days_until(due));
            rows.push(field("due", format!("{due} ({days})")));
        }
        if let Some(created) = task.creation_date() {
            rows.push(field("created", created.to_string()));
        }
        let tags: Vec<String> = task
            .tags()
            .iter()
            .map(|(key, value)| format!("{key}:{value}"))
            .collect();
        if !tags.is_empty() {
            rows.push(field("tags", tags.join(" ")));
        }
        // The note of the task is a row too, to go to the note.
        if let Some(note) = task.note_id().and_then(|id| self.notes.resolve(id)) {
            let row = self.note_row(note);
            rows.push(labeled("note", &row.text, row.kind));
        }
        rows
    }

    /// Returns the rows of the details of a project: its open tasks and
    /// its notes. The keys for a task work on a task row.
    fn project_detail(&self, name: &str) -> Vec<Row> {
        let mut rows = vec![
            title(format!("{PROJECT_PREFIX}{name}")),
            heading(String::new()),
        ];
        for entry in self.vault.open_in_project(name) {
            let lead = format!("{}  ", task_ref(entry.list, entry.index));
            rows.push(Row {
                lead: lead.len(),
                text: format!("{lead}{}", entry.task.body().trim()),
                kind: RowKind::Task(entry.list, entry.index),
            });
        }
        let notes = self.notes.of_project(&self.vault, name);
        if !notes.is_empty() {
            rows.push(heading(String::new()));
            rows.push(title(format!("Notes ({})", notes.len())));
            for note in notes {
                rows.push(indented(self.note_row(note)));
            }
        }
        rows
    }

    /// Returns true if the details pane has a row that a person can select.
    pub fn can_focus_detail(&self) -> bool {
        self.detail_rows.iter().any(|row| !row.kind.is_text())
    }
}

/// Returns the item `step` places after `current` in `all`, or before it
/// for a negative step. After the last item comes the first again. An item
/// that is not in `all` counts as the first. `all` must not be empty.
pub(crate) fn cycle<T: Copy + PartialEq>(all: &[T], current: T, step: isize) -> T {
    let count = all.len();
    let position = all.iter().position(|item| *item == current).unwrap_or(0);
    all[(position + count).saturating_add_signed(step) % count]
}

/// The setup that the tests of the interface share.
#[cfg(test)]
pub mod testing {
    use cairn_core::date::LocalTime;
    use cairn_core::{Date, MemoryStorage, Rules, Storage};

    use super::App;

    /// The day that the tests of the interface run on.
    pub fn today() -> Date {
        Date::new(2026, 11, 27).unwrap()
    }

    /// A time of day on `today()`.
    pub fn at(hour: u32, minute: u32) -> LocalTime {
        LocalTime::new(today(), hour, minute).unwrap()
    }

    /// Loads the interface from the files of a storage, on `today()`.
    pub fn load<S: Storage + ?Sized>(storage: &S) -> App {
        App::load(storage, Rules::standard(), today()).unwrap()
    }

    /// Loads the interface from these files.
    pub fn app_with(files: &[(&str, &str)]) -> App {
        load(&MemoryStorage::with_files(files))
    }
}

#[cfg(test)]
mod tests;
