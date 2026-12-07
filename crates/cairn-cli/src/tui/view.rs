//! The layout and the drawing of the full-screen interface.
//!
//! The layout is a function of the size of the terminal and of the state.
//! The drawing and the mouse use the same function, so a click always lands
//! on the thing that the screen shows at that place.

use ratatui::Frame;
use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::merge::MergeStrategy;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Clear, List, ListItem, ListState, Padding, Paragraph, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Wrap,
};

use std::collections::BTreeMap;

use cairn_core::Date;
use cairn_core::calendar::{self, Month, WEEKDAY_SHORT_NAMES};
use cairn_core::ganzhi::GanZhi;
use cairn_core::pomodoro::Phase;
use cairn_core::storage::SEPARATOR;

use crate::app::task_ref;

use super::calendar::{
    DayItem, Grid, HEADER_ROWS, MONTH_HEIGHT, MONTH_WIDTH, SHARED_BORDER, YearGrid, month_date_at,
    year_date_at,
};
use super::keys::{Hint, help, hints};
use super::state::{AgendaView, App, Bar, Divider, Focus, Mode, Splits, Tab, Viewport};
use super::theme::Theme;

/// The details pane appears from this width of the terminal.
const WIDE: u16 = 80;
/// The space after a day of the small month grid.
const CELL_GAP: &str = " ";
/// The text before the names of the weekdays of the large month grid. The
/// names start below the numbers of the days, which are 2 columns inside
/// the border of a day.
const WEEKDAY_INDENT: &str = "  ";
/// The character after a day of the month grid that has a task that is
/// due, a completed task, a journal note, or a pomodoro work session.
const DAY_MARK: &str = "•";
/// The character after a day of the month grid that has nothing.
const NO_MARK: &str = " ";
/// The text before the selected row of the list.
const SELECTED_MARK: &str = "> ";
/// The text between two keys in the bottom rows.
const KEY_GAP: &str = "  ";
/// The text before the first key of a bottom row.
const KEY_INDENT: &str = " ";
/// The largest number of bottom rows with keys.
const MAX_KEY_ROWS: usize = 4;
/// The smallest number of rows for the panes. The bottom rows do not take
/// these rows.
const MIN_BODY_ROWS: u16 = 3;
/// The title of the frame of the details pane.
const DETAIL_TITLE: &str = " Details ";
/// The title of the frame of the preview of a note.
const PREVIEW_TITLE: &str = " Preview ";
/// The title of the frame of the things that belong to a note.
const RELATED_TITLE: &str = " Related ";
/// The title of the frame of the contents of a folder, in the Notes tab.
const FOLDER_TITLE: &str = " Folder ";
/// The share of the height of the details pane for the preview of a note,
/// in percent.
const PREVIEW_PERCENT: u16 = 60;
/// The title of the frame of the selected day, next to a grid of days.
const DAY_TITLE: &str = " Day ";
/// The title of the frame of the folder above, in the Notes tab.
const PARENT_TITLE: &str = " Folder above ";
/// The text of the status line when no timer runs.
const NO_TIMER: &str = "no timer";
/// The title of the frame of the template picker.
const TEMPLATE_TITLE: &str = " New note from template ";
/// The bottom border of the template picker.
const TEMPLATE_BOTTOM: &str = " Enter choose  Esc cancels ";
/// The title of the frame of the help screen.
const HELP_TITLE: &str = " Keys that work now ";
/// The text at the bottom of the frame of the help screen.
const HELP_CLOSE: &str = " Esc closes ";
/// The bottom border of the help screen when its rows do not fit.
const HELP_SCROLL: &str = " j/k scroll  Esc closes ";
/// The text at the bottom of the frame of the help screen when some
/// columns do not fit.
const HELP_CUT: &str = " more keys: widen the terminal ";
/// The cells between the panel of the help screen and each edge of the
/// screen.
const HELP_MARGIN: u16 = 1;
/// The empty columns inside the border of the help panel, at its left and
/// at its right.
const HELP_PADDING: u16 = 1;
/// The columns that the border and the padding of a floating panel take.
const PANEL_FRAME_COLUMNS: u16 = 2 * HELP_PADDING + 2;
/// The rows that the border of a floating panel takes.
const PANEL_FRAME_ROWS: u16 = 2;
/// The space between two columns of the help screen.
const HELP_COLUMN_GAP: &str = "    ";
/// The mark before an error in the status line.
const ERROR_MARK: &str = "!";
/// The smallest terminal that the interface draws in. A smaller terminal
/// shows only a message about its size. At this size the bottom rows, the
/// tabs, and a list of a few rows fit.
pub const MIN_WIDTH: u16 = 40;
/// See [`MIN_WIDTH`].
pub const MIN_HEIGHT: u16 = 10;

/// The parts of the screen. Each pane has a frame, which is the pane with
/// its border, and an inner part for its contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    /// The row of tab names at the top.
    pub tabs: Rect,
    /// The frame of the folder above the shown folder, in the Notes tab of
    /// a wide terminal. It is `None` in every other case.
    pub parent_frame: Option<Rect>,
    /// The inner part of [`Areas::parent_frame`].
    pub parent: Option<Rect>,
    /// The frame of the list of the tab.
    pub list_frame: Rect,
    /// The bar with the names of the views, in the Agenda tab. It is `None`
    /// in every other tab. The bar is the first row inside the frame of the
    /// list.
    pub views: Option<Rect>,
    /// The inner part of [`Areas::list_frame`], below the bar of the views.
    pub list: Rect,
    /// The frame of the details of the selected row. It is `None` in a
    /// narrow terminal.
    pub detail_frame: Option<Rect>,
    /// The inner part of [`Areas::detail_frame`].
    pub detail: Option<Rect>,
    /// The frame of the preview of a note, above the details pane. It is
    /// `None` while the list shows no note, and in a narrow terminal.
    pub preview_frame: Option<Rect>,
    /// The inner part of [`Areas::preview_frame`].
    pub preview: Option<Rect>,
    /// The bottom rows: the timer and the message, and the keys.
    pub status: Rect,
}

/// The facts about the state that decide the layout. The default is a tab
/// with a list and a details pane, and no bottom row with keys.
#[derive(Debug, Clone, Copy, Default)]
struct Shape {
    /// The number of bottom rows with keys.
    key_rows: usize,
    /// The places of the lines between the panes.
    splits: Splits,
    /// The Agenda tab shows a grid of days.
    grid: bool,
    /// The Notes tab shows the folders, in three columns.
    browser: bool,
    /// The list shows a note, which has a preview.
    preview: bool,
    /// The Agenda tab shows the bar with the names of its views.
    views: bool,
}

/// The thing at a place of the screen that a click of the mouse acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The name of a tab.
    Tab(Tab),
    /// A scrollbar.
    Bar(Bar),
    /// A line between two panes.
    Divider(Divider),
    /// The name of a view of the Agenda tab.
    View(AgendaView),
    /// A row of a pane, by its position.
    Row(Focus, usize),
    /// A day of a grid of days.
    Day(Date),
    /// A pane, at a place of it without a row: its border, or the space
    /// below its last row. The preview of a note has no rows, so every
    /// place of the preview is its pane.
    Pane(Focus),
}

