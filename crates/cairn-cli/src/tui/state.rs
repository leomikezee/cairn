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

use cairn_core::pomodoro::{self, read_log, Session};
use cairn_core::storage::SEPARATOR;
use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX};
use cairn_core::{
    Date, Entry, Filter, ListKind, Note, NoteIndex, Rules, Section, Show, Storage, Task, Vault,
};
use ratatui::text::Line;
use tui_input::Input;

use crate::app::{task_ref, CliResult};

mod actions;
mod agenda;
mod layout;
mod notes;
mod rows;

use self::rows::{
    clamp_row, heading, indented, note_text, prefixed, relative_day, task_rows, title,
};
pub use self::rows::{Row, RowKind};
use super::browse::{self, Item};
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
    /// The first column of the Notes tab: the folder above the shown
    /// folder.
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
    today: Date,
    tab: Tab,
    /// The selected row of each tab, so a tab keeps its place.
    selected: [usize; Tab::ALL.len()],
    rows: Vec<Row>,
    mode: Mode,
    /// The template chosen in [`Mode::PickTemplate`], waiting for a note
    /// title in [`Prompt::NewNoteFromTemplate`].
    pending_template: Option<String>,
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
    /// file names. `None` for the built-in preview.
    external_preview: Option<Vec<Line<'static>>>,
    /// The first row that the list shows, after the mouse wheel scrolled
    /// the list away from the selected row. `None` while the list follows
    /// the selection.
    list_scroll: Option<usize>,
    /// The places of the lines between the panes.
    splits: Splits,
    /// The line that the mouse drags, while a button is down on it.
    drag: Option<Divider>,
    /// The scrollbar that the mouse drags, while a button is down on it.
    bar_drag: Option<Bar>,
    /// The task that the mouse drags to another place of its list, while a
    /// button is down on it: the row where the drag started, and the row
    /// under the mouse.
    row_drag: Option<(usize, usize)>,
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
    /// A pomodoro timer is stored: a phase runs, or is over and not yet
    /// logged. The bottom rows then offer to stop it.
    timer: bool,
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
            pending_template: None,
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
            // Without a screen, the text of the note is the only limit.
            preview_limit: usize::MAX,
            external_preview: None,
            list_scroll: None,
            splits: Splits::default(),
            drag: None,
            bar_drag: None,
            row_drag: None,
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

    /// Sets the number of rows that the help screen can scroll down. The
    /// screen sets it for each drawing, because it depends on the size of
    /// the terminal.
    pub fn set_help_limit(&mut self, limit: usize) {
        self.help_limit = limit;
        self.help_scroll = self.help_scroll.min(limit);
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
        if prompt == Prompt::NewNoteFromTemplate {
            if let Some(template) = &self.pending_template {
                return format!("new note ({template})");
            }
        }
        prompt.label().to_string()
    }

    /// Reads the vault again, for changes that another program made. If a
    /// file cannot be read, the interface keeps everything that it shows.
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
        let sessions = read_log(storage)?;
        let kept = self.kept_selection();
        self.vault = vault;
        self.notes = notes;
        self.sessions = sessions;
        let lost = self.refresh_after_reload(kept);
        self.message = if lost { SELECTION_LOST } else { "reloaded" }.to_string();
        Ok(())
    }

    /// Reads the parts of the vault that another program changed, after a
    /// report from the file watcher. `lists` is true for a change of a todo
    /// file, and `notes` is true for a change of a note. After a write of
    /// the interface itself, the lists on disk are the lists in memory.
    /// This function then keeps the rows and says nothing. If a file cannot
    /// be read, the interface keeps everything that it shows.
    pub fn reload_changed<S: Storage + ?Sized>(
        &mut self,
        storage: &S,
        lists: bool,
        notes: bool,
    ) -> CliResult<()> {
        // Read every part before the first assignment, as `reload` does.
        let kept = self.kept_selection();
        let read_lists = if lists {
            let on_disk = Vault::load(storage)?.with_rules(self.vault.rules().clone());
            Some((read_log(storage)?, on_disk))
        } else {
            None
        };
        let read_notes = if notes {
            Some(NoteIndex::load(storage)?)
        } else {
            None
        };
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
        if let Some(index) = read_notes {
            self.notes = index;
            changed = true;
        }
        if changed {
            let lost = self.refresh_after_reload(kept);
            self.message = if lost {
                SELECTION_LOST
            } else {
                RELOADED_AFTER_CHANGE
            }
            .to_string();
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
                let task = self.vault.list(kind).file().get(*index)?;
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
                        let task = self.vault.list(list).file().get(*index)?;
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
    /// If the selected task or note is gone, no row takes its place: the
    /// keys for a task or a note do nothing until the person selects a row
    /// again. Returns true in that case.
    fn refresh_after_reload(&mut self, kept: KeptSelection) -> bool {
        // A drag holds positions of rows too. They are not right any more.
        self.row_drag = None;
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
            let rows = self.detail_rows();
            match self.find_kept(&rows, kept) {
                Some(position) => self.detail_selected = position,
                None => lost |= kept.is_target(),
            }
            self.settle_detail();
        }
        self.selection_lost = lost;
        lost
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
    /// the list, or a row of the details pane. The keys for a task work on
    /// this row.
    pub fn current(&self) -> Option<Row> {
        if self.selection_lost {
            return None;
        }
        match self.focus {
            Focus::Parent => self.parent_rows().into_iter().nth(self.parent_cursor()),
            Focus::List => self.list_row().cloned(),
            // The preview has no rows.
            Focus::Preview => None,
            Focus::Detail => self.detail_rows().into_iter().nth(self.detail_selected()),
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
        if self.focus == Focus::Parent && self.parent_rows().is_empty() {
            self.focus = Focus::List;
        }
        if self.focus != Focus::Detail {
            return;
        }
        let rows = self.detail_rows();
        let selectable = |index: &usize| rows.get(*index).is_some_and(|row| !row.kind.is_text());
        let from = clamp_row(self.detail_selected, rows.len());
        let found = (0..=from)
            .rev()
            .find(selectable)
            .or_else(|| (from..rows.len()).find(selectable));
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
        if !self.parent_rows().is_empty() {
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

    /// Gives the focus to the next pane of the round.
    pub fn toggle_focus(&mut self) {
        self.cycle_focus(1);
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
        let count = panes.len();
        let position = panes
            .iter()
            .position(|pane| *pane == self.focus)
            .unwrap_or(0);
        let next = (position + count).saturating_add_signed(step) % count;
        self.set_focus(panes[next]);
    }

    /// Returns the pane at the left of the pane that has the focus, for a
    /// step of -1, or at its right, for 1. `None` if no pane that can have
    /// the focus is there.
    ///
    /// The panes stand in three columns: the folder above, in the Notes
    /// tab; the list; and the preview of a note above the details. To the
    /// right of the list, the preview comes before the details.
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
        clamp_row(self.parent_cursor, self.parent_rows().len())
    }

    /// Opens the selected row of the first column of the Notes tab: a
    /// folder becomes the shown folder, and a note becomes the selected
    /// note of the folder above. The list has the focus after it.
    fn open_parent_row(&mut self) {
        let Some(row) = self.current() else {
            return;
        };
        match row.kind {
            RowKind::Folder(path) => {
                self.focus = Focus::List;
                self.folder = path;
                self.selected[self.tab.index()] = 0;
                self.message.clear();
                self.refresh();
            }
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

    /// Scrolls the preview of a note to a line. The preview stops at its
    /// last line. A drag of its scrollbar uses it.
    pub fn scroll_preview_to(&mut self, line: usize) {
        let lines = match &self.external_preview {
            // The lines that another program printed.
            Some(lines) => lines.len(),
            // The header, one empty line, and the text.
            None => {
                let header = self.preview_header().map_or(0, |lines| lines.len());
                let body = self.preview_body().map_or(0, |text| text.lines().count());
                header + 1 + body
            }
        };
        let last = lines.saturating_sub(1);
        // The screen knows how many rows do not fit in the pane, and the
        // preview does not scroll past them.
        self.preview_scroll = line.min(last).min(self.preview_limit);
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
    /// screen sets it for each drawing.
    pub fn set_external_preview(&mut self, lines: Option<Vec<Line<'static>>>) {
        self.external_preview = lines;
    }

    /// Returns the number of rows that the preview of a note can scroll
    /// down, as the last drawing of the screen set it.
    pub fn preview_limit(&self) -> usize {
        self.preview_limit
    }

    /// Sets the number of rows that the preview of a note can scroll down.
    /// The screen sets it for each drawing, because it depends on the size
    /// of the pane.
    pub fn set_preview_limit(&mut self, limit: usize) {
        self.preview_limit = limit;
        self.preview_scroll = self.preview_scroll.min(limit);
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
        clamp_row(self.detail_selected, self.detail_rows().len())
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
            self.toggle_focus();
        } else if self.grid_day().is_some() {
            self.zoom_in();
        } else if matches!(
            self.list_row().map(|row| &row.kind),
            Some(RowKind::Folder(_))
        ) {
            self.open_selected();
        } else {
            // The next pane is the preview of a note, or the details.
            self.toggle_focus();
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
                let folder = note
                    .path
                    .rsplit_once(SEPARATOR)
                    .map_or(browse::HOME, |(folder, _)| folder)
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
                let wanted = RowKind::Project(name);
                if let Some(position) = self.rows.iter().position(|row| row.kind == wanted) {
                    self.select_list(position);
                }
            }
            RowKind::Task(..) | RowKind::Heading | RowKind::Title => {}
        }
    }

    /// Opens a folder in the Notes tab and selects a row of it. A filter
    /// would show one list of notes and no folders, so the filter goes.
    fn show_in_notes(&mut self, folder: String, wanted: &RowKind) {
        self.focus = Focus::List;
        self.filter.clear();
        self.folder = folder;
        self.set_tab(Tab::Notes);
        if let Some(position) = self.rows.iter().position(|row| row.kind == *wanted) {
            self.select_list(position);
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

    /// Returns the text of the selected task for the pomodoro timer, as
    /// [`pomodoro::task_text`] makes it for every front end.
    pub fn current_task_text(&self) -> Option<String> {
        let (kind, index) = self.current_task()?;
        let task = self.vault.list(&kind).file().get(index)?;
        Some(pomodoro::task_text(task))
    }

    /// Returns the text of a task without its markers, such as the
    /// question before a delete shows. Returns `None` if the list has no
    /// task at that position.
    pub fn task_text(&self, kind: &ListKind, index: usize) -> Option<String> {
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
        let next = (self.tab.index() + 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[next]);
    }

    /// Moves to the tab at the left, and from the first tab to the last.
    pub fn previous_tab(&mut self) {
        let previous = (self.tab.index() + Tab::ALL.len() - 1) % Tab::ALL.len();
        self.set_tab(Tab::ALL[previous]);
    }

    /// Selects a row of the pane that has the focus. A position after the
    /// last row selects the last row.
    pub fn select(&mut self, index: usize) {
        self.selection_lost = false;
        match self.focus {
            Focus::Parent => self.parent_cursor = clamp_row(index, self.parent_rows().len()),
            Focus::List => self.select_list(index),
            Focus::Preview => self.scroll_preview_to(index),
            Focus::Detail => {
                self.detail_selected = clamp_row(index, self.detail_rows().len());
                self.settle_detail();
            }
        }
    }

    /// Selects a row of the list. The details pane then shows another
    /// thing, so its selection starts again at the top.
    fn select_list(&mut self, index: usize) {
        self.selection_lost = false;
        self.selected[self.tab.index()] = clamp_row(index, self.rows.len());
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
        let rows = self.detail_rows();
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
        if row.kind.is_text() {
            return true;
        }
        let line = row.text.to_lowercase();
        self.filter
            .split_whitespace()
            .all(|word| line.contains(&word.to_lowercase()))
    }

    /// Returns the lines of the details pane, as text. The tests compare
    /// the text. The drawing uses the rows, which have styles.
    #[cfg(test)]
    pub fn detail(&self) -> Vec<String> {
        self.detail_rows().into_iter().map(|row| row.text).collect()
    }

    /// Returns the rows of the details pane for the selected row of the
    /// list. A row is a title, or a task, a note, a folder, or a project
    /// that a person can select and work on.
    pub fn detail_rows(&self) -> Vec<Row> {
        // A grid has no selected row. Its details pane shows the selected
        // day.
        if let Some(day) = self.grid_day() {
            return self.day_rows(day);
        }
        match self.list_row().map(|row| &row.kind) {
            Some(RowKind::Task(kind, index)) => match self.vault.list(kind).file().get(*index) {
                Some(task) => self.task_detail(kind, *index, task),
                None => Vec::new(),
            },
            Some(RowKind::Project(name)) => self.project_detail(name),
            Some(RowKind::Note(index)) => match self.notes.notes().get(*index) {
                Some(note) => self.note_detail(note),
                None => Vec::new(),
            },
            Some(RowKind::Heading | RowKind::Title) => Vec::new(),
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
        }
    }

    /// Builds the rows of the tab again and keeps the selection in range.
    fn refresh(&mut self) {
        let mut rows = match self.tab {
            Tab::Inbox => task_rows(&self.vault.entries_in(&ListKind::Inbox)),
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
                // above it that still has notes, or the home folder.
                while browse::items(self.notes.notes(), &self.folder).is_empty() {
                    match browse::parent(&self.folder) {
                        Some(above) => self.folder = above.to_string(),
                        None if self.folder != browse::HOME => {
                            self.folder = browse::HOME.to_string();
                        }
                        None => break,
                    }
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

    /// Returns the keys of the tag for a due date, from the settings.
    pub fn due_keys(&self) -> &[String] {
        &self.vault.rules().tags.due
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
            })
            .collect()
    }

    fn task_detail(&self, kind: &ListKind, index: usize, task: &Task) -> Vec<Row> {
        let keys = &self.vault.rules().tags;
        let field = |label: &str, value: String| format!("{label:<9} {value}");
        let mut rows = vec![
            heading(task.body().trim().to_string()),
            heading(String::new()),
            heading(field("list", task_ref(kind, index))),
        ];
        if let Some(priority) = task.priority(keys) {
            rows.push(heading(field("priority", priority.to_string())));
        }
        // A project is a row that a person can select, to go to the
        // project.
        for name in task.projects() {
            rows.push(Row {
                text: field("project", format!("{PROJECT_PREFIX}{name}")),
                kind: RowKind::Project(name.to_string()),
            });
        }
        let contexts = prefixed(&task.contexts(), CONTEXT_PREFIX);
        if !contexts.is_empty() {
            rows.push(heading(field("contexts", contexts)));
        }
        if let Some(due) = task.due(keys) {
            let days = relative_day(self.today.days_until(due));
            rows.push(heading(field("due", format!("{due} ({days})"))));
        }
        if let Some(created) = task.creation_date() {
            rows.push(heading(field("created", created.to_string())));
        }
        let tags: Vec<String> = task
            .tags()
            .iter()
            .map(|(key, value)| format!("{key}:{value}"))
            .collect();
        if !tags.is_empty() {
            rows.push(heading(field("tags", tags.join(" "))));
        }
        // The note of the task is a row too, to go to the note.
        if let Some(note) = task.note_id(keys).and_then(|id| self.notes.resolve(id)) {
            let row = self.note_row(note);
            rows.push(Row {
                text: field("note", row.text),
                kind: row.kind,
            });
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
            rows.push(Row {
                text: format!(
                    "{}  {}",
                    task_ref(entry.list, entry.index),
                    entry.task.body().trim()
                ),
                kind: RowKind::Task(*entry.list, entry.index),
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
        self.detail_rows().iter().any(|row| !row.kind.is_text())
    }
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
        // The Notes tab starts in the folder of the notes.
        app.set_tab(Tab::Notes);
        assert_eq!(app.folder(), "notes");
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

        // Each tab keeps its own selected row.
        app.select_first();
        app.next_tab();
        assert_eq!(app.tab(), Tab::Agenda);
        assert_eq!(app.selected(), 0);
        app.select(1);
        app.previous_tab();
        assert_eq!(app.tab(), Tab::Next);
        assert_eq!(app.selected(), 0);
        app.set_tab(Tab::Agenda);
        assert_eq!(app.selected(), 1);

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
        // The completed task moved to the archive, so the next task is on
        // the first line now.
        assert_eq!(
            texts(&app),
            vec!["todo:1  Order tiles +kitchen note:202611271030"]
        );
        let text = todo(&storage);
        assert!(text.starts_with("Order tiles"), "{text}");
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 Call Bob @phone due:2026-11-28 pri:A\n"
        );

        // A row that is not a task changes nothing.
        app.set_tab(Tab::Notes);
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);
        assert_eq!(storage.read("todo.txt").unwrap().unwrap(), text);
    }

    #[test]
    fn the_journal_note_is_for_the_day_of_the_view_or_for_today() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The Next tab has no day, so the note is for today.
        assert_eq!(
            app.journal_note(&mut storage).unwrap(),
            "journal/2026-11-27.md"
        );
        assert_eq!(
            storage.read("journal/2026-11-27.md").unwrap().as_deref(),
            Some("# 2026-11-27\n")
        );

        // The schedule of the Agenda tab has no day either.
        app.set_tab(Tab::Agenda);
        assert_eq!(
            app.journal_note(&mut storage).unwrap(),
            "journal/2026-11-27.md"
        );
        // A dated view has a day, and the note is for that day.
        app.set_view(AgendaView::Day);
        app.move_day(3);
        assert_eq!(
            app.journal_note(&mut storage).unwrap(),
            "journal/2026-11-30.md"
        );
        assert!(storage.exists("journal/2026-11-30.md").unwrap());
    }

    #[test]
    fn a_task_moves_to_the_list_that_a_person_names() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The selected task is the first task of the todo list.
        app.ask_move();
        assert!(matches!(app.mode(), Mode::MoveTo(ListKind::Todo, 0)));
        app.move_to_list(&mut storage, ListKind::Inbox).unwrap();
        assert!(matches!(app.mode(), Mode::Normal));
        assert_eq!(app.message, "moved to inbox:3");
        assert_eq!(
            storage.read("inbox.txt").unwrap().unwrap(),
            "An idea\nAnother idea\n(A) Call Bob @phone due:2026-11-28\n"
        );
        assert!(!todo(&storage).contains("Call Bob"));

        // A person can leave the question without a move.
        let before = storage.clone();
        app.ask_move();
        app.cancel();
        assert!(matches!(app.mode(), Mode::Normal));
        assert_eq!(storage, before);

        // The list that the task is in is not a place to move it to.
        app.ask_move();
        app.move_to_list(&mut storage, ListKind::Todo).unwrap();
        assert_eq!(app.message, "the task is already in that list");
        assert_eq!(storage, before);
    }

    #[test]
    fn archiving_moves_the_completed_tasks_to_the_archive() {
        let mut storage = storage();
        // A person completed this task in an editor, so it is still in the
        // todo list.
        let text = format!("x 2026-11-26 Paid the bill\n{}", todo(&storage));
        storage.write("todo.txt", &text).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        assert_eq!(app.unarchived(), 1);
        // A task that the interface completes goes to the archive at once.
        app.complete(&mut storage).unwrap();
        assert_eq!(app.unarchived(), 1);

        app.archive(&mut storage).unwrap();
        assert_eq!(app.message, "archived 1 completed tasks");
        assert_eq!(app.unarchived(), 0);
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 Call Bob @phone due:2026-11-28 pri:A\n\
             x 2026-11-26 Paid the bill\n"
        );
        assert!(!todo(&storage).contains("Paid the bill"));

        // With nothing to archive, the files stay as they are.
        let before = storage.clone();
        app.archive(&mut storage).unwrap();
        assert_eq!(app.message, "archived 0 completed tasks");
        assert_eq!(storage, before);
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
    fn editing_needs_a_selected_task() {
        let storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        app.ask(Prompt::Edit);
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
        // The Next tab shows the first two tasks of the todo list. The
        // first row has no row above it, so it does not move up.
        let before = todo(&storage);
        app.move_task(&mut storage, -1).unwrap();
        assert_eq!(todo(&storage), before);

        app.move_task(&mut storage, 1).unwrap();
        assert_eq!(app.message, "moved to todo:2");
        assert!(todo(&storage).starts_with("Order tiles +kitchen note:202611271030\n(A) Call Bob"));
        // The selection follows the task.
        assert_eq!(app.selected(), 1);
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
        // The filter stays in another tab.
        app.set_tab(Tab::Projects);
        assert_eq!(texts(&app), vec!["+kitchen  2 open, 1 next"]);

        // A row that is not a task matches by the words of its line.
        answer(&mut app, &mut storage, Prompt::Filter, "GROUT");
        app.set_tab(Tab::Notes);
        assert_eq!(texts(&app), vec!["grout  Grout"]);

        // Without the filter, the tab shows its folder again.
        assert!(app.clear_filter());
        assert_eq!(
            texts(&app),
            vec!["202611271030  Tile choices", "grout  Grout"]
        );
        assert!(!app.clear_filter());
    }

    #[test]
    fn esc_goes_back_one_level_and_never_quits() {
        let mut storage = MemoryStorage::with_files(&[
            ("todo.txt", "Call Bob\n"),
            ("notes/projects/plan.md", "# Plan\n\nTiles and grout.\n"),
            ("notes/idea.md", "# Idea\n"),
        ]);
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // In a folder of the Notes tab, with a filter, and with the focus
        // on the preview of a note.
        app.set_tab(Tab::Notes);
        assert_eq!(app.rows()[0].text, "projects/  (1)");
        app.open_selected();
        assert_eq!(app.folder(), "notes/projects");
        answer(&mut app, &mut storage, Prompt::Filter, "plan");
        app.set_focus(Focus::Preview);
        assert_eq!(app.focus(), Focus::Preview);

        // Each Esc goes back one level: the filter, the focus, the folder.
        assert!(app.back());
        assert_eq!(app.filter(), "");
        assert_eq!(app.focus(), Focus::Preview);
        assert!(app.back());
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes/projects");
        assert!(app.back());
        assert_eq!(app.folder(), "notes");
        // The folder above selects the folder that the tab came from.
        assert_eq!(app.rows()[app.selected()].text, "projects/  (1)");
        // With nothing left, Esc does nothing, and it does not quit.
        assert!(!app.back());
        assert!(!app.quit);

        // In another tab, the first Esc already has nothing to do.
        app.set_tab(Tab::Next);
        assert!(!app.back());
        assert!(!app.quit);
    }

    /// A storage where no note can be read.
    struct NoNotes(MemoryStorage);

    impl Storage for NoNotes {
        fn list(&self, dir: &str) -> cairn_core::Result<Vec<cairn_core::storage::DirEntry>> {
            self.0.list(dir)
        }

        fn read(&self, path: &str) -> cairn_core::Result<Option<String>> {
            if path.ends_with(".md") {
                return Err(cairn_core::Error::Storage(format!("cannot read {path}")));
            }
            self.0.read(path)
        }

        fn write(&mut self, path: &str, contents: &str) -> cairn_core::Result<()> {
            self.0.write(path, contents)
        }

        fn remove(&mut self, path: &str) -> cairn_core::Result<()> {
            self.0.remove(path)
        }
    }

    #[test]
    fn a_reload_that_fails_keeps_the_lists_and_the_rows() {
        let mut app = app();
        let before = texts(&app).join("\n");
        let mut changed = storage();
        changed.write("todo.txt", "Task from a phone\n").unwrap();
        let broken = NoNotes(changed);

        assert!(app.reload(&broken).is_err());
        assert_eq!(texts(&app).join("\n"), before);
        assert!(app.reload_changed(&broken, true, true).is_err());
        assert_eq!(texts(&app).join("\n"), before);

        // The rows still belong to the lists in memory. The write check
        // then stops an action on them.
        let mut storage = broken.0;
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, CHANGED_ON_DISK);
        assert_eq!(todo(&storage), "Task from a phone\n");
    }

    #[test]
    fn a_reload_keeps_the_selected_task_when_lines_move() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.move_by(1);
        assert_eq!(
            app.current().unwrap().text,
            "todo:2  Order tiles +kitchen note:202611271030"
        );

        // Another program adds a task above the selected task. The task is
        // one line down, and the selection goes with it.
        let before = todo(&storage);
        storage
            .write("todo.txt", &format!("Task from a phone\n{before}"))
            .unwrap();
        app.reload_changed(&storage, true, false).unwrap();
        assert_eq!(
            app.current().unwrap().text,
            "todo:3  Order tiles +kitchen note:202611271030"
        );
        // The key for a task acts on that task, and not on the task that
        // now has the old position.
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:3");

        // If another program removes the selected task, no task takes its
        // place: a key for a task does nothing until the person selects a
        // row again.
        storage.write("todo.txt", "Only task\n").unwrap();
        app.reload(&storage).unwrap();
        assert_eq!(app.message, SELECTION_LOST);
        assert_eq!(app.current(), None);
        let before = todo(&storage);
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);
        assert_eq!(todo(&storage), before);
        // A move of the selection, also by no row, selects a row again.
        app.move_by(0);
        assert_eq!(app.current().unwrap().text, "todo:1  Only task");
    }

    #[test]
    fn a_reload_keeps_the_selected_task_of_the_details_pane() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Projects);
        app.enter();
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

        // Another program adds a task of the project above the selected
        // task. The selection stays on the task, one line down.
        let before = todo(&storage);
        storage
            .write("todo.txt", &format!("Measure the wall +kitchen\n{before}"))
            .unwrap();
        app.reload_changed(&storage, true, false).unwrap();
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
        assert_eq!(app.message, RELOADED_AFTER_CHANGE);
    }

    #[test]
    fn a_reload_keeps_the_selected_note_by_its_path() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        app.select(1);
        assert_eq!(app.current().unwrap().text, "grout  Grout");

        // A new note comes before the selected note in the index, so the
        // position of the selected note changes.
        storage.write("notes/aaa.md", "# Aaa\n").unwrap();
        app.reload_changed(&storage, false, true).unwrap();
        assert_eq!(app.current().unwrap().text, "grout  Grout");
        assert_eq!(app.current_note_path().as_deref(), Some("notes/grout.md"));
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

        // The selected task is gone, so a second key does nothing. After
        // the person selects the task on the screen, the key works on the
        // lists as they are now.
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);
        assert_eq!(todo(&storage), "Task from a phone\n");
        app.select(0);
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:1");
        assert_eq!(todo(&storage), "");
        assert_eq!(
            storage.read("done.txt").unwrap().unwrap(),
            "x 2026-11-27 Task from a phone\n"
        );
    }

    #[test]
    fn the_review_tab_shows_each_group_below_its_title() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Review);
        assert_eq!(
            texts(&app),
            vec![
                "Inbox: 2",
                "  inbox:1  An idea",
                "  inbox:2  Another idea",
                "Completed, not archived: 0",
                "Overdue: 1",
                "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
                "Due in the next 7 days: 1",
                "  todo:1  (A) Call Bob @phone due:2026-11-28",
                "@waiting: 1",
                "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
                "@someday: 0",
                "t: 1",
                "  todo:4  Renew passport +travel t:2026-12-15",
                "Projects with no next action: 1",
                "  +travel",
                "Done in the last 7 days: 0",
            ]
        );

        // A title is not a task, and it has no details.
        assert_eq!(app.current_task(), None);
        assert!(app.detail().is_empty());
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);

        // The tasks of the inbox are rows of tasks, so `m` can process
        // them in the review.
        app.select(1);
        assert_eq!(app.current_task(), Some((ListKind::Inbox, 0)));

        // The actions work on a task of the review. A completed task moves
        // to the archive, so it is in the group of the last week and not in
        // the group to archive.
        app.select(5);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:3");
        let rows = texts(&app);
        assert_eq!(rows[3], "Completed, not archived: 0");
        assert_eq!(rows[4], "Overdue: 0");
        assert_eq!(rows[rows.len() - 2], "Done in the last 7 days: 1");
        assert!(
            rows[rows.len() - 1].starts_with("  done:1  x 2026-11-27 Quote"),
            "{rows:?}"
        );

        // The titles stay when a filter is set. The passport task is one
        // line up, because the completed task left the todo list.
        answer(&mut app, &mut storage, Prompt::Filter, "passport");
        let rows = texts(&app);
        assert!(rows.contains(&"Overdue: 0"), "{rows:?}");
        assert!(rows.contains(&"  todo:3  Renew passport +travel t:2026-12-15"));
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
        // The selected task is gone, and the message says so.
        assert_eq!(app.message, SELECTION_LOST);

        storage.write("notes/new.md", "# A new note\n").unwrap();
        app.set_tab(Tab::Notes);
        assert_eq!(app.rows().len(), 2);
        app.reload_changed(&storage, false, true).unwrap();
        assert_eq!(app.rows().len(), 3);
    }

    fn filed_notes() -> MemoryStorage {
        MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Call Bob due:2026-11-27\nPay rent due:2026-12-01\n",
            ),
            (
                "pomodoro.txt",
                "2026-11-27 09:00 25m Call Bob\n2026-11-27 09:25 5m phase:short-break\n",
            ),
            ("journal/2026-11-27.md", "# Friday\n\nA good day.\n"),
            ("notes/202611271030-tiles.md", "# Tiles\n"),
            ("notes/projects/kitchen/grout.md", "# Grout\n"),
            ("notes/projects/plan.md", "# Plan\n"),
        ])
    }

    #[test]
    fn the_notes_tab_walks_through_the_folders() {
        let storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        assert!(app.browser());
        // The tab opens in the folder of the notes. That folder is the top
        // of the tab, so it has no folder above it.
        assert_eq!(app.folder, "notes");
        assert_eq!(texts(&app), vec!["projects/  (2)", "202611271030  Tiles"]);
        assert!(app.parent_rows().is_empty());
        assert_eq!(app.parent_selected(), None);
        assert!(!app.has_folder_above());
        assert!(!app.can_go_up());
        app.go_up();
        assert_eq!(app.folder, "notes");

        // The details of a folder show its contents.
        assert_eq!(
            app.detail(),
            vec!["notes/projects/", "", "kitchen/  (1)", "plan  Plan"]
        );
        app.open_selected();
        assert_eq!(app.folder, "notes/projects");
        assert_eq!(texts(&app), vec!["kitchen/  (1)", "plan  Plan"]);
        // The first column shows the folder above, with this folder
        // selected.
        let above: Vec<String> = app.parent_rows().into_iter().map(|row| row.text).collect();
        assert_eq!(above, vec!["projects/  (2)", "202611271030  Tiles"]);
        assert_eq!(app.parent_selected(), Some(0));
        assert!(app.has_folder_above());

        // A note does not open as a folder.
        app.move_by(1);
        app.open_selected();
        assert_eq!(app.folder, "notes/projects");
        app.move_by(-1);
        app.open_selected();
        assert_eq!(app.folder, "notes/projects/kitchen");

        // The way up selects the folder that it comes from, and stops at
        // the top.
        app.go_up();
        assert_eq!(app.folder, "notes/projects");
        assert_eq!(app.selected(), 0);
        app.go_up();
        assert_eq!(app.folder, "notes");
        assert_eq!(app.selected(), 0);
        app.go_up();
        assert_eq!(app.folder, "notes");
    }

    #[test]
    fn the_journal_folder_has_no_folder_above_and_leads_back_to_the_notes() {
        let storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        // A link to a journal note opens the folder of the journal.
        app.show_in_notes("journal".to_string(), &RowKind::Note(0));
        assert_eq!(app.folder, "journal");
        assert_eq!(app.rows().len(), 1);
        // The journal is beside the notes, and not below them. The tab
        // shows no folder above it, and the way up goes to the notes.
        assert!(app.parent_rows().is_empty());
        assert!(!app.has_folder_above());
        assert!(app.can_go_up());
        app.go_up();
        assert_eq!(app.folder, "notes");
        assert_eq!(texts(&app), vec!["projects/  (2)", "202611271030  Tiles"]);
    }

    #[test]
    fn a_folder_that_is_gone_shows_the_folder_above_it() {
        let mut storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        app.open_selected();
        app.open_selected();
        assert_eq!(app.folder, "notes/projects/kitchen");
        storage.remove("notes/projects/kitchen/grout.md").unwrap();
        app.reload_changed(&storage, false, true).unwrap();
        assert_eq!(app.folder, "notes/projects");
        assert_eq!(texts(&app), vec!["plan  Plan"]);
    }

    #[test]
    fn the_ganzhi_calendar_moves_by_ganzhi_months_and_years() {
        let mut app = app();
        app.set_tab(Tab::Agenda);
        app.set_ganzhi(true);
        app.set_view(AgendaView::Month);
        assert_eq!(app.grid_day(), Some(today()));
        assert_eq!(
            app.detail()[0],
            "Friday 27 November 2026 (today) · 丙午年 己亥月 乙巳日 · 农历十月十九"
        );

        // The 10th 干支 month starts on 2026-11-07. The 27th is 20 days
        // after its first day. The next month starts on 2026-12-07, so the
        // same place in it is 2026-12-27.
        app.move_period(1);
        assert_eq!(app.grid_day(), Some(Date::new(2026, 12, 27).unwrap()));
        app.move_period(-1);
        assert_eq!(app.grid_day(), Some(today()));

        // A step in the year view moves to the same month and the same
        // place in the next 干支 year.
        app.set_view(AgendaView::Year);
        app.move_period(1);
        assert_eq!(app.grid_day(), Some(Date::new(2027, 11, 27).unwrap()));
        assert_eq!(
            app.detail()[0],
            "Saturday 27 November 2027 (in 365 days) · 丁未年 辛亥月 庚戌日 · 农历十月三十"
        );
        // A date outside the 干支 years still moves by a Gregorian month
        // and year.
        app.select_day(Date::new(1582, 1, 15).unwrap());
        app.set_view(AgendaView::Month);
        app.move_period(1);
        assert_eq!(app.grid_day(), Some(Date::new(1582, 2, 15).unwrap()));
        app.set_view(AgendaView::Year);
        app.move_period(1);
        assert_eq!(app.grid_day(), Some(Date::new(1583, 2, 15).unwrap()));
    }

    #[test]
    fn the_agenda_tab_has_five_views() {
        let storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The views belong to the Agenda tab only.
        app.cycle_view(1);
        assert_eq!(app.agenda_view(), None);
        app.set_tab(Tab::Agenda);
        assert_eq!(app.agenda_view(), Some(AgendaView::Schedule));
        assert_eq!(app.rows().len(), 2);
        assert_eq!(app.grid_day(), None);

        // The views go round. The year and the month are grids without
        // rows, and the details pane shows the selected day.
        app.cycle_view(-1);
        assert_eq!(app.agenda_view(), Some(AgendaView::Year));
        assert_eq!(app.grid_day(), Some(today()));
        assert!(app.rows().is_empty());
        app.zoom_in();
        assert_eq!(app.agenda_view(), Some(AgendaView::Month));
        assert_eq!(
            app.detail(),
            vec![
                "Friday 27 November 2026 (today)",
                "Due: 1",
                "  todo:1  Call Bob due:2026-11-27",
                "Done: 0",
                "Journal",
                "  Friday",
                "Pomodoro: 1 work sessions, 30 minutes",
                "  2026-11-27 09:00 25m Call Bob",
                "  2026-11-27 09:25 5m phase:short-break",
            ]
        );

        // A grid marks the days that have something. A note that is not
        // the journal note of a day is not in the calendar, and the task
        // that is due in December is not in this month.
        let first = Date::new(2026, 11, 1).unwrap();
        let last = Date::new(2026, 11, 30).unwrap();
        let items = app.month_items(first, last);
        assert_eq!(items.keys().copied().collect::<Vec<Date>>(), vec![today()]);
        assert_eq!(items[&today()], vec!["1 task", "# Friday", "1 pomodoro",]);

        app.move_day(1);
        assert_eq!(
            app.detail(),
            vec![
                "Saturday 28 November 2026 (tomorrow)",
                "Due: 0",
                "Done: 0",
                "Pomodoro: 0 work sessions, 0 minutes",
            ]
        );
        // A step is one month in the month view and one year in the year
        // view.
        app.move_day(-8);
        assert_eq!(app.grid_day(), Date::new(2026, 11, 20));
        app.move_period(1);
        assert_eq!(app.grid_day(), Date::new(2026, 12, 20));
        app.set_view(AgendaView::Year);
        assert_eq!(app.agenda_view(), Some(AgendaView::Year));
        app.move_period(-1);
        assert_eq!(app.grid_day(), Date::new(2025, 12, 20));
        app.go_today();
        assert_eq!(app.grid_day(), Some(today()));

        // From the year, the way in goes to the month and then to the day.
        app.zoom_in();
        app.zoom_in();
        assert_eq!(app.agenda_view(), Some(AgendaView::Day));
        assert_eq!(app.grid_day(), None);
        app.cycle_view(1);
        assert_eq!(app.agenda_view(), Some(AgendaView::Week));
    }

    #[test]
    fn a_day_of_the_month_grid_has_counts_and_projects() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Order tiles +kitchen due:2026-11-27\n\
                 Buy paint +garden +kitchen due:2026-11-27\n\
                 Call Bob due:2026-11-27\n\
                 Pay rent due:2026-11-28\n\
                 x 2026-11-27 Send invoice +work\n",
            ),
            (
                "pomodoro.txt",
                "2026-11-27 09:00 25m Order tiles\n\
                 2026-11-27 09:25 5m phase:short-break\n\
                 2026-11-27 09:30 25m Order tiles\n\
                 2026-11-28 10:00 5m phase:short-break\n",
            ),
        ]);
        let app = App::load(&storage, Config::default().rules(), today()).unwrap();
        let first = Date::new(2026, 11, 1).unwrap();
        let last = Date::new(2026, 11, 30).unwrap();
        let items = app.month_items(first, last);
        // A project shows once, on its own line. The day has the projects
        // of the tasks that are due and of the tasks that were completed. A
        // break is not a pomodoro.
        assert_eq!(
            items[&today()],
            vec![
                "3 tasks",
                "1 done",
                "+garden",
                "+kitchen",
                "+work",
                "2 pomodoros"
            ]
        );
        // A day without a project and without a work session has only its
        // number of tasks.
        let tomorrow = Date::new(2026, 11, 28).unwrap();
        assert_eq!(items[&tomorrow], vec!["1 task"]);
    }

    #[test]
    fn the_day_view_and_the_week_view_have_tasks_that_the_keys_work_on() {
        let mut storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Day);
        assert_eq!(
            texts(&app),
            vec![
                "Friday 27 November 2026 (today)",
                "Due: 1",
                "  todo:1  Call Bob due:2026-11-27",
                "Done: 0",
                "Journal",
                "  Friday",
                "Pomodoro: 1 work sessions, 30 minutes",
                "  2026-11-27 09:00 25m Call Bob",
                "  2026-11-27 09:25 5m phase:short-break",
            ]
        );
        // The view opens with the first task selected.
        assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:1");
        // The task moves from the tasks that are due to the tasks that
        // were completed on the day, and from the todo list to the archive.
        assert_eq!(app.rows()[1].text, "Due: 0");
        assert_eq!(app.rows()[2].text, "Done: 1");
        assert_eq!(
            app.rows()[3].text,
            "  done:1  x 2026-11-27 Call Bob due:2026-11-27"
        );
        // The journal note is a row, and the preview shows the note.
        app.select(5);
        let preview = app.preview().unwrap_or_default();
        assert_eq!(preview.first().map(String::as_str), Some("Friday"));
        assert_eq!(app.detail(), vec![NOTHING_RELATED]);

        // A step is one day in the day view.
        app.move_period(4);
        assert_eq!(
            texts(&app),
            vec![
                "Tuesday 1 December 2026 (in 4 days)",
                "Due: 1",
                "  todo:1  Pay rent due:2026-12-01",
                "Done: 0",
                "Pomodoro: 0 work sessions, 0 minutes",
            ]
        );
        assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));

        // The week view has each day from Monday to Sunday.
        app.set_view(AgendaView::Week);
        assert_eq!(
            texts(&app),
            vec![
                "Monday 30 November 2026 (in 3 days)",
                "Tuesday 1 December 2026 (in 4 days)",
                "  todo:1  Pay rent due:2026-12-01",
                "Wednesday 2 December 2026 (in 5 days)",
                "Thursday 3 December 2026 (in 6 days)",
                "Friday 4 December 2026 (in 7 days)",
                "Saturday 5 December 2026 (in 8 days)",
                "Sunday 6 December 2026 (in 9 days)",
            ]
        );
        assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
        // A step is one week in the week view. The task of the 27th is
        // completed, so the day has the completed task, its journal note,
        // and its sessions.
        app.move_period(-1);
        let rows = texts(&app);
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[0], "Monday 23 November 2026 (4 days ago)");
        assert_eq!(
            rows[4..8],
            [
                "Friday 27 November 2026 (today)",
                "  done:1  x 2026-11-27 Call Bob due:2026-11-27",
                "  # Friday",
                "  1 work sessions, 30 minutes",
            ]
        );
    }

    #[test]
    fn the_details_pane_has_rows_that_the_keys_work_on() {
        let mut storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The details of a task without a project and a note have no row
        // to select, so the pane does not take the focus.
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.message, "the details have nothing to select");

        // The details of a project have its tasks and its notes. The
        // selection starts on the first task and steps over the titles.
        app.set_tab(Tab::Projects);
        assert_eq!(app.current_task(), None);
        app.enter();
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.detail_selected(), 2);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));
        app.move_by(-1);
        assert_eq!(app.detail_selected(), 2);
        app.move_by(1);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
        // A task does not move in the details pane.
        app.move_task(&mut storage, -1).unwrap();
        assert!(app.message.contains("Inbox tab"), "{}", app.message);

        // The keys for a task work on the selected row of the pane. After
        // the task is gone from the pane, the selection is on the row
        // above it.
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:3");
        assert!(storage
            .read("done.txt")
            .unwrap()
            .unwrap()
            .contains("x 2026-11-27 Quote from Ann +kitchen"));
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

        // The last row is the note of the project. Enter goes to the note
        // in the Notes tab.
        app.select_last();
        assert_eq!(
            app.current().map(|row| row.text),
            Some("  202611271030  Tile choices".to_string())
        );
        app.enter();
        assert_eq!(app.tab(), Tab::Notes);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes");
        assert_eq!(
            app.current().map(|row| row.text),
            Some("202611271030  Tile choices".to_string())
        );

        // From a note, the next pane is its preview. The preview has no
        // rows, and the keys scroll it.
        app.enter();
        assert_eq!(app.focus(), Focus::Preview);
        assert_eq!(app.current(), None);
        app.move_by(2);
        assert_eq!(app.preview_scroll(), 2);
        // The pane after the preview has the things that belong to the
        // note, such as the notes that it links to. Enter follows a link.
        app.enter();
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("  Grout".to_string())
        );
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("grout  Grout".to_string())
        );

        // The details of a task have its project, and Enter goes to it.
        app.set_tab(Tab::Next);
        app.select(1);
        app.toggle_focus();
        assert_eq!(
            app.current().map(|row| row.text),
            Some("project   +kitchen".to_string())
        );
        app.enter();
        assert_eq!(app.tab(), Tab::Projects);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("+kitchen  1 open, 1 next".to_string())
        );
    }

    #[test]
    fn the_day_next_to_a_grid_has_tasks_that_the_keys_work_on() {
        let mut storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Month);
        // A grid has no rows, so the list has no task.
        assert_eq!(app.current_task(), None);
        app.toggle_focus();
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
        app.complete(&mut storage).unwrap();
        assert_eq!(app.message, "completed todo:1");
        // The completed task is a row of the day too, from the archive.
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("  done:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
        );
        // Another day gives the focus back to the grid.
        app.move_day(1);
        assert_eq!(app.focus(), Focus::List);
    }

    #[test]
    fn the_texts_of_the_tasks_start_in_one_column() {
        let lines: String = (1..=10).map(|number| format!("Task {number}\n")).collect();
        let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
        let app = App::load(&storage, Config::default().rules(), today()).unwrap();
        let rows = texts(&app);
        assert_eq!(rows[0], "todo:1   Task 1");
        assert_eq!(rows[8], "todo:9   Task 9");
        assert_eq!(rows[9], "todo:10  Task 10");
    }

    #[test]
    fn a_note_that_is_linked_in_two_ways_shows_once() {
        let storage = MemoryStorage::with_files(&[
            (
                "notes/202611271030-habits.md",
                "---\nid: \"202611271030\"\ntitle: Atomic Habits\naliases: [habits]\n---\n",
            ),
            (
                "notes/reading.md",
                "# Reading\n\n[[Atomic Habits]], [[202611271030]], and [[habits]].\n\
                 Also [[Nonexistent note]].\n",
            ),
        ]);
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        // The second note links to the first one by its title, its id, and
        // an alias. The count is the number of rows.
        app.move_by(1);
        assert_eq!(
            app.detail(),
            vec![
                "Links to (2)",
                "  Atomic Habits",
                "  Nonexistent note (no such note)",
            ]
        );
        // The first note has one note that links to it.
        app.move_by(-1);
        assert_eq!(app.detail(), vec!["Linked from (1)", "  Reading"]);
    }

    #[test]
    fn the_focus_goes_round_the_panes_of_a_note() {
        let storage = storage();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // A task has no preview. Its details take the focus if they have a
        // row to select.
        app.select(1);
        app.toggle_focus();
        assert_eq!(app.focus(), Focus::Detail);
        app.toggle_focus();
        assert_eq!(app.focus(), Focus::List);
        app.set_focus(Focus::Preview);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.message, "only a note has a preview");

        // A note has a preview and the things that belong to it.
        app.set_tab(Tab::Notes);
        // The round of the panes: the list, the preview, and the things
        // that belong to the note. The top folder of the tab has no folder
        // above it, so the round has no first column.
        assert_eq!(
            app.panes(),
            vec![Focus::List, Focus::Preview, Focus::Detail]
        );
        for focus in [Focus::Preview, Focus::Detail, Focus::List, Focus::Preview] {
            app.toggle_focus();
            assert_eq!(app.focus(), focus);
        }
        // The round goes the other way too.
        app.cycle_focus(-1);
        assert_eq!(app.focus(), Focus::List);
        app.cycle_focus(-1);
        assert_eq!(app.focus(), Focus::Detail);
        app.cycle_focus(2);
        assert_eq!(app.focus(), Focus::Preview);
        // Another note starts at the top of its preview.
        app.move_by(3);
        assert_eq!(app.preview_scroll(), 3);
        app.set_focus(Focus::List);
        app.move_by(1);
        assert_eq!(app.preview_scroll(), 0);
        // A tab without a note gives the focus back to the list.
        app.set_focus(Focus::Preview);
        app.set_tab(Tab::Next);
        assert_eq!(app.focus(), Focus::List);
    }

    #[test]
    fn the_folder_above_takes_the_focus_and_opens_its_rows() {
        let storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        let current = |app: &App| app.current().map(|row| row.text);
        app.set_tab(Tab::Notes);
        // The top folder of the tab has no folder above it, so the first
        // column does not take the focus.
        app.set_focus(Focus::Parent);
        assert_eq!(app.focus(), Focus::List);
        assert!(!app.panes().contains(&Focus::Parent));

        // In notes/projects/, the first column shows notes/, and it starts
        // on the folder that the list shows.
        app.open_selected();
        assert_eq!(app.folder(), "notes/projects");
        app.set_focus(Focus::Parent);
        assert_eq!(app.focus(), Focus::Parent);
        assert_eq!(app.parent_cursor(), 0);
        assert_eq!(current(&app), Some("projects/  (2)".to_string()));
        // The keys move the selection in the first column.
        app.move_by(1);
        assert_eq!(current(&app), Some("202611271030  Tiles".to_string()));

        // A note in the first column opens in the folder above, as the
        // selected note. The list has the focus again.
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes");
        assert_eq!(current(&app), Some("202611271030  Tiles".to_string()));

        // Enter on a folder of the first column opens that folder.
        app.select(0);
        app.open_selected();
        app.open_selected();
        assert_eq!(app.folder(), "notes/projects/kitchen");
        app.set_focus(Focus::Parent);
        app.move_by(1);
        assert_eq!(current(&app), Some("plan  Plan".to_string()));
        app.move_by(-1);
        assert_eq!(current(&app), Some("kitchen/  (1)".to_string()));
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes/projects/kitchen");
        assert_eq!(texts(&app), vec!["grout  Grout"]);
    }

    #[test]
    fn a_completed_task_opens_again() {
        let mut storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // An open task does not open again.
        let before = todo(&storage);
        app.reopen(&mut storage).unwrap();
        assert_eq!(app.message, "the task is not completed");
        assert_eq!(todo(&storage), before);

        // The day view shows the completed task of the day, so it is the
        // place to open the task again.
        app.complete(&mut storage).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Day);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("  done:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
        );
        // The reopened task leaves the archive for the end of the todo
        // list.
        app.reopen(&mut storage).unwrap();
        assert_eq!(app.message, "reopened todo:2");
        assert_eq!(
            todo(&storage),
            "Pay rent due:2026-12-01\nCall Bob due:2026-11-27\n"
        );
        assert_eq!(storage.read("done.txt").unwrap().unwrap(), "");
        assert_eq!(app.rows()[1].text, "Due: 1");
        assert_eq!(app.rows()[3].text, "Done: 0");

        // A row that is not a task has no task to open.
        app.set_tab(Tab::Notes);
        app.reopen(&mut storage).unwrap();
        assert_eq!(app.message, NEEDS_TASK);
    }

    #[test]
    fn a_drag_moves_a_task_to_another_row_of_its_list() {
        let lines = "one\ntwo\nthree\nfour\n";
        let mut storage = MemoryStorage::with_files(&[("todo.txt", lines)]);
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The button goes down on the first task and up on the third one.
        app.start_row_drag(0);
        assert_eq!(app.row_drag(), Some((0, 0)));
        app.drag_row_to(1);
        app.drag_row_to(2);
        assert_eq!(app.row_drag(), Some((0, 2)));
        let (from, to) = app.end_row_drag().unwrap();
        assert_eq!(app.row_drag(), None);
        app.move_row(&mut storage, from, to).unwrap();
        assert_eq!(todo(&storage), "two\nthree\none\nfour\n");
        assert_eq!(app.message, "moved to todo:3");
        // The selection follows the task.
        assert_eq!(app.selected(), 2);

        // A drag upward works the same way.
        app.start_row_drag(3);
        app.drag_row_to(0);
        let (from, to) = app.end_row_drag().unwrap();
        app.move_row(&mut storage, from, to).unwrap();
        assert_eq!(todo(&storage), "four\ntwo\nthree\none\n");

        // A press and a release on one row is a click, and it moves
        // nothing.
        app.start_row_drag(1);
        assert_eq!(app.end_row_drag(), None);
        assert_eq!(todo(&storage), "four\ntwo\nthree\none\n");

        // A tab that is not in the order of the file starts no drag.
        app.set_tab(Tab::Review);
        app.start_row_drag(1);
        assert_eq!(app.row_drag(), None);
        app.set_tab(Tab::Agenda);
        app.start_row_drag(0);
        assert_eq!(app.row_drag(), None);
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
            detail.contains(&"project   +kitchen".to_string()),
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
                "",
                // The note has the tag of the project, and a task of the
                // project refers to it. It shows once.
                "Notes (1)",
                "  202611271030  Tile choices",
            ]
        );
        // A project without a note has no list of notes.
        app.move_by(1);
        assert_eq!(
            app.detail(),
            vec!["+travel", "", "todo:4  Renew passport +travel t:2026-12-15",]
        );
        app.set_tab(Tab::Notes);
        // A note has a preview to read, and below it the things that
        // belong to the note.
        assert_eq!(
            app.preview(),
            Some(
                [
                    "Tile choices",
                    "type  permanent",
                    "#kitchen",
                    "",
                    "White or grey.",
                    "See [[Grout]] and [[missing]].",
                ]
                .map(str::to_string)
                .to_vec()
            )
        );
        assert_eq!(
            app.detail(),
            vec![
                "Links to (2)",
                "  Grout",
                "  missing (no such note)",
                "Linked from (1)",
                "  Grout",
                "Projects (1)",
                "  +kitchen",
                "Tasks (1)",
                "  todo:2  Order tiles +kitchen note:202611271030",
            ]
        );
        // The other note has only links. Only a note has a preview.
        app.move_by(1);
        assert_eq!(
            app.detail(),
            vec![
                "Links to (1)",
                "  Tile choices",
                "Linked from (1)",
                "  Tile choices"
            ]
        );
        app.set_tab(Tab::Next);
        assert_eq!(app.preview(), None);
    }

    #[test]
    fn a_narrow_screen_has_only_the_list_as_a_pane() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob +work\n")]);
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        // The task has a project, so a wide screen has the details too.
        assert_eq!(app.panes(), vec![Focus::List, Focus::Detail]);
        app.cycle_focus(1);
        assert_eq!(app.focus(), Focus::Detail);

        // The details pane goes away, and the focus goes back to the list.
        app.set_narrow(true);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.panes(), vec![Focus::List]);
        assert_eq!(app.side_pane(1), None);
        app.cycle_focus(1);
        assert_eq!(app.focus(), Focus::List);

        app.set_narrow(false);
        assert_eq!(app.side_pane(1), Some(Focus::Detail));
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

    #[test]
    fn creates_a_note_and_a_note_from_a_template_in_the_current_folder() {
        let mut storage = MemoryStorage::with_files(&[
            ("notes/projects/tiles.md", "# Tiles\n"),
            (
                "notes/templates/meeting.md",
                "---\nid: \"{{id}}\"\ntitle: \"{{title}}\"\ntype: meeting\n---\n\n# {{title}} ({{date}})\n",
            ),
            ("notes/templates/work/standup.md", "## Notes\n\n{{title}}\n"),
        ]);
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();

        // Outside the Notes tab, a new note goes into `notes/`.
        app.ask(Prompt::NewNote);
        *app.input_mut().unwrap() = Input::new("Quick idea".to_string());
        let path = app.submit_at(&mut storage, 10, 30).unwrap();
        assert_eq!(path.as_deref(), Some("notes/202611271030-quick-idea.md"));
        assert!(storage.exists("notes/202611271030-quick-idea.md").unwrap());

        // Inside a subfolder of the Notes tab, a note from a template goes
        // into that subfolder.
        app.set_tab(Tab::Notes);
        app.open_selected();
        assert_eq!(app.folder(), "notes/projects");
        app.open_template_picker(&storage).unwrap();
        assert!(matches!(
            app.mode(),
            Mode::PickTemplate { templates, selected: 0 }
                if templates == &["meeting", "work/standup"]
        ));
        app.move_template(1);
        app.choose_template();
        assert_eq!(
            app.prompt_label(Prompt::NewNoteFromTemplate),
            "new note (work/standup)"
        );
        *app.input_mut().unwrap() = Input::new("Daily sync".to_string());
        let path = app.submit_at(&mut storage, 10, 31).unwrap();
        assert_eq!(
            path.as_deref(),
            Some("notes/projects/202611271031-daily-sync.md")
        );
        assert_eq!(
            storage
                .read("notes/projects/202611271031-daily-sync.md")
                .unwrap()
                .as_deref(),
            Some("---\nid: '202611271031'\ntitle: Daily sync\n---\n\n## Notes\n\nDaily sync\n")
        );
    }

    #[test]
    fn opening_the_template_picker_without_templates_shows_a_message() {
        let storage = MemoryStorage::new();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.open_template_picker(&storage).unwrap();
        assert!(matches!(app.mode(), Mode::Normal));
        assert_eq!(app.message, "no templates in notes/templates/");
    }

    #[test]
    fn creates_a_template_through_the_new_template_prompt() {
        let mut storage = MemoryStorage::new();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.ask(Prompt::NewTemplate);
        *app.input_mut().unwrap() = Input::new("work/meeting".to_string());
        let path = app.submit_at(&mut storage, 10, 30).unwrap();
        assert_eq!(path.as_deref(), Some("notes/templates/work/meeting.md"));
        assert_eq!(
            storage
                .read("notes/templates/work/meeting.md")
                .unwrap()
                .as_deref(),
            Some("---\nid: \"{{id}}\"\ntitle: {{yaml title}}\n---\n\n# {{title}}\n")
        );
    }
}
