//! The state of the full-screen interface: the tab, the rows of its list,
//! the selected row, and the line that a person types. This module does not
//! draw and does not read keys, so tests can drive it without a terminal.

use std::collections::{BTreeMap, BTreeSet};

use cairn_core::note::JOURNAL_DIR;
use cairn_core::pomodoro::{read_log, Session};
use cairn_core::storage::{SEPARATOR, VAULT_ROOT};
use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX};
use cairn_core::{
    Date, Entry, Filter, ListKind, Note, NoteIndex, Position, Rules, Show, Storage, Task, Vault,
};
use ratatui::text::Line;
use tui_input::Input;

use crate::app::{task_ref, CliResult};

use super::browse::{self, Item};
use super::calendar::{long_date, week_start};
use super::theme::Theme;

/// The character before a tag of a note in the details pane.
const NOTE_TAG_MARK: char = '#';

/// The number of days after today that the schedule of the Agenda tab
/// shows.
const AGENDA_DAYS: i64 = 30;
/// The character between two lines of a text.
const LINE_BREAK: &str = "\n";
/// The line of the details pane for a note that has no link, no project,
/// and no task.
const NOTHING_RELATED: &str = "Nothing belongs to this note.";
/// The line that starts and ends the front matter of a note.
const FENCE: &str = "---";
/// The text before a journal note, in a day of a large month grid and in
/// the week view.
const NOTE_ITEM_MARK: &str = "# ";
/// The number of days in a week.
const DAYS_IN_WEEK: i64 = 7;
/// The number of months in a year.
const MONTHS_IN_YEAR: i64 = 12;
/// The text before a line that is below a title in the details pane.
const DETAIL_INDENT: &str = "  ";
/// The title above the journal note in the day view.
const JOURNAL_TITLE: &str = "Journal";
/// The text before a row that is below a title, in a list and in the
/// details pane. The review and the day view have such rows.
const REVIEW_INDENT: &str = "  ";
/// The message when no other pane can take the focus.
const NOTHING_TO_SELECT: &str = "the details have nothing to select";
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

/// The thing that a row of the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    /// A task at a line of a list.
    Task(ListKind, usize),
    /// A project, by its name.
    Project(String),
    /// A note, by its position in the note index.
    Note(usize),
    /// A line of text. No action works on it.
    Heading,
    /// The title of a group of rows, such as the name of a day or the
    /// count of the tasks that are due. No action works on it.
    Title,
    /// A folder of notes, by its path from the vault folder.
    Folder(String),
}