impl Areas {
    /// Returns the thing at a place of the screen. `offset` is the first
    /// row that the list shows. Where two things share a place, the first
    /// of this order wins:
    ///
    /// 1. The name of a tab.
    /// 2. A scrollbar. It is on the right border of its pane, which is
    ///    also a part of the line between two panes.
    /// 3. A line between two panes.
    /// 4. The name of a view of the Agenda tab.
    /// 5. The preview of a note.
    /// 6. A row of the details pane, a day of a grid of days, a row of
    ///    the first column of the Notes tab, and a row of the list.
    /// 7. The pane at that place.
    pub fn hit(&self, column: u16, row: u16, offset: usize, app: &App) -> Option<Hit> {
        // The day of a grid of days. Another place of the grid, such as
        // its border or the space next to the days, is a place of the pane.
        let day = || {
            let (selected, view) = app.grid_day().zip(app.agenda_view())?;
            self.day_at(column, row, view, selected, app.ganzhi())
        };
        if let Some(tab) = self.tab_at(column, row) {
            Some(Hit::Tab(tab))
        } else if let Some(bar) = self.bar_at(column, row, app) {
            Some(Hit::Bar(bar))
        } else if let Some(divider) = self.divider_at(column, row) {
            Some(Hit::Divider(divider))
        } else if let Some(view) = self.view_at(column, row) {
            Some(Hit::View(view))
        } else if self.in_preview(column, row) {
            Some(Hit::Pane(Focus::Preview))
        } else if let Some(index) = self.detail_row_at(column, row, app) {
            Some(Hit::Row(Focus::Detail, index))
        } else if let Some(date) = day() {
            Some(Hit::Day(date))
        } else if let Some(index) = self.parent_row_at(column, row, app) {
            Some(Hit::Row(Focus::Parent, index))
        } else if let Some(index) = self.row_at(column, row, offset, app.rows().len()) {
            Some(Hit::Row(Focus::List, index))
        } else {
            self.pane_at(column, row).map(Hit::Pane)
        }
    }

    /// Returns the parts of the screen for the tab that an app shows.
    ///
    /// - The Notes tab has three columns while it shows the folders: the
    ///   folder above, the shown folder, and the preview.
    /// - The Agenda tab has a bar with the names of its views above the
    ///   list. A grid of days gets more of the width than a list.
    /// - The bottom rows grow to show every key of the tab.
    pub fn for_app(screen: Rect, app: &App) -> Areas {
        Areas::with_keys(screen, app).0
    }

    /// Returns the parts of the screen for an app, with the entries of the
    /// bottom rows. The number of those rows is a part of the layout, so
    /// the drawing gets both from one look at the keys.
    fn with_keys(screen: Rect, app: &App) -> (Areas, Vec<Vec<Hint>>) {
        let keys = key_rows(app, screen.width);
        let shape = Shape {
            key_rows: keys.len(),
            splits: app.splits(),
            grid: app.grid_day().is_some(),
            browser: app.browser(),
            preview: app.preview_note().is_some(),
            views: app.agenda_view().is_some(),
        };
        (Areas::build(screen, shape), keys)
    }

    /// Returns the parts of the screen with a list and, in a wide terminal,
    /// a details pane, and one bottom row. The tests use this layout, which
    /// does not depend on an app.
    #[cfg(test)]
    pub fn new(screen: Rect) -> Areas {
        Areas::build(screen, Shape::default())
    }

    fn build(screen: Rect, shape: Shape) -> Areas {
        let Shape {
            splits,
            grid,
            browser,
            ..
        } = shape;
        let status_rows = cells(shape.key_rows).saturating_add(1);
        let [tabs, body, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(MIN_BODY_ROWS),
            Constraint::Length(status_rows),
        ])
        .areas(screen);

        let (parent_frame, list_frame, detail_frame) = if narrow(screen) {
            (None, body, None)
        } else if grid {
            let [list, day] = two_panes(body, splits.grid);
            (None, list, Some(day))
        } else if browser {
            let whole = u32::from(Splits::WHOLE);
            let [parent, list, preview] = Layout::horizontal([
                Constraint::Ratio(u32::from(splits.parent), whole),
                Constraint::Ratio(u32::from(splits.folder - splits.parent), whole),
                Constraint::Ratio(u32::from(Splits::WHOLE - splits.folder), whole),
            ])
            .areas(body);
            (Some(parent), list, Some(preview))
        } else {
            let [list, detail] = two_panes(body, splits.list);
            (None, list, Some(detail))
        };

        // A note has a preview to read, above the things that belong to
        // the note. The two share the place of the details pane.
        let mut detail_frame = detail_frame;
        let mut preview_frame = None;
        if let Some(whole) = detail_frame
            && shape.preview
        {
            let [preview, related] = Layout::vertical([
                Constraint::Percentage(PREVIEW_PERCENT),
                Constraint::Percentage(100 - PREVIEW_PERCENT),
            ])
            .areas(whole);
            preview_frame = Some(preview);
            detail_frame = Some(related);
        }

        // The part of a frame inside its border.
        let inner = |frame: Rect| frame.inner(Margin::new(1, 1));
        let mut list = inner(list_frame);
        let mut views = None;
        if shape.views {
            let [bar, below] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(list);
            views = Some(bar);
            list = below;
        }
        Areas {
            tabs,
            parent_frame,
            parent: parent_frame.map(inner),
            list_frame,
            views,
            list,
            detail_frame,
            detail: detail_frame.map(inner),
            preview_frame,
            preview: preview_frame.map(inner),
            status,
        }
    }

    /// Returns the tab whose name is at a place of the screen.
    pub fn tab_at(&self, column: u16, row: u16) -> Option<Tab> {
        label_at(self.tabs, column, row, Tab::ALL, tab_label)
    }

    /// Returns the line between two panes at a place of the screen. The
    /// line is the two columns of the borders where two frames meet.
    pub fn divider_at(&self, column: u16, row: u16) -> Option<Divider> {
        let place = Position::new(column, row);
        let on_line = |left: Rect, right: Rect| {
            (column == right.x || column + 1 == right.x)
                && (left.contains(place) || right.contains(place))
        };
        if let Some(detail) = self.detail_frame
            && on_line(self.list_frame, detail)
        {
            return Some(Divider::Detail);
        }
        if let Some(parent) = self.parent_frame
            && on_line(parent, self.list_frame)
        {
            return Some(Divider::Parent);
        }
        None
    }

    /// Returns the scrollbar at a place of the screen. A pane has a
    /// scrollbar on the right border of its frame while it has more rows
    /// than fit in it. On the rows of a scrollbar, the right border of the
    /// list is the scrollbar and not the line between the panes. The left
    /// border of the next pane still moves the line.
    pub fn bar_at(&self, column: u16, row: u16, app: &App) -> Option<Bar> {
        let on = |frame: Rect| {
            let (x, top, bottom) = bar_track(frame);
            column == x && row >= top && row <= bottom
        };
        if let Some(frame) = self.preview_frame
            && app.preview_limit() > 0
            && on(frame)
        {
            return Some(Bar::Preview);
        }
        if list_overflow(app, self) > 0 && on(self.list_frame) {
            return Some(Bar::List);
        }
        None
    }

    /// Returns what a press of the mouse on a row of a scrollbar does.
    /// `last` is the largest position of the pane, the number of rows that
    /// do not fit in it.
    pub fn bar_press(&self, bar: Bar, row: u16, last: usize) -> BarPress {
        let Some(frame) = self.bar_frame(bar) else {
            return BarPress::To(0);
        };
        let (_, top, bottom) = bar_track(frame);
        if row == top {
            BarPress::Up
        } else if row == bottom {
            BarPress::Down
        } else {
            BarPress::To(self.bar_place(bar, row, last))
        }
    }

    /// Returns the position of a pane for a row of its scrollbar, from 0 at
    /// the top of the track to `last` at its bottom. The track is between
    /// the two arrows. A row above or below the track, where the mouse can
    /// be during a drag, gives the first or the last position.
    pub fn bar_place(&self, bar: Bar, row: u16, last: usize) -> usize {
        let Some(frame) = self.bar_frame(bar) else {
            return 0;
        };
        let (_, top, bottom) = bar_track(frame);
        let (first, end) = (top.saturating_add(1), bottom.saturating_sub(1));
        if end <= first {
            return if row > first { last } else { 0 };
        }
        let along = usize::from(row.clamp(first, end) - first);
        let span = usize::from(end - first);
        // Round to the nearest position, so that the end of the track
        // reaches the last one.
        (along * last + span / 2) / span
    }

    fn bar_frame(&self, bar: Bar) -> Option<Rect> {
        match bar {
            Bar::List => Some(self.list_frame),
            Bar::Preview => self.preview_frame,
        }
    }

    /// Returns a column of the screen in thousandths of the width of the
    /// screen from its left side.
    pub fn place_of(&self, column: u16) -> u16 {
        let width = u32::from(self.tabs.width.max(1));
        let across = u32::from(column.saturating_sub(self.tabs.x));
        let place = across * u32::from(Splits::WHOLE) / width;
        u16::try_from(place)
            .unwrap_or(Splits::WHOLE)
            .min(Splits::WHOLE)
    }

    /// Returns the pane whose frame is at a place of the screen.
    pub fn pane_at(&self, column: u16, row: u16) -> Option<Focus> {
        let inside =
            |area: Option<Rect>| area.is_some_and(|area| area.contains(Position::new(column, row)));
        if inside(self.parent_frame) {
            Some(Focus::Parent)
        } else if inside(self.preview_frame) {
            Some(Focus::Preview)
        } else if inside(self.detail_frame) {
            Some(Focus::Detail)
        } else if inside(Some(self.list_frame)) {
            Some(Focus::List)
        } else {
            None
        }
    }

    /// Returns true if a place of the screen is in the preview of a note.
    pub fn in_preview(&self, column: u16, row: u16) -> bool {
        self.preview_frame
            .is_some_and(|area| area.contains(Position::new(column, row)))
    }

    /// Returns true if a place of the screen is in the frame of the list.
    pub fn in_list(&self, column: u16, row: u16) -> bool {
        self.list_frame.contains(Position::new(column, row))
    }

    /// Returns the view of the Agenda tab whose name is at a place of the
    /// screen.
    pub fn view_at(&self, column: u16, row: u16) -> Option<AgendaView> {
        label_at(self.views?, column, row, AgendaView::ALL, view_label)
    }

    /// Returns the day of a grid of days at a place of the screen. The
    /// grid starts at the top left corner of the list, and it has the size
    /// that the drawing gives it. `selected` is the selected day, which
    /// tells the month or the year that the grid shows. `ganzhi` is true
    /// when the calendar follows the 干支 months and years.
    pub fn day_at(
        &self,
        column: u16,
        row: u16,
        view: AgendaView,
        selected: Date,
        ganzhi: bool,
    ) -> Option<Date> {
        if !self.list.contains(Position::new(column, row)) {
            return None;
        }
        let (across, down) = (column - self.list.x, row - self.list.y);
        match view {
            AgendaView::Month => {
                let month = calendar::month(ganzhi, selected)?;
                let grid = Grid::for_month(&month, self.list.width, self.list.height);
                // A place at the right of the grid is no day.
                if across >= grid.width() {
                    return None;
                }
                month_date_at(&month, across, down, grid)
            }
            AgendaView::Year => {
                let year = calendar::year(ganzhi, selected)?;
                let layout =
                    YearGrid::fit(self.list.width, self.list.height, year.selected_index());
                year_date_at(&year, layout, across, down)
            }
            _ => None,
        }
    }

    /// Returns the position of the row of the first column of the Notes tab
    /// at a place of the screen.
    pub fn parent_row_at(&self, column: u16, row: u16, app: &App) -> Option<usize> {
        let area = self.parent?;
        let count = app.parent_rows().len();
        row_in(area, column, row, parent_offset(app, area.height), count)
    }

    /// Returns the position of the row of the details pane at a place of the
    /// screen.
    pub fn detail_row_at(&self, column: u16, row: u16, app: &App) -> Option<usize> {
        let area = self.detail?;
        let count = app.detail_rows().len();
        row_in(area, column, row, detail_offset(app, area.height), count)
    }

    /// Returns the position of the row of the list at a place of the screen.
    /// `offset` is the position of the first row that the list shows, and
    /// `count` is the number of rows of the list.
    pub fn row_at(&self, column: u16, row: u16, offset: usize, count: usize) -> Option<usize> {
        row_in(self.list, column, row, offset, count)
    }
}

/// Returns the position of the row of a pane at a place of the screen.
/// `offset` is the position of the first row that the pane shows, and
/// `count` is the number of rows of the pane. Returns `None` for a place
/// outside the pane and for a place below the last row.
fn row_in(area: Rect, column: u16, row: u16, offset: usize, count: usize) -> Option<usize> {
    if !area.contains(Position::new(column, row)) {
        return None;
    }
    let index = offset + usize::from(row - area.y);
    (index < count).then_some(index)
}

/// Returns the position of the first row that a pane with `height` rows
/// shows, so that the row at `selected` is in view. The pane scrolls only
/// as far as it must.
fn offset_for(selected: usize, height: u16) -> usize {
    (selected + 1).saturating_sub(usize::from(height))
}

/// What a press of the mouse on a scrollbar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarPress {
    /// The arrow at the top. It scrolls the pane one row up.
    Up,
    /// The arrow at the bottom. It scrolls the pane one row down.
    Down,
    /// The track. The pane goes to this position, and a drag starts.
    To(usize),
}

/// Returns the place of the scrollbar of a frame: its column, and its first
/// and last rows. The scrollbar is on the right border, between the two
/// corners, and its first and last rows are its arrows. The drawing puts it
/// there with `Margin::new(0, 1)`.
fn bar_track(frame: Rect) -> (u16, u16, u16) {
    let column = frame.x.saturating_add(frame.width.saturating_sub(1));
    let top = frame.y.saturating_add(1);
    let bottom = frame.y.saturating_add(frame.height.saturating_sub(2));
    (column, top, bottom)
}