impl RowKind {
    /// Returns true for a row that is only text: a line or a title. A
    /// person cannot select such a row in the details pane, and no action
    /// works on it.
    pub fn is_text(&self) -> bool {
        matches!(self, RowKind::Heading | RowKind::Title)
    }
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
    /// The folder that the Notes tab shows, as a path from the vault folder.
    folder: String,
    /// The view of the Agenda tab.
    view: AgendaView,
    /// The selected day of the views of the Agenda tab.
    day: Date,
    /// The pomodoro log, for the day view, the week view, and the grids of
    /// days.
    sessions: Vec<Session>,
    /// The colors and the styles.
    theme: Theme,
    /// The pane that the keys work on.
    focus: Focus,
    /// The selected row of the details pane.
    detail_selected: usize,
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
    /// The task that the mouse drags to another place of its list, while a
    /// button is down on it: the row where the drag started, and the row
    /// under the mouse.
    row_drag: Option<(usize, usize)>,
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
            folder: VAULT_ROOT.to_string(),
            view: AgendaView::Schedule,
            day: today,
            sessions: read_log(storage)?,
            theme: Theme::default(),
            focus: Focus::List,
            detail_selected: 0,
            parent_cursor: 0,
            preview_scroll: 0,
            // Without a screen, the text of the note is the only limit.
            preview_limit: usize::MAX,
            external_preview: None,
            list_scroll: None,
            splits: Splits::default(),
            drag: None,
            row_drag: None,
            message: String::new(),
            quit: false,
        };
        app.refresh();
        Ok(app)
    }

    /// Reads the vault again, for changes that another program made. If a
    /// file cannot be read, the interface keeps everything that it shows.
    pub fn reload<S: Storage + ?Sized>(&mut self, storage: &S) -> CliResult<()> {
        // Read every part before the first assignment. The rows hold the
        // positions of tasks, so they must not stay beside new lists.
        let vault = Vault::load(storage)?.with_rules(self.vault.rules().clone());
        let notes = NoteIndex::load(storage)?;
        let sessions = read_log(storage)?;
        self.vault = vault;
        self.notes = notes;
        self.sessions = sessions;
        self.refresh();
        self.message = "reloaded".to_string();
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

    /// Returns the selected row of the pane that has the focus: a row of
    /// the list, or a row of the details pane. The keys for a task work on
    /// this row.
    pub fn current(&self) -> Option<Row> {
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
                let above = browse::parent(&self.folder)
                    .unwrap_or(VAULT_ROOT)
                    .to_string();
                self.show_in_notes(above, &row.kind);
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
    /// last line.
    fn scroll_preview_to(&mut self, line: usize) {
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
        let Some(last) = self.rows.len().checked_sub(height).filter(|last| *last > 0) else {
            return;
        };
        self.list_scroll = Some(offset.saturating_add_signed(delta).min(last));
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
                    .map_or(VAULT_ROOT, |(folder, _)| folder)
                    .to_string();
                self.show_in_notes(folder, &RowKind::Note(index));
            }
            RowKind::Folder(path) => {
                let above = browse::parent(&path).unwrap_or(VAULT_ROOT).to_string();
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

    /// Returns the text of the selected task for the pomodoro timer: the
    /// body, without the priority and the dates at the start of the line.
    pub fn current_task_text(&self) -> Option<String> {
        let (kind, index) = self.current_task()?;
        let task = self.vault.list(&kind).file().get(index)?;
        Some(task.body().trim().to_string())
    }

    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = Focus::List;
        self.detail_selected = 0;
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
                    let index = vault.add(&kind, &text, Some(today), Position::Bottom)?;
                    Ok(format!("added {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Edit => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(());
                };
                self.change(storage, |vault| {
                    vault.replace(&kind, index, &text)?;
                    Ok(format!("edited {}", task_ref(&kind, index)))
                })?;
            }
            Prompt::Tag | Prompt::Untag => {
                let Some((kind, index)) = self.current_task() else {
                    return Ok(());
                };
                let word: fn(&mut Task, &str) -> cairn_core::Result<()> = if prompt == Prompt::Tag {
                    Task::apply_word
                } else {
                    Task::strip_word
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

    /// Opens the selected completed task again and writes the change.
    pub fn reopen<S: Storage + ?Sized>(&mut self, storage: &mut S) -> CliResult<()> {
        let Some((kind, index)) = self.current_task() else {
            self.message = NEEDS_TASK.to_string();
            return Ok(());
        };
        self.change(storage, |vault| {
            vault.uncomplete(&kind, index)?;
            Ok(format!("reopened {}", task_ref(&kind, index)))
        })?;
        Ok(())
    }

    /// Asks for a yes or a no before the interface deletes the selected
    /// task.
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
        // The details pane and these tabs do not show the tasks in the
        // order of the file, so a move by one row has no clear meaning.
        if self.focus == Focus::Detail {
            self.message = "move a task in the Inbox tab or the Next tab".to_string();
            return Ok(());
        }
        if matches!(self.tab, Tab::Agenda | Tab::Review) {
            self.message = "this tab is not in the order of the file".to_string();
            return Ok(());
        }
        let neighbor = self
            .selected()
            .checked_add_signed(delta)
            .and_then(|position| self.rows.get(position));
        let Some(Row {
            kind: RowKind::Task(other_kind, other),
            ..
        }) = neighbor
        else {
            // The task is at the end of the list, or the row next to it is
            // not a task.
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
            let placed = vault.move_to(&kind, index, &to, Position::Bottom)?;
            Ok(format!("moved to {}", task_ref(&to, placed)))
        })?;
        Ok(())
    }

    /// Applies a change to the lists and writes it. `edit` returns the
    /// message for the status line. Returns true if the change was written.
    ///
    /// The interface holds the lists in memory, and another program can
    /// change a file in the meantime. A write of the lists in memory would
    /// then remove the lines of the other program. [`Vault::save`] finds
    /// such a change and writes nothing. This function then reads the lists
    /// again.
    fn change<S, F>(&mut self, storage: &mut S, edit: F) -> CliResult<bool>
    where
        S: Storage + ?Sized,
        F: FnOnce(&mut Vault) -> cairn_core::Result<String>,
    {
        // Keep the lists in memory as they are if the change fails.
        let mut changed = self.vault.clone();
        let result = edit(&mut changed).and_then(|message| {
            changed.save(storage)?;
            Ok(message)
        });
        match result {
            Ok(message) => {
                self.vault = changed;
                self.message = message;
                self.refresh();
                Ok(true)
            }
            Err(cairn_core::Error::Changed(_)) => {
                self.vault = Vault::load(storage)?.with_rules(self.vault.rules().clone());
                self.refresh();
                self.message = CHANGED_ON_DISK.to_string();
                Ok(false)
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
            self.select_list(position);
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

    /// Returns the row of a note, with its id and its title.
    fn note_row(&self, note: &Note) -> Row {
        let position = self
            .notes
            .notes()
            .iter()
            .position(|other| std::ptr::eq(other, note));
        Row {
            text: format!("{}  {}", note.id, note.title),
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
                // above it that still has notes.
                while browse::items(self.notes.notes(), &self.folder).is_empty() {
                    match browse::parent(&self.folder) {
                        Some(above) => self.folder = above.to_string(),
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

    /// Returns true if the Notes tab shows the folders, in three columns.
    /// With a filter, the tab shows one list of the notes that match.
    pub fn browser(&self) -> bool {
        self.tab == Tab::Notes && self.filter.is_empty()
    }

    /// Returns the folder that the Notes tab shows, as a path from the
    /// vault folder.
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Opens the selected folder. Does nothing on a row that is not a
    /// folder.
    pub fn open_selected(&mut self) {
        if let Some(RowKind::Folder(path)) = self.list_row().map(|row| row.kind.clone()) {
            self.folder = path;
            self.selected[self.tab.index()] = 0;
            self.message.clear();
            self.refresh();
        }
    }

    /// Goes to the folder above the folder that the Notes tab shows, and
    /// selects the folder that it comes from. Does nothing in the vault
    /// folder.
    pub fn go_up(&mut self) {
        if !self.browser() {
            return;
        }
        let Some(above) = browse::parent(&self.folder).map(str::to_string) else {
            return;
        };
        let from = RowKind::Folder(std::mem::replace(&mut self.folder, above));
        self.message.clear();
        self.refresh();
        if let Some(position) = self.rows.iter().position(|row| row.kind == from) {
            self.select_list(position);
        }
    }

    /// Returns the rows of the folder above the folder that the Notes tab
    /// shows, for the first column. The value is empty in the vault folder.
    pub fn parent_rows(&self) -> Vec<Row> {
        if !self.browser() {
            return Vec::new();
        }
        match browse::parent(&self.folder) {
            Some(above) => self.folder_rows(above),
            None => Vec::new(),
        }
    }

    /// Returns the position of the shown folder in [`App::parent_rows`].
    pub fn parent_selected(&self) -> Option<usize> {
        let shown = RowKind::Folder(self.folder.clone());
        self.parent_rows().iter().position(|row| row.kind == shown)
    }

    /// Returns one row for each folder and each note of a folder.
    fn folder_rows(&self, folder: &str) -> Vec<Row> {
        browse::items(self.notes.notes(), folder)
            .iter()
            .map(|item| self.item_row(item))
            .collect()
    }

    fn item_row(&self, item: &Item) -> Row {
        match item {
            Item::Folder { name, path, notes } => Row {
                text: format!("{name}{SEPARATOR}  ({notes})"),
                kind: RowKind::Folder(path.clone()),
            },
            Item::Note(index) => {
                let text = match self.notes.notes().get(*index) {
                    Some(note) => format!("{}  {}", note.id, note.title),
                    None => String::new(),
                };
                Row {
                    text,
                    kind: RowKind::Note(*index),
                }
            }
        }
    }

    /// Returns the rows of the details of a folder: its path and its
    /// contents.
    fn folder_detail(&self, path: &str) -> Vec<Row> {
        let mut rows = vec![title(format!("{path}{SEPARATOR}")), heading(String::new())];
        rows.extend(self.folder_rows(path));
        rows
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

    /// Returns the places of the lines between the panes.
    pub fn splits(&self) -> Splits {
        self.splits
    }

    /// Returns the line that the mouse drags.
    pub fn drag(&self) -> Option<Divider> {
        self.drag
    }

    /// Starts or ends the drag of a line between two panes.
    pub fn set_drag(&mut self, divider: Option<Divider>) {
        self.drag = divider;
    }

    /// Returns true if the tasks of the list are in the order of their
    /// file, so that a person can move a task to another row.
    fn in_file_order(&self) -> bool {
        self.focus == Focus::List && matches!(self.tab, Tab::Inbox | Tab::Next)
    }

    /// Returns the list of the task of a row. Returns `None` for a row
    /// that is not a task.
    fn list_of_row(&self, index: usize) -> Option<ListKind> {
        match self.rows.get(index)?.kind {
            RowKind::Task(kind, _) => Some(kind),
            _ => None,
        }
    }

    /// Starts the drag of the task of a row, when the mouse button goes
    /// down on it. A drag starts only in a tab that shows the tasks in the
    /// order of their file.
    pub fn start_row_drag(&mut self, index: usize) {
        self.row_drag =
            (self.in_file_order() && self.list_of_row(index).is_some()).then_some((index, index));
    }

    /// Moves the drag of a task to the row under the mouse. A task moves
    /// only in its own list, so a row of another list is not a place for
    /// it.
    pub fn drag_row_to(&mut self, index: usize) {
        let Some((from, _)) = self.row_drag else {
            return;
        };
        if self.list_of_row(from).is_some() && self.list_of_row(from) == self.list_of_row(index) {
            self.row_drag = Some((from, index));
        }
    }

    /// Returns the drag of a task: the row where it started, and the row
    /// under the mouse.
    pub fn row_drag(&self) -> Option<(usize, usize)> {
        self.row_drag
    }

    /// Ends the drag of a task, when the mouse button goes up. Returns the
    /// row where the drag started and the row where it ended, if the task
    /// goes to another row.
    pub fn end_row_drag(&mut self) -> Option<(usize, usize)> {
        self.row_drag.take().filter(|(from, to)| from != to)
    }

    /// Moves the task of one row to the place of another row of the same
    /// list, and writes the change. The selection follows the task.
    pub fn move_row<S: Storage + ?Sized>(
        &mut self,
        storage: &mut S,
        from: usize,
        to: usize,
    ) -> CliResult<()> {
        let (Some(RowKind::Task(kind, index)), Some(RowKind::Task(other_kind, other))) = (
            self.rows.get(from).map(|row| row.kind.clone()),
            self.rows.get(to).map(|row| row.kind.clone()),
        ) else {
            return Ok(());
        };
        if kind != other_kind || !self.in_file_order() {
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

    /// Moves a line between two panes to a place, in thousandths of the
    /// width of the screen from its left side. The line stops where a pane
    /// would get narrower than the smallest width.
    pub fn move_divider(&mut self, divider: Divider, place: u16) {
        let (low, high) = (Splits::MIN_PANE, Splits::WHOLE - Splits::MIN_PANE);
        let browser = self.browser();
        let grid = self.grid_day().is_some();
        let splits = &mut self.splits;
        match divider {
            Divider::Parent => {
                splits.parent = place.clamp(low, splits.folder - Splits::MIN_PANE);
            }
            Divider::Detail if browser => {
                splits.folder = place.clamp(splits.parent + Splits::MIN_PANE, high);
            }
            Divider::Detail if grid => {
                splits.grid = place.clamp(low, high);
            }
            Divider::Detail => splits.list = place.clamp(low, high),
        }
    }

    /// Returns the view of the Agenda tab. Returns `None` in another tab.
    pub fn agenda_view(&self) -> Option<AgendaView> {
        (self.tab == Tab::Agenda).then_some(self.view)
    }

    /// Opens a view of the Agenda tab.
    pub fn set_view(&mut self, view: AgendaView) {
        if self.tab != Tab::Agenda {
            self.message = "the views belong to the Agenda tab".to_string();
            return;
        }
        self.view = view;
        self.focus = Focus::List;
        self.list_scroll = None;
        self.message.clear();
        self.refresh();
        self.select_first_task();
    }

    /// Opens the next view of the Agenda tab, or the view before for a
    /// negative step. The views go round.
    pub fn cycle_view(&mut self, step: isize) {
        let count = AgendaView::ALL.len();
        let position = AgendaView::ALL
            .iter()
            .position(|view| *view == self.view)
            .unwrap_or(0);
        let next = (position + count).saturating_add_signed(step) % count;
        self.set_view(AgendaView::ALL[next]);
    }

    /// Opens the view with more detail for the selected day: the month from
    /// the year, and the day from the month.
    pub fn zoom_in(&mut self) {
        match self.agenda_view() {
            Some(AgendaView::Year) => self.set_view(AgendaView::Month),
            Some(AgendaView::Month) => self.set_view(AgendaView::Day),
            _ => {}
        }
    }

    /// Returns the selected day while the Agenda tab shows a grid of days:
    /// the month or the year. A grid has no rows, and the keys that move
    /// the selection move the selected day.
    pub fn grid_day(&self) -> Option<Date> {
        match self.agenda_view() {
            Some(AgendaView::Month | AgendaView::Year) => Some(self.day),
            _ => None,
        }
    }

    /// Returns the date of today.
    pub fn today(&self) -> Date {
        self.today
    }

    /// Selects a day in the views of the Agenda tab.
    pub fn select_day(&mut self, day: Date) {
        self.focus = Focus::List;
        self.day = day;
        self.message.clear();
        // The day view and the week view show the tasks of the day.
        self.refresh();
        self.select_first_task();
    }

    /// Selects today.
    pub fn go_today(&mut self) {
        self.select_day(self.today);
    }

    /// Moves the selected day by a number of days.
    pub fn move_day(&mut self, days: i64) {
        if let Some(day) = self.day.add_days(days) {
            self.select_day(day);
        }
    }

    /// Moves the selected day by a number of months. A day that the new
    /// month does not have becomes its last day.
    pub fn move_month(&mut self, months: i64) {
        if let Some(day) = self.day.add_months(months) {
            self.select_day(day);
        }
    }

    /// Moves the selected day by the unit of the view: a day in the day
    /// view, a week in the week view, a month in the month view, and a year
    /// in the year view.
    pub fn move_period(&mut self, steps: i64) {
        match self.agenda_view() {
            Some(AgendaView::Day) => self.move_day(steps),
            Some(AgendaView::Week) => self.move_day(steps.saturating_mul(DAYS_IN_WEEK)),
            Some(AgendaView::Month) => self.move_month(steps),
            Some(AgendaView::Year) => self.move_month(steps.saturating_mul(MONTHS_IN_YEAR)),
            Some(AgendaView::Schedule) | None => {}
        }
    }

    /// Selects the first task of the rows, in the views that show the tasks
    /// of a day below a title. Without a task, the first row stays
    /// selected.
    fn select_first_task(&mut self) {
        if !matches!(self.agenda_view(), Some(AgendaView::Day | AgendaView::Week)) {
            return;
        }
        let first = self
            .rows
            .iter()
            .position(|row| matches!(row.kind, RowKind::Task(..)));
        self.select_list(first.unwrap_or(0));
    }

    /// Returns the journal note of a day with its position in the note
    /// index.
    fn journal_of(&self, day: Date) -> Option<(usize, &Note)> {
        self.notes
            .notes()
            .iter()
            .enumerate()
            .find(|(_, note)| journal_date(note) == Some(day))
    }

    /// Returns the open tasks that are due on a day.
    fn due_on(&self, day: Date) -> Vec<Entry<'_>> {
        self.vault
            .agenda(self.today, day)
            .into_iter()
            .filter(|(date, _)| *date == day)
            .map(|(_, entry)| entry)
            .collect()
    }

    /// Returns the tasks that were completed on a day, from every list.
    fn done_on(&self, day: Date) -> Vec<Entry<'_>> {
        self.vault
            .entries()
            .into_iter()
            .filter(|entry| entry.task.completion_date() == Some(day))
            .collect()
    }

    /// Returns the pomodoro sessions of a day.
    fn sessions_of(&self, day: Date) -> Vec<&Session> {
        self.sessions
            .iter()
            .filter(|session| session.start.date == day)
            .collect()
    }

    /// Returns the title of a day, such as
    /// `Friday 27 November 2026 (today)`.
    fn day_title(&self, day: Date) -> String {
        let relative = relative_day(self.today.days_until(day));
        format!("{} ({relative})", long_date(day))
    }

    /// Returns the rows of the day view: the title of the day, the tasks
    /// that are due, the tasks that were completed on the day, the journal
    /// note, and the pomodoro sessions. The keys for a task work on the
    /// task rows.
    fn day_rows(&self, day: Date) -> Vec<Row> {
        let due = self.due_on(day);
        let mut rows = vec![
            title(self.day_title(day)),
            title(format!("Due: {}", due.len())),
        ];
        rows.extend(task_rows(&due).into_iter().map(indented));
        let done = self.done_on(day);
        rows.push(title(format!("Done: {}", done.len())));
        rows.extend(task_rows(&done).into_iter().map(indented));
        if let Some((index, note)) = self.journal_of(day) {
            rows.push(title(JOURNAL_TITLE.to_string()));
            rows.push(indented(Row {
                text: note.title.clone(),
                kind: RowKind::Note(index),
            }));
        }
        let sessions = self.sessions_of(day);
        rows.push(title(format!("Pomodoro: {}", session_count(&sessions))));
        for session in sessions {
            rows.push(indented(heading(session.to_line())));
        }
        rows
    }

    /// Returns the rows of the week view: for each day from Monday to
    /// Sunday, the title of the day, the tasks that are due, the tasks that
    /// were completed on the day, the journal note, and the count of the
    /// pomodoro sessions.
    fn week_rows(&self, day: Date) -> Vec<Row> {
        let Some(monday) = week_start(day) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for offset in 0..DAYS_IN_WEEK {
            let Some(date) = monday.add_days(offset) else {
                continue;
            };
            rows.push(title(self.day_title(date)));
            rows.extend(task_rows(&self.due_on(date)).into_iter().map(indented));
            // A completed line starts with the completion marker, so it
            // differs from a task that is due.
            rows.extend(task_rows(&self.done_on(date)).into_iter().map(indented));
            if let Some((index, note)) = self.journal_of(date) {
                rows.push(indented(Row {
                    text: format!("{NOTE_ITEM_MARK}{}", note.title),
                    kind: RowKind::Note(index),
                }));
            }
            let sessions = self.sessions_of(date);
            if !sessions.is_empty() {
                rows.push(indented(heading(session_count(&sessions))));
            }
        }
        rows
    }

    /// Returns the short lines for each day that has something, from the
    /// first day to the last day. A grid marks these days, and a large
    /// month grid shows the lines in the day. A day has these lines, in
    /// this order:
    ///
    /// 1. One line with the number of tasks that are due.
    /// 2. One line with the number of tasks that were completed on the day.
    /// 3. One line for each project of the tasks of both lines, in the
    ///    order of their names.
    /// 4. One line for the journal note of the day.
    /// 5. One line with the number of finished pomodoro work sessions.
    pub fn month_items(&self, first: Date, last: Date) -> BTreeMap<Date, Vec<String>> {
        let in_range = |date: Date| date >= first && date <= last;
        let mut days: BTreeMap<Date, Vec<String>> = BTreeMap::new();
        // A day shows how many tasks are due, and not their texts. The day
        // view has the tasks. The map has three values for each day: the
        // number of tasks that are due, the number of tasks that were
        // completed, and the projects of both.
        let mut tasks: BTreeMap<Date, (usize, usize, BTreeSet<&str>)> = BTreeMap::new();
        for (date, entry) in self.vault.agenda(self.today, last) {
            if in_range(date) {
                let (due, _, projects) = tasks.entry(date).or_default();
                *due += 1;
                projects.extend(entry.task.projects());
            }
        }
        for entry in self.vault.entries() {
            if let Some(date) = entry.task.completion_date().filter(|date| in_range(*date)) {
                let (_, done, projects) = tasks.entry(date).or_default();
                *done += 1;
                projects.extend(entry.task.projects());
            }
        }
        for (date, (due, done, projects)) in tasks {
            let lines = days.entry(date).or_default();
            if due > 0 {
                lines.push(task_count(due));
            }
            if done > 0 {
                lines.push(format!("{done} done"));
            }
            // Each project has its own line, so that a narrow day shows
            // the whole name of each one.
            for name in projects {
                lines.push(format!("{PROJECT_PREFIX}{name}"));
            }
        }
        for note in self.notes.notes() {
            if let Some(date) = journal_date(note).filter(|date| in_range(*date)) {
                days.entry(date)
                    .or_default()
                    .push(format!("{NOTE_ITEM_MARK}{}", note.title));
            }
        }
        // The log holds only the sessions that ran to their end. A break is
        // not a pomodoro.
        let mut finished: BTreeMap<Date, usize> = BTreeMap::new();
        for session in &self.sessions {
            if in_range(session.start.date) && !session.phase.is_break() {
                *finished.entry(session.start.date).or_default() += 1;
            }
        }
        for (date, count) in finished {
            days.entry(date).or_default().push(pomodoro_count(count));
        }
        days
    }

    /// Returns the rows of the weekly review: a title with a count for each
    /// group, and the tasks or the projects of the group below it.
    fn review_rows(&self) -> Vec<Row> {
        let Some(review) = self.vault.review(self.today) else {
            return Vec::new();
        };
        let mut rows = vec![title(format!("Inbox: {} to process", review.inbox))];
        for section in &review.sections {
            rows.push(title(format!(
                "{}: {}",
                section.kind.title(),
                section.entries.len()
            )));
            rows.extend(task_rows(&section.entries).into_iter().map(indented));
        }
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
        rows.push(title(format!(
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
        let notes = self.project_notes(name);
        if !notes.is_empty() {
            rows.push(heading(String::new()));
            rows.push(title(format!("Notes ({})", notes.len())));
            for note in notes {
                rows.push(indented(self.note_row(note)));
            }
        }
        rows
    }

    /// Returns the notes that belong to a project, in the order of the note
    /// index. A note belongs to a project in one of two ways:
    ///
    /// - The note has a tag with the name of the project. Case does not
    ///   matter.
    /// - An open task of the project refers to the note with its note tag.
    fn project_notes(&self, name: &str) -> Vec<&Note> {
        let keys = &self.vault.rules().tags;
        let referred: Vec<&Note> = self
            .vault
            .open_in_project(name)
            .iter()
            .filter_map(|entry| entry.task.note_id(keys))
            .filter_map(|id| self.notes.resolve(id))
            .collect();
        self.notes
            .notes()
            .iter()
            .filter(|note| {
                note.tags.iter().any(|tag| tag.eq_ignore_ascii_case(name))
                    || referred.iter().any(|other| std::ptr::eq(*other, *note))
            })
            .collect()
    }

    /// Returns the lines of the preview of a note, while the list shows a
    /// note: its title, its type, its tags, and its text. Returns `None`
    /// for another row. The preview is text to read. The details pane
    /// below it has the things that belong to the note.
    #[cfg(test)]
    pub fn preview(&self) -> Option<Vec<String>> {
        let mut lines = self.preview_header()?;
        lines.push(String::new());
        lines.extend(self.preview_body()?.lines().map(str::to_string));
        Some(lines)
    }

    /// Returns the note of the preview: the note that the selected row of
    /// the list shows. Returns `None` for another row and in a grid of
    /// days.
    pub fn preview_note(&self) -> Option<&Note> {
        if self.grid_day().is_some() {
            return None;
        }
        let RowKind::Note(index) = self.list_row()?.kind else {
            return None;
        };
        self.notes.notes().get(index)
    }

    /// Returns the text of the note of the preview, in Markdown, without
    /// its front matter.
    pub fn preview_body(&self) -> Option<String> {
        let note = self.preview_note()?;
        let lines: Vec<&str> = body_lines(&note.text).collect();
        Some(lines.join(LINE_BREAK))
    }

    /// Returns the lines above the text in the preview of a note: its
    /// title, its type, and its tags.
    pub fn preview_header(&self) -> Option<Vec<String>> {
        let note = self.preview_note()?;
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
        Some(lines)
    }

    /// Returns true if the details pane has a row that a person can select.
    pub fn can_focus_detail(&self) -> bool {
        self.detail_rows().iter().any(|row| !row.kind.is_text())
    }

    /// Returns the rows of the things that belong to a note: the notes that
    /// it links to, the notes that link to it, its projects, and its tasks.
    /// A person can select each of them, to go to it or to work on it.
    ///
    /// - A task belongs to a note if the task is open and refers to the
    ///   note with its note tag.
    /// - A project belongs to a note if the note has a tag with the name of
    ///   the project, or if one of those tasks is in the project.
    fn note_detail(&self, note: &Note) -> Vec<Row> {
        let mut rows = Vec::new();
        // A note can link to another note in more than one way: by its
        // id, by its title, and by an alias. Each note shows once, and a
        // link without a note shows once for each of its texts.
        let mut links: Vec<Row> = Vec::new();
        for link in &note.links {
            let row = match self.notes.resolve(link) {
                Some(target) => Row {
                    text: format!("{DETAIL_INDENT}{}", target.title),
                    kind: self.note_row(target).kind,
                },
                None => heading(format!("{DETAIL_INDENT}{link} (no such note)")),
            };
            if !links.contains(&row) {
                links.push(row);
            }
        }
        if !links.is_empty() {
            rows.push(title(format!("Links to ({})", links.len())));
            rows.extend(links);
        }
        let mut backlinks: Vec<Row> = Vec::new();
        for other in self.notes.backlinks(note) {
            let row = Row {
                text: format!("{DETAIL_INDENT}{}", other.title),
                kind: self.note_row(other).kind,
            };
            if !backlinks.contains(&row) {
                backlinks.push(row);
            }
        }
        if !backlinks.is_empty() {
            rows.push(title(format!("Linked from ({})", backlinks.len())));
            rows.extend(backlinks);
        }

        let keys = &self.vault.rules().tags;
        let tasks: Vec<Entry<'_>> = self
            .vault
            .entries()
            .into_iter()
            .filter(|entry| *entry.list != ListKind::Done && !entry.task.is_completed())
            .filter(|entry| {
                entry
                    .task
                    .note_id(keys)
                    .and_then(|id| self.notes.resolve(id))
                    .is_some_and(|target| std::ptr::eq(target, note))
            })
            .collect();
        let mut projects: BTreeSet<&str> = self
            .vault
            .projects()
            .into_iter()
            .filter(|name| note.tags.iter().any(|tag| tag.eq_ignore_ascii_case(name)))
            .collect();
        for entry in &tasks {
            projects.extend(entry.task.projects());
        }
        if !projects.is_empty() {
            rows.push(title(format!("Projects ({})", projects.len())));
            for name in projects {
                rows.push(Row {
                    text: format!("{DETAIL_INDENT}{PROJECT_PREFIX}{name}"),
                    kind: RowKind::Project(name.to_string()),
                });
            }
        }
        if !tasks.is_empty() {
            rows.push(title(format!("Tasks ({})", tasks.len())));
            rows.extend(task_rows(&tasks).into_iter().map(indented));
        }
        if rows.is_empty() {
            rows.push(heading(NOTHING_RELATED.to_string()));
        }
        rows
    }
}

/// Returns a position that is in a pane with `count` rows. A position after
/// the last row becomes the last row. Every pane keeps its selection in
/// range with this function.
fn clamp_row(index: usize, count: usize) -> usize {
    index.min(count.saturating_sub(1))
}

/// Returns true if a note is in the journal folder or below it.
fn is_journal(note: &Note) -> bool {
    note.path
        .strip_prefix(JOURNAL_DIR)
        .is_some_and(|rest| rest.starts_with(SEPARATOR))
}

/// Returns the day of a journal note, from its file name `YYYY-MM-DD`.
/// Returns `None` for a note that is not in the journal folder and for a
/// journal note with another name.
fn journal_date(note: &Note) -> Option<Date> {
    if is_journal(note) {
        Date::parse(note.stem())
    } else {
        None
    }
}

/// Returns a number of tasks in words, such as `1 task` and `3 tasks`.
fn task_count(count: usize) -> String {
    if count == 1 {
        "1 task".to_string()
    } else {
        format!("{count} tasks")
    }
}

/// Returns a number of finished pomodoro work sessions in words, such as
/// `1 pomodoro` and `4 pomodoros`.
fn pomodoro_count(count: usize) -> String {
    if count == 1 {
        "1 pomodoro".to_string()
    } else {
        format!("{count} pomodoros")
    }
}

/// Returns a row that is the title of a group of rows.
fn title(text: String) -> Row {
    Row {
        text,
        kind: RowKind::Title,
    }
}

/// Returns a row that is a line of text.
fn heading(text: String) -> Row {
    Row {
        text,
        kind: RowKind::Heading,
    }
}

/// Returns the count of the pomodoro sessions of a day in words. The
/// minutes include the breaks.
fn session_count(sessions: &[&Session]) -> String {
    let minutes: u32 = sessions.iter().map(|session| session.minutes).sum();
    let work = sessions
        .iter()
        .filter(|session| !session.phase.is_break())
        .count();
    format!("{work} work sessions, {minutes} minutes")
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
    // The references have one width, so that the texts of the tasks start
    // in one column.
    let references: Vec<String> = entries
        .iter()
        .map(|entry| task_ref(entry.list, entry.index))
        .collect();
    let width = references.iter().map(String::len).max().unwrap_or(0);
    entries
        .iter()
        .zip(references)
        .map(|(entry, reference)| Row {
            text: format!("{reference:<width$}  {}", entry.task),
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
        // The Notes tab starts in the vault folder. The notes are one
        // folder down.
        app.set_tab(Tab::Notes);
        assert_eq!(texts(&app), vec!["notes/  (2)"]);
        app.open_selected();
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

        // Without the filter, the tab shows the folders again.
        assert!(app.clear_filter());
        assert_eq!(texts(&app), vec!["notes/  (2)"]);
        assert!(!app.clear_filter());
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
                "t: 1",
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
        app.open_selected();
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
        assert_eq!(texts(&app), vec!["journal/  (1)", "notes/  (3)"]);
        // The vault folder has no folder above it.
        assert!(app.parent_rows().is_empty());
        assert_eq!(app.parent_selected(), None);
        app.go_up();
        assert_eq!(app.folder, "");

        // The details of a folder show its contents.
        app.move_by(1);
        assert_eq!(
            app.detail(),
            vec!["notes/", "", "projects/  (2)", "202611271030  Tiles"]
        );
        app.open_selected();
        assert_eq!(app.folder, "notes");
        assert_eq!(texts(&app), vec!["projects/  (2)", "202611271030  Tiles"]);
        // The first column shows the folder above, with this folder
        // selected.
        let above: Vec<String> = app.parent_rows().into_iter().map(|row| row.text).collect();
        assert_eq!(above, vec!["journal/  (1)", "notes/  (3)"]);
        assert_eq!(app.parent_selected(), Some(1));

        app.open_selected();
        assert_eq!(texts(&app), vec!["kitchen/  (1)", "plan  Plan"]);
        // A note does not open as a folder.
        app.move_by(1);
        app.open_selected();
        assert_eq!(app.folder, "notes/projects");

        // The way up selects the folder that it comes from.
        app.go_up();
        assert_eq!(app.folder, "notes");
        assert_eq!(app.selected(), 0);
        app.go_up();
        assert_eq!(app.folder, "");
        assert_eq!(app.selected(), 1);
    }

    #[test]
    fn a_folder_that_is_gone_shows_the_folder_above_it() {
        let mut storage = filed_notes();
        let mut app = App::load(&storage, Config::default().rules(), today()).unwrap();
        app.set_tab(Tab::Notes);
        app.move_by(1);
        app.open_selected();
        app.open_selected();
        app.open_selected();
        assert_eq!(app.folder, "notes/projects/kitchen");
        storage.remove("notes/projects/kitchen/grout.md").unwrap();
        app.reload_changed(&storage, false, true).unwrap();
        assert_eq!(app.folder, "notes/projects");
        assert_eq!(texts(&app), vec!["plan  Plan"]);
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
        // were completed on the day.
        assert_eq!(app.rows()[1].text, "Due: 0");
        assert_eq!(app.rows()[2].text, "Done: 1");
        assert_eq!(
            app.rows()[3].text,
            "  todo:1  x 2026-11-27 Call Bob due:2026-11-27"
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
                "  todo:2  Pay rent due:2026-12-01",
                "Done: 0",
                "Pomodoro: 0 work sessions, 0 minutes",
            ]
        );
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

        // The week view has each day from Monday to Sunday.
        app.set_view(AgendaView::Week);
        assert_eq!(
            texts(&app),
            vec![
                "Monday 30 November 2026 (in 3 days)",
                "Tuesday 1 December 2026 (in 4 days)",
                "  todo:2  Pay rent due:2026-12-01",
                "Wednesday 2 December 2026 (in 5 days)",
                "Thursday 3 December 2026 (in 6 days)",
                "Friday 4 December 2026 (in 7 days)",
                "Saturday 5 December 2026 (in 8 days)",
                "Sunday 6 December 2026 (in 9 days)",
            ]
        );
        assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));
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
                "  todo:1  x 2026-11-27 Call Bob due:2026-11-27",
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
        assert!(todo(&storage).contains("x 2026-11-27 Quote from Ann +kitchen"));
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
        // The completed task is a row of the day too.
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("  todo:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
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
        app.open_selected();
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
        app.open_selected();
        // The round of the panes: the list, the preview, the things that
        // belong to the note, and the folder above.
        assert_eq!(
            app.panes(),
            vec![Focus::List, Focus::Preview, Focus::Detail, Focus::Parent]
        );
        for focus in [
            Focus::Preview,
            Focus::Detail,
            Focus::Parent,
            Focus::List,
            Focus::Preview,
        ] {
            app.toggle_focus();
            assert_eq!(app.focus(), focus);
        }
        // The round goes the other way too.
        app.cycle_focus(-1);
        assert_eq!(app.focus(), Focus::List);
        app.cycle_focus(-1);
        assert_eq!(app.focus(), Focus::Parent);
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
        app.set_tab(Tab::Notes);
        // The vault folder has no folder above it, so the first column
        // does not take the focus.
        app.set_focus(Focus::Parent);
        assert_eq!(app.focus(), Focus::List);
        assert!(!app.panes().contains(&Focus::Parent));

        // In notes/, the first column shows the vault folder, and it
        // starts on the folder that the list shows.
        app.move_by(1);
        app.open_selected();
        app.set_focus(Focus::Parent);
        assert_eq!(app.focus(), Focus::Parent);
        assert_eq!(app.parent_cursor(), 1);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("notes/  (3)".to_string())
        );
        // The keys move the selection in the first column. Enter opens the
        // selected folder, and the list has the focus again.
        app.move_by(-1);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("journal/  (1)".to_string())
        );
        app.move_by(-1);
        assert_eq!(app.parent_cursor(), 0);
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "journal");
        assert_eq!(texts(&app), vec!["2026-11-27  Friday"]);

        app.set_focus(Focus::Parent);
        app.select_last();
        app.enter();
        assert_eq!(app.folder(), "notes");

        // A note in the first column opens in the folder above, as the
        // selected note.
        app.open_selected();
        assert_eq!(app.folder(), "notes/projects");
        app.set_focus(Focus::Parent);
        app.move_by(1);
        assert_eq!(
            app.current().map(|row| row.text),
            Some("202611271030  Tiles".to_string())
        );
        app.enter();
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes");
        assert_eq!(
            app.current().map(|row| row.text),
            Some("202611271030  Tiles".to_string())
        );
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
            Some("  todo:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
        );
        app.reopen(&mut storage).unwrap();
        assert_eq!(app.message, "reopened todo:1");
        assert_eq!(todo(&storage), before);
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
        app.open_selected();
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