/// Returns the number of rows of the list that do not fit in its pane. The
/// list can scroll down by this number of rows, and it has a scrollbar if
/// the number is not 0. A grid of days has no scrollbar.
pub fn list_overflow(app: &App, areas: &Areas) -> usize {
    if app.grid_day().is_some() {
        return 0;
    }
    app.rows()
        .len()
        .saturating_sub(usize::from(areas.list.height))
}

/// Returns two panes side by side. `split` is the right side of the first
/// pane, in thousandths of the width.
fn two_panes(body: Rect, split: u16) -> [Rect; 2] {
    let whole = u32::from(Splits::WHOLE);
    Layout::horizontal([
        Constraint::Ratio(u32::from(split), whole),
        Constraint::Ratio(u32::from(Splits::WHOLE - split), whole),
    ])
    .areas(body)
}

/// Returns the name of a tab as the top row shows it, such as ` 2 Next `.
/// The number is the key that selects the tab.
pub fn tab_label(tab: Tab) -> String {
    format!(" {} {} ", tab.index() + 1, tab.title())
}

/// Returns the name of a view of the Agenda tab as the bar shows it.
pub fn view_label(view: AgendaView) -> String {
    format!(" {} ", view.title())
}

/// Returns the number of columns that a text takes on the screen.
fn text_width(text: &str) -> usize {
    Span::raw(text).width()
}

/// Returns a number of cells as a size on the screen.
fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// Returns the item whose label is at a place of a bar. The labels sit
/// next to each other from the left side of the bar.
fn label_at<T: Copy>(
    bar: Rect,
    column: u16,
    row: u16,
    items: impl IntoIterator<Item = T>,
    label: impl Fn(T) -> String,
) -> Option<T> {
    if !bar.contains(Position::new(column, row)) {
        return None;
    }
    let mut start = bar.x;
    for item in items {
        let end = start.saturating_add(cells(text_width(&label(item))));
        if (start..end).contains(&column) {
            return Some(item);
        }
        start = end;
    }
    None
}

/// Returns the line of a bar of labels. The label of the open item has the
/// style `on`, and the other labels have the style `off`.
fn label_line<T: Copy + PartialEq>(
    items: impl IntoIterator<Item = T>,
    open: T,
    label: impl Fn(T) -> String,
    on: Style,
    off: Style,
) -> Line<'static> {
    let spans: Vec<Span> = items
        .into_iter()
        .map(|item| Span::styled(label(item), if item == open { on } else { off }))
        .collect();
    Line::from(spans)
}

/// Draws the scrollbar of a pane on the right border of its frame, between
/// the two corners, while the pane has rows that do not fit. `overflow` is
/// the number of those rows, and `position` is the first row in view.
/// [`bar_track`] gives the same place to the mouse.
fn draw_scrollbar(frame: &mut Frame, outer: Rect, overflow: usize, position: usize) {
    if overflow == 0 {
        return;
    }
    let mut state = ScrollbarState::new(overflow).position(position);
    frame.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight),
        outer.inner(Margin::new(0, 1)),
        &mut state,
    );
}

/// Draws the whole screen. `timer` is the phase of the pomodoro timer and
/// its line.
///
/// Returns what the drawing measured. That is how far the preview of a
/// note and the help screen can scroll. Returns `None` for a screen that
/// is too small, which shows neither.
pub fn draw(
    frame: &mut Frame,
    app: &App,
    list_state: &mut ListState,
    timer: Option<(Phase, &str)>,
) -> Option<Viewport> {
    if too_small(frame.area()) {
        draw_too_small(frame);
        return None;
    }
    let (areas, keys) = Areas::with_keys(frame.area(), app);
    draw_bars(frame, app, &areas);
    draw_frames(frame, app, &areas);
    if let Some(day) = app.grid_day() {
        if app.agenda_view() == Some(AgendaView::Year) {
            draw_year(frame, app, day, areas.list);
        } else {
            // A narrow terminal has no details pane, so the day goes below
            // the grid.
            let below = areas.detail.is_none().then(|| detail_lines(app));
            draw_calendar(frame, app, day, areas.list, below);
        }
    } else {
        draw_list(frame, app, &areas, list_state);
    }
    let preview_limit = draw_preview(frame, app, &areas);
    if let Some(area) = areas.detail {
        draw_detail(frame, app, area);
    }
    draw_status(frame, app, areas.status, keys, timer);
    if matches!(app.mode(), Mode::PickTemplate { .. }) {
        draw_templates(frame, app);
    }
    let help_limit = if app.help_open() {
        draw_help(frame, app)
    } else {
        0
    };
    Some(Viewport {
        preview_limit,
        help_limit,
    })
}

/// Draws the row of tab names at the top, and the bar with the names of the
/// views in the Agenda tab.
fn draw_bars(frame: &mut Frame, app: &App, areas: &Areas) {
    let selected = Theme::selected();
    let tabs = label_line(
        Tab::ALL,
        app.tab(),
        tab_label,
        selected.add_modifier(Modifier::BOLD),
        Theme::dim(),
    );
    frame.render_widget(Paragraph::new(tabs), areas.tabs);
    if let (Some(bar), Some(open)) = (areas.views, app.agenda_view()) {
        let views = label_line(AgendaView::ALL, open, view_label, selected, Style::new());
        frame.render_widget(Paragraph::new(views), bar);
    }
}

/// Draws the frame of each pane, and the first column of the Notes tab.
/// Each pane has a border with a title, so that a person can tell the panes
/// apart. The frame of the pane that has the focus stands out, and the
/// other frames are dim.
fn draw_frames(frame: &mut Frame, app: &App, areas: &Areas) {
    let theme = app.theme();
    let framed = |title: String, focus: Focus| {
        Block::bordered()
            .title(title)
            .border_style(theme.border(app.focus() == focus))
    };
    frame.render_widget(framed(list_title(app), Focus::List), areas.list_frame);
    if let Some(area) = areas.detail_frame {
        frame.render_widget(framed(detail_title(app).to_string(), Focus::Detail), area);
    }
    if let (Some(outer), Some(area)) = (areas.parent_frame, areas.parent) {
        frame.render_widget(framed(PARENT_TITLE.to_string(), Focus::Parent), outer);
        draw_parent(frame, app, area);
    }
}

/// Returns the lines of the details of the selected row. The first line is
/// their title, and it is bold.
fn detail_lines(app: &App) -> Vec<Line<'static>> {
    let theme = app.theme();
    app.detail_rows()
        .iter()
        .enumerate()
        .map(|(position, row)| {
            let line = theme.row(row, app.today());
            if position == 0 {
                line.patch_style(Theme::bold())
            } else {
                line
            }
        })
        .collect()
}

/// Draws the list of the tab, with a scrollbar while its rows do not fit.
fn draw_list(frame: &mut Frame, app: &App, areas: &Areas, list_state: &mut ListState) {
    let theme = app.theme();
    let items: Vec<ListItem> = app
        .rows()
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let item = ListItem::new(theme.row(row, app.today()));
            // While the mouse drags a task, the row under the mouse is the
            // place where the task goes. It is bold and underlined.
            if app
                .row_drag()
                .is_some_and(|(from, over)| over == index && over != from)
            {
                item.style(Theme::today())
            } else {
                item
            }
        })
        .collect();
    let list = List::new(items)
        .highlight_symbol(SELECTED_MARK)
        .highlight_style(Theme::selected());
    let height = usize::from(areas.list.height);
    let selected = (!app.rows().is_empty()).then(|| app.selected());
    match app.list_scroll() {
        // The mouse wheel scrolled the list. The list stays where the wheel
        // put it, and it marks the selected row only while the row is in
        // view. A list that marks a row scrolls to that row.
        Some(offset) => {
            let offset = offset.min(list_overflow(app, areas));
            *list_state.offset_mut() = offset;
            list_state.select(selected.filter(|row| (offset..offset + height).contains(row)));
        }
        // The list follows the selected row.
        None => list_state.select(selected),
    }
    frame.render_stateful_widget(list, areas.list, list_state);
    // The scrollbar shows the rows in view.
    draw_scrollbar(
        frame,
        areas.list_frame,
        list_overflow(app, areas),
        list_state.offset(),
    );
}

/// Draws the preview of a note, while the list shows a note. Returns the
/// number of its rows that do not fit in its pane, which is how far it can
/// scroll down. The value is 0 without a preview.
fn draw_preview(frame: &mut Frame, app: &App, areas: &Areas) -> usize {
    let (Some(outer), Some(area), Some(lines)) =
        (areas.preview_frame, areas.preview, preview_lines(app))
    else {
        return 0;
    };
    let block = Block::bordered()
        .title(PREVIEW_TITLE)
        .border_style(app.theme().border(app.focus() == Focus::Preview));
    frame.render_widget(block, outer);
    // The preview is text to read, so a long line goes on in the next row.
    // The preview scrolls only as far as its last row.
    let overflow = overflow_rows(&lines, area);
    let scroll = app.preview_scroll().min(overflow);
    let text = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((cells(scroll), 0));
    frame.render_widget(text, area);
    draw_scrollbar(frame, outer, overflow, scroll);
    overflow
}

/// Draws the details of the selected row. The details are a list, so that a
/// person can select a row of them. The selected row shows only while the
/// pane has the focus.
fn draw_detail(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus() == Focus::Detail;
    let items: Vec<ListItem> = detail_lines(app).into_iter().map(ListItem::new).collect();
    let mut pane = List::new(items);
    if focused {
        pane = pane
            .highlight_symbol(SELECTED_MARK)
            .highlight_style(Theme::selected());
    }
    let mut state = ListState::default().with_offset(detail_offset(app, area.height));
    state.select(focused.then(|| app.detail_selected()));
    frame.render_stateful_widget(pane, area, &mut state);
}

/// The help screen, laid out for one size of the screen.
struct HelpLayout {
    lines: Vec<Line<'static>>,
    /// The panel with its border.
    area: Rect,
    /// The number of rows that do not fit in the panel. The panel scrolls
    /// by this many rows.
    overflow: usize,
    /// The words on the bottom border.
    bottom: &'static str,
}

/// Lays out the help screen as a panel that floats in the middle of the
/// screen, over the panes. The panel is as large as its entries, with a
/// margin to the edges of the screen, so the screen around it stays in
/// view.
///
/// The entries go down in one column if the screen is high enough, and in
/// more columns if not, as many as the width allows. The rows that still
/// do not fit scroll. A column of keys is as wide as its longest keys, so
/// the words for the actions line up.
fn help_layout(app: &App, screen: Rect) -> HelpLayout {
    let entries = help(app);
    let around = 2 * HELP_MARGIN + PANEL_FRAME_COLUMNS;
    let most_rows = usize::from(screen.height.saturating_sub(around)).max(1);
    let most_width = usize::from(screen.width.saturating_sub(around));

    let pad = |text: &str, width: usize| {
        let gap = width.saturating_sub(text_width(text));
        format!("{text}{}", " ".repeat(gap))
    };
    let theme = app.theme();
    // Returns the lines of the entries in a number of columns, with the
    // rows spread evenly over them.
    let in_columns = |columns: usize| -> Vec<Line<'static>> {
        let rows = entries.len().div_ceil(columns).max(1);
        let mut lines: Vec<Vec<Span<'static>>> = vec![Vec::new(); rows];
        for (index, column) in entries.chunks(rows).enumerate() {
            let keys = column.iter().map(|entry| text_width(&entry.keys));
            let actions = column.iter().map(|entry| text_width(entry.action));
            let (keys, actions) = (keys.max().unwrap_or(0), actions.max().unwrap_or(0));
            for (line, entry) in lines.iter_mut().zip(column) {
                if index > 0 {
                    line.push(Span::raw(HELP_COLUMN_GAP));
                }
                line.push(Span::styled(pad(&entry.keys, keys), theme.key()));
                line.push(Span::raw(KEY_GAP));
                line.push(Span::styled(pad(entry.action, actions), Theme::dim()));
            }
        }
        lines.into_iter().map(Line::from).collect()
    };
    let content_width = |lines: &[Line]| lines.iter().map(Line::width).max().unwrap_or(0);
    // Use as few columns as the height allows, and fewer while the columns
    // are wider than the screen.
    let mut columns = entries.len().div_ceil(most_rows).max(1);
    let mut lines = in_columns(columns);
    while columns > 1 && content_width(&lines) > most_width {
        columns -= 1;
        lines = in_columns(columns);
    }
    let content = content_width(&lines);
    let overflow = lines.len().saturating_sub(most_rows);
    // A single column that is wider than the screen is cut off at the
    // right. The frame then says so, so that no key is hidden without a
    // word.
    let bottom = if content > most_width {
        HELP_CUT
    } else if overflow > 0 {
        HELP_SCROLL
    } else {
        HELP_CLOSE
    };
    let area = floating_panel(screen, content, lines.len(), [HELP_TITLE, bottom]);
    HelpLayout {
        lines,
        area,
        overflow,
        bottom,
    }
}

/// Returns the number of rows of the help screen that do not fit on a
/// screen. The help screen can scroll down by this number of rows. The
/// drawing measures the same number. The tests use this function.
#[cfg(test)]
pub fn help_overflow(app: &App, screen: Rect) -> usize {
    if app.help_open() {
        help_layout(app, screen).overflow
    } else {
        0
    }
}

/// Returns the place of a panel that floats in the middle of the screen,
/// over the panes. The panel is as large as its contents, its titles, its
/// border, and its padding, with a margin to the edges of the screen, so
/// the screen around it stays in view.
fn floating_panel(screen: Rect, content_width: usize, rows: usize, titles: [&str; 2]) -> Rect {
    let titles = titles.into_iter().map(text_width).max().unwrap_or(0);
    let width = cells(content_width.max(titles))
        .saturating_add(PANEL_FRAME_COLUMNS)
        .min(screen.width.saturating_sub(2 * HELP_MARGIN));
    let height = cells(rows)
        .saturating_add(PANEL_FRAME_ROWS)
        .min(screen.height.saturating_sub(2 * HELP_MARGIN));
    Rect {
        x: screen.x + screen.width.saturating_sub(width) / 2,
        y: screen.y + screen.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

/// Returns the frame of a floating panel, with a title at the top and the
/// keys that work in the panel at the bottom.
fn panel_block(app: &App, title: &'static str, bottom: &'static str) -> Block<'static> {
    Block::bordered()
        .title(title)
        .title_bottom(bottom)
        .padding(Padding::horizontal(HELP_PADDING))
        .border_style(app.theme().border(true))
}

/// Draws the floating template picker in the middle of the screen.
fn draw_templates(frame: &mut Frame, app: &App) {
    let Mode::PickTemplate {
        templates,
        selected,
    } = app.mode()
    else {
        return;
    };
    let longest = templates
        .iter()
        .map(|name| text_width(name) + SELECTED_MARK.len())
        .max()
        .unwrap_or(0);
    let area = floating_panel(
        frame.area(),
        longest,
        templates.len(),
        [TEMPLATE_TITLE, TEMPLATE_BOTTOM],
    );
    let block = panel_block(app, TEMPLATE_TITLE, TEMPLATE_BOTTOM);
    let inner = block.inner(area);
    let items: Vec<ListItem> = templates
        .iter()
        .map(|name| ListItem::new(name.as_str()))
        .collect();
    let list = List::new(items)
        .highlight_symbol(SELECTED_MARK)
        .highlight_style(Theme::selected());
    let mut state = ListState::default();
    state.select(Some(*selected));
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    frame.render_stateful_widget(list, inner, &mut state);
    let overflow = templates.len().saturating_sub(usize::from(inner.height));
    draw_scrollbar(frame, area, overflow, state.offset());
}

/// Draws the help screen. See [`help_layout`]. Returns the number of its
/// rows that do not fit, which is how far it can scroll down.
fn draw_help(frame: &mut Frame, app: &App) -> usize {
    let layout = help_layout(app, frame.area());
    let area = layout.area;
    let block = panel_block(app, HELP_TITLE, layout.bottom);
    let text_area = block.inner(area);
    let scroll = app.help_scroll().min(layout.overflow);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    frame.render_widget(
        Paragraph::new(layout.lines).scroll((cells(scroll), 0)),
        text_area,
    );
    // A help screen that scrolls has a scrollbar on its right border, as a
    // pane has.
    draw_scrollbar(frame, area, layout.overflow, scroll);
    layout.overflow
}

/// Returns true if a screen is too narrow for the panes beside the list.
/// It shows only the list then.
pub fn narrow(screen: Rect) -> bool {
    screen.width < WIDE
}

/// Returns true if a screen is smaller than [`MIN_WIDTH`] by
/// [`MIN_HEIGHT`]. The interface then draws only a message about the size.
pub fn too_small(screen: Rect) -> bool {
    screen.width < MIN_WIDTH || screen.height < MIN_HEIGHT
}

/// Draws the message for a screen that is too small, in the middle of the
/// screen. The message says the size that the interface needs, and the
/// size of the screen now.
fn draw_too_small(frame: &mut Frame) {
    let area = frame.area();
    let lines = vec![
        Line::from("The terminal is too small.").centered(),
        Line::from(format!(
            "Make it at least {MIN_WIDTH}x{MIN_HEIGHT}. It is {}x{}.",
            area.width, area.height
        ))
        .centered(),
        Line::styled("Ctrl+C quits.", Theme::dim()).centered(),
    ];
    let rows = cells(lines.len());
    let top = area.height.saturating_sub(rows) / 2;
    let middle = Rect {
        y: area.y.saturating_add(top),
        height: area.height.saturating_sub(top),
        ..area
    };
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), middle);
}

/// Returns the lines of the preview of a note. Returns `None` while the
/// list shows no note.
///
/// - If the config file names a program for the preview, the lines are
///   what the program printed, with its colors.
/// - Without a program, the lines are the built-in preview: the title, the
///   type, and the tags of the note, and then its text as it is in the
///   file.
fn preview_lines(app: &App) -> Option<Vec<Line<'static>>> {
    if let Some(lines) = app.external_preview() {
        return Some(app.theme().external(lines.to_vec()));
    }
    // In the lines above the text, the title is bold, and the type and the
    // tags are dim.
    let mut lines: Vec<Line<'static>> = app
        .preview_header()?
        .into_iter()
        .enumerate()
        .map(|(position, line)| {
            let style = if position == 0 {
                Theme::bold()
            } else {
                Theme::dim()
            };
            Line::styled(line, style)
        })
        .collect();
    lines.push(Line::default());
    lines.extend(
        app.preview_body()?
            .lines()
            .map(|line| Line::from(line.to_string())),
    );
    Some(lines)
}

/// Returns the number of rows of some lines that do not fit in a pane, when
/// a long line goes on in the next row. The number is an estimate. A line
/// that breaks between two words can take one row more.
fn overflow_rows(lines: &[Line], pane: Rect) -> usize {
    let width = usize::from(pane.width.max(1));
    let rows: usize = lines
        .iter()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum();
    rows.saturating_sub(usize::from(pane.height))
}

/// Returns the number of rows of the preview of a note that do not fit in
/// its pane. The preview can scroll down by this number of rows. The value
/// is 0 if the whole preview is in view, and then the preview has no
/// scrollbar and does not scroll. The drawing measures the same number. The
/// tests use this function.
#[cfg(test)]
pub fn preview_overflow(app: &App, areas: &Areas) -> usize {
    let (Some(area), Some(lines)) = (areas.preview, preview_lines(app)) else {
        return 0;
    };
    overflow_rows(&lines, area)
}

/// Draws the first column of the Notes tab. The column shows the folder
/// above the shown folder, with the shown folder marked.
fn draw_parent(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app.parent_rows();
    let theme = app.theme();
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| ListItem::new(theme.row(row, app.today())))
        .collect();
    // While the column has the focus, the selected row is reversed, as in
    // a list. Without the focus, the folder that the list shows is bold.
    let focused = app.focus() == Focus::Parent;
    let (selected, style) = if focused {
        (Some(app.parent_cursor()), Theme::selected())
    } else {
        (app.parent_selected(), Theme::bold())
    };
    let list = List::new(items).highlight_style(style);
    let mut state = ListState::default().with_offset(parent_offset(app, area.height));
    state.select(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

/// Returns the position of the first row that the first column of the
/// Notes tab shows, for a pane with a number of rows. The column scrolls so
/// that its marked row is in view. The drawing and the mouse use the same
/// position.
pub fn parent_offset(app: &App, height: u16) -> usize {
    let marked = if app.focus() == Focus::Parent {
        app.parent_cursor()
    } else {
        app.parent_selected().unwrap_or(0)
    };
    offset_for(marked, height)
}

/// Draws the month grid in a part of the screen. A part that is large
/// enough gets a grid with a border around each day, and the contents of
/// the day inside. `below` is the text about the selected day, for a
/// terminal without a details pane.
fn draw_calendar(
    frame: &mut Frame,
    app: &App,
    day: Date,
    area: Rect,
    below: Option<Vec<Line<'static>>>,
) {
    let theme = app.theme();
    let Some(month) = calendar::month(app.ganzhi(), day) else {
        return;
    };
    let items = app.month_items(month.first(), month.last());
    let weeks = month.weeks();
    let grid = Grid::for_month(&month, area.width, area.height);
    if grid.is_compact() {
        let mut lines = vec![Line::styled(month.title.clone(), Theme::bold())];
        lines.extend(month_lines(
            app,
            day,
            &month,
            &items,
            grid.cell_width,
            month.ganzhi,
        ));
        if let Some(below) = below {
            lines.push(Line::default());
            lines.extend(below);
        }
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }

    frame.render_widget(
        Paragraph::new(month.title.clone()).style(Theme::bold()),
        area,
    );
    let label_row = Rect::new(area.x, area.y.saturating_add(1), area.width, 1);
    let labels = weekday_line(theme, usize::from(grid.cell_width), WEEKDAY_INDENT);
    frame.render_widget(Paragraph::new(labels), area.intersection(label_row));

    // Two days that are next to each other share one line of their
    // borders, so each box is one column wider and one row higher than the
    // distance to the next day. `item_rows` is the number of rows inside
    // the border of a day.
    let item_rows = usize::from(grid.cell_height.saturating_sub(SHARED_BORDER));
    let mut cells: Vec<(Date, Rect)> = Vec::new();
    for (week_index, week) in (0u16..).zip(&weeks) {
        for (day_index, cell) in (0u16..).zip(week) {
            let Some(date) = cell else {
                continue;
            };
            let cell_area = Rect::new(
                area.x.saturating_add(day_index * grid.cell_width),
                area.y
                    .saturating_add(HEADER_ROWS)
                    .saturating_add(week_index * grid.cell_height),
                grid.cell_width.saturating_add(SHARED_BORDER),
                grid.cell_height.saturating_add(SHARED_BORDER),
            );
            cells.push((*date, area.intersection(cell_area)));
        }
    }
    // Draw the selected day last, so that its border stands out on every
    // side, also on the lines that it shares.
    cells.sort_by_key(|(date, _)| *date == day);
    for (date, cell_area) in cells {
        // The number of the day is in the top border.
        let label = match (month.ganzhi, GanZhi::of(date)) {
            (true, Some(ganzhi)) => format!(" {} {} ", date.day(), ganzhi.day),
            _ => format!(" {} ", date.day()),
        };
        let number = Span::styled(label, day_style(date, app.today(), day));
        let border = Block::bordered()
            .title(Line::from(number))
            .border_style(theme.border(date == day))
            .merge_borders(MergeStrategy::Exact);
        let inside = border.inner(cell_area);
        frame.render_widget(border, cell_area);
        let day_items = items.get(&date).map_or(&[][..], Vec::as_slice);
        let lines = day_lines(theme, day_items, item_rows);
        frame.render_widget(Paragraph::new(lines), inside);
    }
}

/// Returns the style of the number of a day in a grid. Today is bold and
/// underlined, and the selected day is reversed.
fn day_style(date: Date, today: Date, selected: Date) -> Style {
    let style = if date == today {
        Theme::today()
    } else {
        Style::new()
    };
    if date == selected {
        style.add_modifier(Modifier::REVERSED)
    } else {
        style
    }
}

/// Returns the line with the names of the weekdays. Each name has the width
/// of one day, after an indent.
fn weekday_line(theme: Theme, cell_width: usize, indent: &str) -> Line<'static> {
    let mut spans = vec![Span::raw(indent.to_string())];
    for label in WEEKDAY_SHORT_NAMES {
        spans.push(Span::styled(
            format!("{label:<cell_width$}"),
            theme.weekday(),
        ));
    }
    Line::from(spans)
}

/// Returns the lines of a day of a large grid, inside its border. If the
/// day has more lines than rows, the last row shows how many do not fit.
fn day_lines(theme: Theme, items: &[DayItem], rows: usize) -> Vec<Line<'static>> {
    let styled = |item: &DayItem| theme.day_item(item);
    if items.len() <= rows {
        return items.iter().map(styled).collect();
    }
    let shown = rows.saturating_sub(1);
    let mut lines: Vec<Line<'static>> = items.iter().take(shown).map(styled).collect();
    if rows > 0 {
        lines.push(Line::styled(
            format!("+{} more", items.len() - shown),
            Theme::dim(),
        ));
    }
    lines
}

/// Returns the lines of the small grid of a month: the names of the
/// weekdays, and one line for each week. The selected day is reversed,
/// today is bold and underlined, and a mark follows a day that has
/// something.
fn month_lines(
    app: &App,
    day: Date,
    month: &Month,
    items: &BTreeMap<Date, Vec<DayItem>>,
    cell_width: u16,
    show_ganzhi: bool,
) -> Vec<Line<'static>> {
    let cell_width = usize::from(cell_width);
    let mut lines = vec![weekday_line(app.theme(), cell_width, "")];
    for week in month.weeks() {
        let mut spans = Vec::new();
        for cell in week {
            let Some(date) = cell else {
                spans.push(Span::raw(" ".repeat(cell_width)));
                continue;
            };
            let style = day_style(date, app.today(), day);
            spans.push(Span::styled(format!("{:>2}", date.day()), style));
            let mark = if items.contains_key(&date) {
                DAY_MARK
            } else {
                NO_MARK
            };
            spans.push(Span::raw(mark));
            if show_ganzhi {
                match GanZhi::of(date) {
                    Some(ganzhi) => spans.push(Span::styled(ganzhi.day.to_string(), style)),
                    None => spans.push(Span::raw("    ")),
                }
            } else {
                spans.push(Span::raw(CELL_GAP));
            }
        }
        lines.push(Line::from(spans));
    }
    lines
}

/// Draws the 12 months of the year of a day, each as a small grid in a
/// border with the name of the month. The border of the month of the
/// selected day stands out. The months that do not fit below the part of
/// the screen do not show.
fn draw_year(frame: &mut Frame, app: &App, day: Date, area: Rect) {
    let theme = app.theme();
    let Some(year) = calendar::year(app.ganzhi(), day) else {
        return;
    };
    let (Some(first), Some(last)) = (year.first(), year.last()) else {
        return;
    };
    let items = app.month_items(first, last);
    let layout = YearGrid::fit(area.width, area.height, year.selected_index());
    for (index, month) in year.months().iter().enumerate() {
        let Some((across, down)) = layout.origin(index) else {
            continue;
        };
        let place = Rect::new(
            area.x.saturating_add(across),
            area.y.saturating_add(down),
            MONTH_WIDTH,
            MONTH_HEIGHT,
        );
        let place = area.intersection(place);
        let selected = index == year.selected_index();
        let border = Block::bordered()
            .title(format!(" {} ", month.short_title))
            .title_style(if selected {
                Theme::bold()
            } else {
                Style::new()
            })
            .border_style(theme.border(selected));
        let inside = border.inner(place);
        frame.render_widget(border, place);
        let lines = month_lines(app, day, month, &items, Grid::COMPACT.cell_width, false);
        frame.render_widget(Paragraph::new(lines), inside);
    }
}

/// Returns the position of the first row that the details pane shows, for
/// a pane with a number of rows. The pane scrolls so that the selected row
/// is in view. The drawing and the mouse use the same position.
pub fn detail_offset(app: &App, height: u16) -> usize {
    if app.focus() != Focus::Detail {
        return 0;
    }
    offset_for(app.detail_selected(), height)
}

/// Returns the title of the frame of the list: the name of the tab and the
/// number of its rows, or the shown folder in the Notes tab. The number
/// does not count the titles in a list, such as the name of a day.
fn list_title(app: &App) -> String {
    if app.browser() {
        return format!(" {}{SEPARATOR} ", app.folder());
    }
    if let Some(day) = app.grid_day() {
        if let Some(ganzhi) = app.ganzhi_of(day) {
            return format!(" {} · {} ", app.tab().title(), ganzhi.year_label());
        }
        return format!(" {} ", app.tab().title());
    }
    let count = app.rows().iter().filter(|row| !row.kind.is_text()).count();
    format!(" {} ({count}) ", app.tab().title())
}

/// Returns the title of the frame of the details pane.
fn detail_title(app: &App) -> &'static str {
    if app.grid_day().is_some() {
        DAY_TITLE
    } else if app.preview_note().is_some() {
        RELATED_TITLE
    } else if app.tab() == Tab::Notes {
        FOLDER_TITLE
    } else {
        DETAIL_TITLE
    }
}

/// Returns the lines of keys for the bottom rows, for a screen of a width.
/// A key and its action stay on one line. There are at most `MAX_KEY_ROWS`
/// lines, so that the keys cannot take the whole screen. The tests read the
/// bottom rows as text with this function.
#[cfg(test)]
pub fn key_lines(app: &App, width: u16) -> Vec<String> {
    key_rows(app, width)
        .iter()
        .map(|row| {
            let items: Vec<String> = row
                .iter()
                .map(|hint| format!("{} {}", hint.keys_text(), hint.action))
                .collect();
            format!("{KEY_INDENT}{}", items.join(KEY_GAP))
        })
        .collect()
}

/// Returns the entries of each bottom row, for a screen of a width.
fn key_rows(app: &App, width: u16) -> Vec<Vec<Hint>> {
    let width = usize::from(width);
    let mut rows: Vec<Vec<Hint>> = Vec::new();
    // The number of columns that the last row has in use.
    let mut used = 0;
    for hint in hints(app) {
        let item = hint.width();
        match rows.last_mut() {
            Some(row) if used + KEY_GAP.len() + item <= width => {
                row.push(hint);
                used += KEY_GAP.len() + item;
            }
            _ => {
                rows.push(vec![hint]);
                used = KEY_INDENT.len() + item;
            }
        }
    }
    rows.truncate(MAX_KEY_ROWS);
    rows
}

/// Returns the key of the bottom rows at a place of the screen. A click on
/// a key does what the key does.
///
/// An entry of the bottom rows can have two keys, as in `x/X done`. A place
/// on one of the two keys gives that key. A place on the word for the
/// action gives the first key. A place on a text that is not one key, such
/// as `1-6`, gives no key.
pub fn key_at(app: &App, areas: &Areas, column: u16, row: u16) -> Option<KeyEvent> {
    let status = areas.status;
    if !status.contains(Position::new(column, row)) {
        return None;
    }
    // The first bottom row has the timer and the message.
    let line = usize::from(row.checked_sub(status.y.saturating_add(1))?);
    let rows = key_rows(app, status.width);
    let column = usize::from(column);
    let mut start = usize::from(status.x) + KEY_INDENT.len();
    for hint in rows.get(line)? {
        let end = start + hint.width();
        if (start..end).contains(&column) {
            return hint.key_at(column - start);
        }
        start = end + KEY_GAP.len();
    }
    None
}

/// Draws the bottom rows. The first row has the timer, the filter, and the
/// message about the last action, or the input line, or the question
/// before the interface deletes a task. The rows below it have every key
/// that works now. `keys` has the entries of those rows, as the layout
/// counted them.
fn draw_status(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    keys: Vec<Vec<Hint>>,
    timer: Option<(Phase, &str)>,
) {
    let theme = app.theme();
    let dim = Theme::dim();
    let [first, below] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    // Each key stands out from the word for its action.
    let lines: Vec<Line> = keys
        .into_iter()
        .map(|row| {
            let mut spans = vec![Span::raw(KEY_INDENT)];
            for (position, hint) in row.into_iter().enumerate() {
                if position > 0 {
                    spans.push(Span::raw(KEY_GAP));
                }
                spans.push(Span::styled(hint.keys_text(), theme.key()));
                spans.push(Span::styled(format!(" {}", hint.action), dim));
            }
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), below);
    match app.mode() {
        Mode::Input { prompt, input, .. } => {
            let label = format!(" {}: ", app.prompt_label(*prompt));
            let [label_area, text_area] = Layout::horizontal([
                Constraint::Length(cells(text_width(&label))),
                Constraint::Min(1),
            ])
            .areas(first);
            frame.render_widget(Paragraph::new(label).style(dim), label_area);
            // A long line scrolls so that the cursor stays in view. One
            // column stays free for the cursor after the last character.
            let columns = usize::from(text_area.width.saturating_sub(1));
            let scroll = input.visual_scroll(columns);
            let text = Paragraph::new(input.value()).scroll((0, cells(scroll)));
            frame.render_widget(text, text_area);
            let cursor = input.visual_cursor().saturating_sub(scroll);
            let column = text_area.x.saturating_add(cells(cursor));
            frame.set_cursor_position((column, text_area.y));
        }
        Mode::ConfirmDelete(kind, index) => {
            // The question names the task. The text of the task comes
            // last, with the styles of a task, so that a narrow screen cuts
            // the text and not the question.
            let question = format!(" delete {}?  ", task_ref(*kind, *index));
            let text = app.task_text(*kind, *index).unwrap_or_default();
            let mut line = theme.task(&text, app.today());
            line.spans.insert(0, Span::styled(question, Theme::bold()));
            frame.render_widget(Paragraph::new(line), first);
        }
        Mode::MoveTo(kind, index) => {
            let question = format!(" move {} to which list?", task_ref(*kind, *index));
            frame.render_widget(Paragraph::new(question), first);
        }
        Mode::PickTemplate { .. } => {
            frame.render_widget(Paragraph::new(" choose a template").style(dim), first);
        }
        Mode::Normal => {
            // The timer has the color of its phase.
            let mut spans = vec![Span::raw(KEY_INDENT)];
            spans.push(match timer {
                Some((phase, text)) => Span::styled(text.to_string(), theme.timer(phase)),
                None => Span::styled(NO_TIMER, dim),
            });
            if !app.filter().is_empty() {
                // The filter has no color of its own, so it is bold.
                spans.push(Span::styled(
                    format!("   filter: {}", app.filter()),
                    Theme::bold(),
                ));
            }
            if app.message_is_error() {
                // An error has a mark, so that it stands out also without
                // colors.
                spans.push(Span::styled(
                    format!("   {ERROR_MARK} {}", app.message),
                    theme.error(),
                ));
            } else if !app.message.is_empty() {
                spans.push(Span::raw(format!("   {}", app.message)));
            }
            frame.render_widget(Paragraph::new(Line::from(spans)), first);
        }
    }
}

#[cfg(test)]
mod tests;
