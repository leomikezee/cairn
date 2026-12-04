//! The layout and the drawing of the full-screen interface.
//!
//! The layout is a function of the size of the terminal and of the state.
//! The drawing and the mouse use the same function, so a click always lands
//! on the thing that the screen shows at that place.

use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::merge::MergeStrategy;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Clear, List, ListItem, ListState, Padding, Paragraph, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Wrap,
};
use ratatui::Frame;

use std::collections::BTreeMap;

use cairn_core::ganzhi::GanZhi;
use cairn_core::storage::SEPARATOR;
use cairn_core::Date;

use crate::app::task_ref;

use super::calendar::{
    self as calendar, Grid, Month, YearGrid, HEADER_ROWS, MONTH_HEIGHT, MONTH_WIDTH, SHARED_BORDER,
    WEEKDAY_LABELS,
};
use super::keys::{help, hints, Hint};
use super::state::{AgendaView, App, Bar, Divider, Focus, Mode, Splits, Tab};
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
    /// a wide terminal. `None` in every other case.
    pub parent_frame: Option<Rect>,
    /// The inner part of [`Areas::parent_frame`].
    pub parent: Option<Rect>,
    /// The frame of the list of the tab.
    pub list_frame: Rect,
    /// The bar with the names of the views, in the Agenda tab. `None` in
    /// every other tab. The bar is the first row inside the frame of the
    /// list.
    pub views: Option<Rect>,
    /// The inner part of [`Areas::list_frame`], below the bar of the views.
    pub list: Rect,
    /// The frame of the details of the selected row. `None` in a narrow
    /// terminal.
    pub detail_frame: Option<Rect>,
    /// The inner part of [`Areas::detail_frame`].
    pub detail: Option<Rect>,
    /// The frame of the preview of a note, above the details pane. `None`
    /// while the list shows no note, and in a narrow terminal.
    pub preview_frame: Option<Rect>,
    /// The inner part of [`Areas::preview_frame`].
    pub preview: Option<Rect>,
    /// The bottom rows: the timer and the message, and the keys.
    pub status: Rect,
}

impl Areas {
    /// Returns the parts of the screen for the tab that an app shows.
    ///
    /// - The Notes tab has three columns while it shows the folders: the
    ///   folder above, the shown folder, and the preview.
    /// - The Agenda tab has a bar with the names of its views above the
    ///   list. A grid of days gets more of the width than a list.
    /// - The bottom rows grow to show every key of the tab.
    pub fn for_app(screen: Rect, app: &App) -> Areas {
        Areas::build(screen, Some(app))
    }

    /// Returns the parts of the screen with a list and, in a wide terminal,
    /// a details pane, and one bottom row. The tests use this layout, which
    /// does not depend on an app.
    #[cfg(test)]
    pub fn new(screen: Rect) -> Areas {
        Areas::build(screen, None)
    }

    fn build(screen: Rect, app: Option<&App>) -> Areas {
        let key_rows = app.map_or(0, |app| key_rows(app, screen.width).len());
        let status_rows = u16::try_from(key_rows)
            .unwrap_or(u16::MAX)
            .saturating_add(1);
        let [tabs, body, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(MIN_BODY_ROWS),
            Constraint::Length(status_rows),
        ])
        .areas(screen);
        let splits = app.map_or_else(Splits::default, App::splits);
        let grid = app.is_some_and(|app| app.grid_day().is_some());
        let browser = app.is_some_and(App::browser);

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
        if let Some(whole) = detail_frame {
            if app.is_some_and(|app| app.preview_note().is_some()) {
                let [preview, related] = Layout::vertical([
                    Constraint::Percentage(PREVIEW_PERCENT),
                    Constraint::Percentage(100 - PREVIEW_PERCENT),
                ])
                .areas(whole);
                preview_frame = Some(preview);
                detail_frame = Some(related);
            }
        }

        let mut list = inner(list_frame);
        let mut views = None;
        if app.is_some_and(|app| app.agenda_view().is_some()) {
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
        if !contains(self.tabs, column, row) {
            return None;
        }
        let mut start = self.tabs.x;
        for tab in Tab::ALL {
            let end = start + width(&tab_label(tab));
            if column >= start && column < end {
                return Some(tab);
            }
            start = end;
        }
        None
    }

    /// Returns the line between two panes at a place of the screen. The
    /// line is the two columns of the borders where two frames meet.
    pub fn divider_at(&self, column: u16, row: u16) -> Option<Divider> {
        let on_line = |left: Rect, right: Rect| {
            (column == right.x || column + 1 == right.x)
                && (contains(left, column, row) || contains(right, column, row))
        };
        if let Some(detail) = self.detail_frame {
            if on_line(self.list_frame, detail) {
                return Some(Divider::Detail);
            }
        }
        if let Some(parent) = self.parent_frame {
            if on_line(parent, self.list_frame) {
                return Some(Divider::Parent);
            }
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
        if let Some(frame) = self.preview_frame {
            if app.preview_limit() > 0 && on(frame) {
                return Some(Bar::Preview);
            }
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
        let inside = |area: Option<Rect>| area.is_some_and(|area| contains(area, column, row));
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
            .is_some_and(|area| contains(area, column, row))
    }

    /// Returns true if a place of the screen is in the frame of the list.
    pub fn in_list(&self, column: u16, row: u16) -> bool {
        contains(self.list_frame, column, row)
    }

    /// Returns the view of the Agenda tab whose name is at a place of the
    /// screen.
    pub fn view_at(&self, column: u16, row: u16) -> Option<AgendaView> {
        let bar = self.views?;
        if !contains(bar, column, row) {
            return None;
        }
        let mut start = bar.x;
        for view in AgendaView::ALL {
            let end = start + width(&view_label(view));
            if column >= start && column < end {
                return Some(view);
            }
            start = end;
        }
        None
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
        if !contains(self.list, column, row) {
            return None;
        }
        let (across, down) = (column - self.list.x, row - self.list.y);
        match view {
            AgendaView::Month => {
                let month = calendar::month(ganzhi, selected)?;
                let grid = if month.is_ganzhi() {
                    Grid::fit_ganzhi(self.list.width, self.list.height, month.weeks().len())
                } else {
                    Grid::fit(self.list.width, self.list.height, month.weeks().len())
                };
                // A place at the right of the grid is no day.
                if across >= grid.width() {
                    return None;
                }
                month.date_at(across, down, grid)
            }
            AgendaView::Year => {
                let year = calendar::year(ganzhi, selected)?;
                let layout =
                    YearGrid::fit(self.list.width, self.list.height, year.selected_number());
                year.date_at(layout, across, down)
            }
            _ => None,
        }
    }

    /// Returns the position of the row of the first column of the Notes tab
    /// at a place of the screen. `count` is the number of rows of the
    /// column.
    pub fn parent_row_at(&self, column: u16, row: u16, app: &App, count: usize) -> Option<usize> {
        let area = self.parent?;
        row_in(area, column, row, parent_offset(app, area.height), count)
    }

    /// Returns the position of the row of the details pane at a place of the
    /// screen. `count` is the number of rows of the details.
    pub fn detail_row_at(&self, column: u16, row: u16, app: &App, count: usize) -> Option<usize> {
        let area = self.detail?;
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
    if !contains(area, column, row) {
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
    /// The arrow at the top: one row up.
    Up,
    /// The arrow at the bottom: one row down.
    Down,
    /// The track: the pane goes to this position, and a drag starts.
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

/// Returns the part of a frame inside its border.
fn inner(frame: Rect) -> Rect {
    Rect::new(
        frame.x.saturating_add(1),
        frame.y.saturating_add(1),
        frame.width.saturating_sub(2),
        frame.height.saturating_sub(2),
    )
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

fn contains(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x
        && column < area.x.saturating_add(area.width)
        && row >= area.y
        && row < area.y.saturating_add(area.height)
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

/// Returns the number of columns of a text. The labels of the tabs, of the
/// views, and of the input line have only ASCII characters, so each
/// character takes one column.
fn width(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or(u16::MAX)
}

/// Draws the whole screen. `timer` is the line about the pomodoro timer.
pub fn draw(frame: &mut Frame, app: &App, list_state: &mut ListState, timer: Option<&str>) {
    if too_small(frame.area()) {
        draw_too_small(frame);
        return;
    }
    let areas = Areas::for_app(frame.area(), app);
    let theme = app.theme();
    let (today, due_keys) = (app.today(), app.due_keys());
    let selected_style = Theme::selected();

    let labels: Vec<Span> = Tab::ALL
        .into_iter()
        .map(|tab| {
            let style = if tab == app.tab() {
                selected_style.add_modifier(Modifier::BOLD)
            } else {
                Theme::dim()
            };
            Span::styled(tab_label(tab), style)
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(labels)), areas.tabs);

    // Each pane has a border with a title, so that a person can tell the
    // panes apart. The frame of the pane that has the focus stands out, and
    // the other frames are dim.
    let frame_style = |focus: Focus| theme.border(app.focus() == focus);
    let list_frame = Block::bordered()
        .title(list_title(app))
        .border_style(frame_style(Focus::List));
    frame.render_widget(list_frame, areas.list_frame);
    if let Some(area) = areas.detail_frame {
        let detail_frame = Block::bordered()
            .title(detail_title(app))
            .border_style(frame_style(Focus::Detail));
        frame.render_widget(detail_frame, area);
    }
    if let (Some(outer), Some(area)) = (areas.parent_frame, areas.parent) {
        let parent_frame = Block::bordered()
            .title(PARENT_TITLE)
            .border_style(frame_style(Focus::Parent));
        frame.render_widget(parent_frame, outer);
        draw_parent(frame, app, area);
    }

    // The first line of the details is their title.
    let detail: Vec<Line<'static>> = app
        .detail_rows()
        .iter()
        .enumerate()
        .map(|(position, row)| {
            let line = theme.row(row, today, due_keys);
            if position == 0 {
                line.patch_style(Theme::bold())
            } else {
                line
            }
        })
        .collect();
    if let (Some(bar), Some(open)) = (areas.views, app.agenda_view()) {
        let labels: Vec<Span> = AgendaView::ALL
            .into_iter()
            .map(|view| {
                let style = if view == open {
                    selected_style
                } else {
                    Style::new()
                };
                Span::styled(view_label(view), style)
            })
            .collect();
        frame.render_widget(Paragraph::new(Line::from(labels)), bar);
    }

    if let Some(day) = app.grid_day() {
        // A narrow terminal has no details pane, so the day goes below the
        // grid.
        let below = areas.detail.is_none().then(|| detail.clone());
        if app.agenda_view() == Some(AgendaView::Year) {
            draw_year(frame, app, day, areas.list);
        } else {
            draw_calendar(frame, app, day, areas.list, below);
        }
    } else {
        let items: Vec<ListItem> = app
            .rows()
            .iter()
            .map(|row| ListItem::new(theme.row(row, today, due_keys)))
            .enumerate()
            .map(|(index, item)| {
                // While the mouse drags a task, the row under the mouse is
                // the place where the task goes. It is bold and underlined.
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
            .highlight_style(selected_style);
        let height = usize::from(areas.list.height);
        let selected = (!app.rows().is_empty()).then(|| app.selected());
        match app.list_scroll() {
            // The mouse wheel scrolled the list. The list stays where the
            // wheel put it, and the selected row is marked only while it is
            // in view. A list that marks a row scrolls to that row.
            Some(offset) => {
                let last = app.rows().len().saturating_sub(height);
                let offset = offset.min(last);
                *list_state.offset_mut() = offset;
                list_state.select(selected.filter(|row| (offset..offset + height).contains(row)));
            }
            // The list follows the selected row.
            None => list_state.select(selected),
        }
        frame.render_stateful_widget(list, areas.list, list_state);
        // A list with more rows than the pane gets a scrollbar on the
        // right border of its frame. The scrollbar shows the rows in view.
        if app.rows().len() > height {
            let mut scroll = ScrollbarState::new(app.rows().len().saturating_sub(height))
                .position(list_state.offset());
            let track = areas.list_frame.inner(Margin::new(0, 1));
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight),
                track,
                &mut scroll,
            );
        }
    }

    if let (Some(outer), Some(area), Some(lines)) =
        (areas.preview_frame, areas.preview, preview_lines(app))
    {
        let preview_frame = Block::bordered()
            .title(PREVIEW_TITLE)
            .border_style(frame_style(Focus::Preview));
        frame.render_widget(preview_frame, outer);
        // The preview is text to read, so a long line goes on in the next
        // row. The preview scrolls only as far as its last row.
        let overflow = wrapped_rows(&lines, area.width).saturating_sub(usize::from(area.height));
        let scroll = app.preview_scroll().min(overflow);
        let text = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0));
        frame.render_widget(text, area);
        // A preview with more rows than its pane gets a scrollbar on the
        // right border of its frame.
        if overflow > 0 {
            let mut bar = ScrollbarState::new(overflow).position(scroll);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight),
                outer.inner(Margin::new(0, 1)),
                &mut bar,
            );
        }
    }

    if let Some(area) = areas.detail {
        // The details are a list, so that a person can select a row of
        // them. The selected row shows only while the pane has the focus.
        let focused = app.focus() == Focus::Detail;
        let items: Vec<ListItem> = detail.iter().cloned().map(ListItem::new).collect();
        let mut pane = List::new(items);
        if focused {
            pane = pane
                .highlight_symbol(SELECTED_MARK)
                .highlight_style(selected_style);
        }
        let mut state = ListState::default().with_offset(detail_offset(app, area.height));
        state.select(focused.then(|| app.detail_selected()));
        frame.render_stateful_widget(pane, area, &mut state);
    }

    draw_status(frame, app, areas.status, timer);
    if matches!(app.mode(), Mode::PickTemplate { .. }) {
        draw_templates(frame, app);
    }
    if app.help_open() {
        draw_help(frame, app);
    }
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
    // The border and the padding take this many cells on each axis.
    let frame_cells = 2 * HELP_PADDING + 2;
    let around = 2 * HELP_MARGIN + frame_cells;
    let most_rows = usize::from(screen.height.saturating_sub(around)).max(1);
    let most_width = usize::from(screen.width.saturating_sub(around));

    let text_width = |text: &str| Span::raw(text).width();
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
    // As few columns as the height allows, and fewer while they are wider
    // than the screen.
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
    let titles = text_width(HELP_TITLE).max(text_width(bottom));

    let cells = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
    let width = cells(content.max(titles))
        .saturating_add(frame_cells)
        .min(screen.width.saturating_sub(2 * HELP_MARGIN));
    let height = cells(lines.len())
        .saturating_add(2)
        .min(screen.height.saturating_sub(2 * HELP_MARGIN));
    let area = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + (screen.height - height) / 2,
        width,
        height,
    };
    HelpLayout {
        lines,
        area,
        overflow,
        bottom,
    }
}

/// Returns the number of rows of the help screen that do not fit on a
/// screen. The help screen can scroll down by this number of rows.
pub fn help_overflow(app: &App, screen: Rect) -> usize {
    if app.help_open() {
        help_layout(app, screen).overflow
    } else {
        0
    }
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
    let screen = frame.area();
    let text_width = |text: &str| Span::raw(text).width();
    let longest = templates
        .iter()
        .map(|name| text_width(name) + SELECTED_MARK.len())
        .max()
        .unwrap_or(0);
    let titles = text_width(TEMPLATE_TITLE).max(text_width(TEMPLATE_BOTTOM));
    let frame_cells = 2 * HELP_PADDING + 2;
    let cells = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
    let width = cells(longest.max(titles))
        .saturating_add(frame_cells)
        .min(screen.width.saturating_sub(2 * HELP_MARGIN));
    let height = cells(templates.len())
        .saturating_add(2)
        .min(screen.height.saturating_sub(2 * HELP_MARGIN));
    let area = Rect {
        x: screen.x + (screen.width.saturating_sub(width)) / 2,
        y: screen.y + (screen.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(TEMPLATE_TITLE)
        .title_bottom(TEMPLATE_BOTTOM)
        .padding(Padding::horizontal(HELP_PADDING))
        .border_style(app.theme().border(true));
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
    let visible = usize::from(inner.height);
    if templates.len() > visible {
        let mut bar =
            ScrollbarState::new(templates.len().saturating_sub(visible)).position(state.offset());
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight),
            area.inner(Margin::new(0, 1)),
            &mut bar,
        );
    }
}

/// Draws the help screen. See [`help_layout`].
fn draw_help(frame: &mut Frame, app: &App) {
    let layout = help_layout(app, frame.area());
    let area = layout.area;
    let block = Block::bordered()
        .title(HELP_TITLE)
        .title_bottom(layout.bottom)
        .padding(Padding::horizontal(HELP_PADDING))
        .border_style(app.theme().border(true));
    let text_area = block.inner(area);
    let scroll = app.help_scroll().min(layout.overflow);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    frame.render_widget(
        Paragraph::new(layout.lines).scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
        text_area,
    );
    // A help screen that scrolls has a scrollbar on its right border, as a
    // pane has.
    if layout.overflow > 0 {
        let mut bar = ScrollbarState::new(layout.overflow).position(scroll);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight),
            area.inner(Margin::new(0, 1)),
            &mut bar,
        );
    }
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
    let rows = u16::try_from(lines.len()).unwrap_or(u16::MAX);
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
    // The lines above the text: the title is bold, and the type and the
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

/// Returns the number of rows that some lines take in a pane of a width,
/// when a long line goes on in the next row. The number is an estimate. A
/// line that breaks between two words can take one row more.
fn wrapped_rows(lines: &[Line], width: u16) -> usize {
    let width = usize::from(width.max(1));
    lines
        .iter()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum()
}

/// Returns the number of rows of the preview of a note that do not fit in
/// its pane. The preview can scroll down by this number of rows. The value
/// is 0 if the whole preview is in view, and then the preview has no
/// scrollbar and does not scroll.
pub fn preview_overflow(app: &App, areas: &Areas) -> usize {
    let (Some(area), Some(lines)) = (areas.preview, preview_lines(app)) else {
        return 0;
    };
    wrapped_rows(&lines, area.width).saturating_sub(usize::from(area.height))
}

/// Draws the first column of the Notes tab: the folder above the shown
/// folder, with the shown folder marked.
fn draw_parent(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app.parent_rows();
    let theme = app.theme();
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| ListItem::new(theme.row(row, app.today(), app.due_keys())))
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
    let days = month.days();
    let items = match (days.first(), days.last()) {
        (Some(first), Some(last)) => app.month_items(*first, *last),
        _ => BTreeMap::new(),
    };
    let weeks = month.weeks();
    let grid = if month.is_ganzhi() {
        Grid::fit_ganzhi(area.width, area.height, weeks.len())
    } else {
        Grid::fit(area.width, area.height, weeks.len())
    };
    if grid.is_compact() {
        let mut lines = vec![Line::styled(month.title().to_string(), Theme::bold())];
        lines.extend(month_lines(
            app,
            day,
            &month,
            &items,
            grid.cell_width,
            month.is_ganzhi(),
        ));
        if let Some(below) = below {
            lines.push(Line::default());
            lines.extend(below);
        }
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }

    frame.render_widget(
        Paragraph::new(month.title().to_string()).style(Theme::bold()),
        area,
    );
    let label_row = Rect::new(area.x, area.y.saturating_add(1), area.width, 1);
    let labels = weekday_line(theme, usize::from(grid.cell_width), WEEKDAY_INDENT);
    frame.render_widget(Paragraph::new(labels), area.intersection(label_row));

    // Two days that are next to each other share one line of their
    // borders, so each box is one column wider and one row higher than the
    // distance to the next day. The rows inside the border of a day:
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
    // The selected day is drawn last, so that its border stands out on
    // every side, also on the lines that it shares.
    cells.sort_by_key(|(date, _)| *date == day);
    for (date, cell_area) in cells {
        // The number of the day is in the top border. Today is bold and
        // underlined.
        let mut number_style = Style::new();
        if date == app.today() {
            number_style = Theme::today();
        }
        if date == day {
            number_style = number_style.add_modifier(Modifier::REVERSED);
        }
        let label = match (month.is_ganzhi(), GanZhi::of(date)) {
            (true, Some(ganzhi)) => format!(" {} {} ", date.day(), ganzhi.day),
            _ => format!(" {} ", date.day()),
        };
        let number = Span::styled(label, number_style);
        let border = Block::bordered()
            .title(Line::from(number))
            .border_style(theme.border(date == day))
            .merge_borders(MergeStrategy::Exact);
        let inside = border.inner(cell_area);
        frame.render_widget(border, cell_area);
        let texts = items.get(&date).map_or(&[][..], Vec::as_slice);
        let lines = day_lines(theme, texts, item_rows);
        frame.render_widget(Paragraph::new(lines), inside);
    }
}

/// Returns the line with the names of the weekdays. Each name has the width
/// of one day, after an indent.
fn weekday_line(theme: Theme, cell_width: usize, indent: &str) -> Line<'static> {
    let mut spans = vec![Span::raw(indent.to_string())];
    for label in WEEKDAY_LABELS {
        spans.push(Span::styled(
            format!("{label:<cell_width$}"),
            theme.weekday(),
        ));
    }
    Line::from(spans)
}

/// Returns the lines of a day of a large grid, inside its border. If the
/// day has more lines than rows, the last row shows how many do not fit.
fn day_lines(theme: Theme, texts: &[String], rows: usize) -> Vec<Line<'static>> {
    let styled = |text: &String| theme.day_item(text);
    if texts.len() <= rows {
        return texts.iter().map(styled).collect();
    }
    let shown = rows.saturating_sub(1);
    let mut lines: Vec<Line<'static>> = texts.iter().take(shown).map(styled).collect();
    if rows > 0 {
        lines.push(Line::styled(
            format!("+{} more", texts.len() - shown),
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
    items: &BTreeMap<Date, Vec<String>>,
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
            let mut style = Style::new();
            if date == app.today() {
                style = Theme::today();
            }
            if date == day {
                style = style.add_modifier(Modifier::REVERSED);
            }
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
    let layout = YearGrid::fit(area.width, area.height, year.selected_number());
    for (index, month) in year.months().iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(1);
        let Some((across, down)) = layout.origin(number) else {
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
            .title(format!(" {} ", month.short_title()))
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
/// A key and its action stay on one line. The lines stop at a largest
/// number, so that the keys cannot take the whole screen. The tests read
/// the bottom rows as text with this function.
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
    if !contains(status, column, row) {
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
/// that works now.
fn draw_status(frame: &mut Frame, app: &App, area: Rect, timer: Option<&str>) {
    let theme = app.theme();
    let dim = Theme::dim();
    let [first, below] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    // Each key stands out from the word for its action.
    let lines: Vec<Line> = key_rows(app, area.width)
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
        Mode::Input { prompt, input } => {
            let label = format!(" {}: ", app.prompt_label(*prompt));
            let [label_area, text_area] =
                Layout::horizontal([Constraint::Length(width(&label)), Constraint::Min(1)])
                    .areas(first);
            frame.render_widget(Paragraph::new(label).style(dim), label_area);
            // A long line scrolls so that the cursor stays in view. One
            // column stays free for the cursor after the last character.
            let columns = usize::from(text_area.width.saturating_sub(1));
            let scroll = input.visual_scroll(columns);
            let text = Paragraph::new(input.value())
                .scroll((0, u16::try_from(scroll).unwrap_or(u16::MAX)));
            frame.render_widget(text, text_area);
            let cursor = input.visual_cursor().saturating_sub(scroll);
            let column = text_area
                .x
                .saturating_add(u16::try_from(cursor).unwrap_or(u16::MAX));
            frame.set_cursor_position((column, text_area.y));
        }
        Mode::ConfirmDelete(kind, index) => {
            // The question names the task. The text of the task comes
            // last, with the styles of a task, so that a narrow screen cuts
            // the text and not the question.
            let question = format!(" delete {}?  ", task_ref(kind, *index));
            let text = app.task_text(kind, *index).unwrap_or_default();
            let mut line = theme.task(&text, app.today(), app.due_keys());
            line.spans.insert(0, Span::styled(question, Theme::bold()));
            frame.render_widget(Paragraph::new(line), first);
        }
        Mode::MoveTo(kind, index) => {
            let question = format!(" move {} to which list?", task_ref(kind, *index));
            frame.render_widget(Paragraph::new(question), first);
        }
        Mode::PickTemplate { .. } => {
            frame.render_widget(Paragraph::new(" choose a template").style(dim), first);
        }
        Mode::Normal => {
            // The timer has the color of its phase.
            let mut spans = vec![Span::raw(KEY_INDENT)];
            spans.push(match timer {
                Some(text) => Span::styled(text.to_string(), theme.timer(text)),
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
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::{Date, MemoryStorage};
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::Terminal;
    use tui_input::Input;

    use crate::tui::state::Prompt;

    fn screen(width: u16, height: u16) -> Rect {
        Rect::new(0, 0, width, height)
    }

    #[test]
    fn a_wide_terminal_has_a_details_pane_and_a_narrow_one_does_not() {
        let wide = Areas::new(screen(100, 30));
        assert_eq!(wide.tabs, Rect::new(0, 0, 100, 1));
        assert_eq!(wide.status, Rect::new(0, 29, 100, 1));
        // Each pane has a frame, and its contents are inside the border.
        assert_eq!(wide.list_frame, Rect::new(0, 1, 55, 28));
        assert_eq!(wide.list, Rect::new(1, 2, 53, 26));
        assert_eq!(wide.detail_frame, Some(Rect::new(55, 1, 45, 28)));
        assert_eq!(wide.detail, Some(Rect::new(56, 2, 43, 26)));

        let narrow = Areas::new(screen(60, 20));
        assert_eq!(narrow.list_frame, Rect::new(0, 1, 60, 18));
        assert_eq!(narrow.list, Rect::new(1, 2, 58, 16));
        assert_eq!(narrow.detail_frame, None);
        assert_eq!(narrow.detail, None);
    }

    #[test]
    fn a_click_on_a_tab_name_finds_the_tab() {
        let areas = Areas::new(screen(100, 30));
        // The labels are " 1 Inbox ", " 2 Next ", and so on.
        assert_eq!(tab_label(Tab::Inbox), " 1 Inbox ");
        assert_eq!(areas.tab_at(0, 0), Some(Tab::Inbox));
        assert_eq!(areas.tab_at(8, 0), Some(Tab::Inbox));
        assert_eq!(areas.tab_at(9, 0), Some(Tab::Next));
        assert_eq!(areas.tab_at(16, 0), Some(Tab::Next));
        assert_eq!(areas.tab_at(17, 0), Some(Tab::Agenda));
        // After the last label, and below the row of tabs, no tab is found.
        assert_eq!(areas.tab_at(99, 0), None);
        assert_eq!(areas.tab_at(0, 1), None);
    }

    #[test]
    fn a_click_on_the_list_finds_the_row() {
        let areas = Areas::new(screen(100, 30));
        // The first row of the list is below the tabs and the border.
        assert_eq!(areas.row_at(3, 2, 0, 10), Some(0));
        assert_eq!(areas.row_at(3, 6, 0, 10), Some(4));
        // The list shows the rows from the offset.
        assert_eq!(areas.row_at(3, 6, 20, 40), Some(24));
        // A place below the last row, in the details pane, on the tabs, on
        // the border, or on the bottom row finds no row.
        assert_eq!(areas.row_at(3, 6, 0, 2), None);
        assert_eq!(areas.row_at(70, 6, 0, 10), None);
        assert_eq!(areas.row_at(3, 0, 0, 10), None);
        assert_eq!(areas.row_at(3, 1, 0, 10), None);
        assert_eq!(areas.row_at(0, 6, 0, 10), None);
        assert_eq!(areas.row_at(3, 29, 0, 10), None);
    }

    #[test]
    fn draws_the_tabs_the_list_the_details_and_the_status_line() {
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "Call Bob @phone due:2026-11-28\nOrder tiles +kitchen\n",
        )]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.move_by(1);

        let mut terminal = Terminal::new(TestBackend::new(100, 16)).unwrap();
        let mut list_state = ListState::default();
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    &app,
                    &mut list_state,
                    Some("work 18:42  Order tiles"),
                )
            })
            .unwrap();
        let text = terminal.backend().to_string();

        for part in [
            " 1 Inbox ",
            " 2 Next ",
            " 5 Notes ",
            "todo:1  Call Bob @phone due:2026-11-28",
            "> todo:2  Order tiles +kitchen",
            "project   +kitchen",
            "work 18:42  Order tiles",
            // The frames have titles, and the bottom rows have the keys.
            " Next (2) ",
            " Details ",
            "x/X done",
            "q quit",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
    }

    /// Returns the first column and the width of a part of the screen. The
    /// height of a pane depends on the number of bottom rows with keys.
    fn columns(area: Rect) -> (u16, u16) {
        (area.x, area.width)
    }

    /// The start of the line for a note that nothing belongs to.
    const NOTHING_RELATED_PART: &str = "Nothing belongs to this note";

    /// Asserts that the keys of the bottom rows have some parts and do not
    /// have other parts.
    fn assert_keys(app: &App, with: &[&str], without: &[&str]) {
        let keys = key_lines(app, 100).join("\n");
        for part in with {
            assert!(keys.contains(part), "{part:?} is missing from:\n{keys}");
        }
        for part in without {
            assert!(!keys.contains(part), "{part:?} is in:\n{keys}");
        }
    }

    #[test]
    fn a_click_on_a_key_of_the_bottom_rows_finds_the_key() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob +work\nSend mail\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let app = App::load(&storage, Config::default().rules(), today).unwrap();
        let areas = Areas::for_app(screen(200, 30), &app);
        // A wide screen has all the keys in one row, below the row with
        // the timer.
        let line = key_lines(&app, 200).join("\n");
        assert_eq!(key_lines(&app, 200).len(), 1);
        let row = areas.status.y + 1;
        let at = |text: &str, offset: usize| {
            let column = line.find(text).expect(text) + offset;
            key_at(&app, &areas, u16::try_from(column).unwrap(), row).map(|event| event.code)
        };
        // A place on a key, on the space after it, and on the word for its
        // action gives the key.
        let key = |character| Some(ratatui::crossterm::event::KeyCode::Char(character));
        assert_eq!(at("a add", 0), key('a'));
        assert_eq!(at("a add", 1), key('a'));
        assert_eq!(at("a add", 4), key('a'));
        assert_eq!(at("l right pane", 0), key('l'));
        // An entry with two keys gives the key under the mouse. The
        // separator and the word give the first key.
        assert_eq!(at("x/X done", 0), key('x'));
        assert_eq!(at("x/X done", 2), key('X'));
        assert_eq!(at("x/X done", 1), key('x'));
        assert_eq!(at("x/X done", 5), key('x'));
        // The key for the filter is the character that separates two keys.
        assert_eq!(at("/ filter", 0), key('/'));
        assert_eq!(at("/ filter", 3), key('/'));
        // The gap between two entries, the row with the timer, and a place
        // above the bottom rows give no key.
        let gap = line.find("a add").unwrap() - 1;
        assert_eq!(key_at(&app, &areas, u16::try_from(gap).unwrap(), row), None);
        assert_eq!(key_at(&app, &areas, 3, areas.status.y), None);
        assert_eq!(key_at(&app, &areas, 3, 5), None);
    }

    #[test]
    fn a_click_answers_the_question_before_a_delete() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.ask_delete();
        assert!(matches!(app.mode(), Mode::ConfirmDelete(..)));
        let areas = Areas::for_app(screen(100, 30), &app);
        let line = key_lines(&app, 100).join("\n");
        let row = areas.status.y + 1;
        let at = |text: &str| {
            let column = line.find(text).expect(text);
            key_at(&app, &areas, u16::try_from(column).unwrap(), row).map(|event| event.code)
        };
        assert_eq!(
            at("y delete"),
            Some(ratatui::crossterm::event::KeyCode::Char('y'))
        );
        // Every key except `y` cancels, so the entry presses one of them.
        assert_eq!(
            at("another key"),
            Some(ratatui::crossterm::event::KeyCode::Esc)
        );
        assert_eq!(at("cancel"), Some(ratatui::crossterm::event::KeyCode::Esc));
    }

    #[test]
    fn the_bottom_rows_have_only_the_keys_that_can_do_something() {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\n"),
            ("todo.txt", "Call Bob +work\nSend mail\n"),
            ("notes/plan.md", "# Plan\n"),
            ("notes/projects/tiles.md", "# Tiles\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();

        // The Next tab has two tasks, and the first one has a project.
        assert_keys(
            &app,
            &[
                "j/k move",
                "l right pane",
                "x/X done",
                "J/K move task",
                "p start timer",
                "q quit",
            ],
            &[
                "Tab/1-6 tab",
                "Enter next pane",
                "o/O pane",
                "stop timer",
                "b break",
                "r reload",
                "to todo",
                "open folder",
                "clear filter",
                "go to",
                "Bksp/Esc list",
            ],
        );
        // The second task has nothing to select in its details.
        app.move_by(1);
        assert_keys(&app, &["x/X done"], &["next pane", "o/O pane"]);

        // In the details pane, the selected row is the project of the
        // task. It is not a task, so the keys for a task are gone.
        app.select_first();
        app.toggle_focus();
        assert_keys(
            &app,
            &["Enter go to", "h left pane", "j/k move"],
            &["x/X done", "J/K move task", "Enter next pane", "o/O pane"],
        );

        // The Inbox tab has one task. It can go to the todo list, and it
        // has no other row to move to.
        app.set_tab(Tab::Inbox);
        assert_keys(
            &app,
            &["m to todo", "x/X done", "a add"],
            &["J/K move task", "j/k move", "M move to list"],
        );

        // The Notes tab starts in the folder of the notes, on a folder.
        // That folder is the top of the tab, so no key goes above it.
        app.set_tab(Tab::Notes);
        assert_keys(
            &app,
            &["l/Enter open folder", "o/O pane"],
            &["x/X done", "folder above", "Enter next pane"],
        );
        app.open_selected();
        // Inside a folder, on a note: `l` goes to the preview, so `o/O`
        // and Enter leave the bottom rows. Esc goes to the folder above
        // too, and `h` already shows that.
        assert_keys(
            &app,
            &["h/Bksp folder above", "l right pane"],
            &[
                "open folder",
                "x/X done",
                "Enter next pane",
                "o/O pane",
                "Esc folder above",
            ],
        );
        // A key has the same words in every pane where it does the same
        // thing. The preview and the first column have the keys back to
        // the list, as the details pane has.
        for pane in [Focus::Preview, Focus::Parent] {
            app.set_focus(pane);
            assert_eq!(app.focus(), pane);
            assert_keys(&app, &["a add", "q quit"], &["x/X done", "folder above"]);
        }
        app.set_focus(Focus::Preview);
        assert_keys(
            &app,
            &["j/k scroll", "h left pane"],
            &["g/G", "j/k move", "Enter next pane", "o/O pane"],
        );
        // No `h` or `l` goes from the first column to another pane, so
        // `o/O` shows there.
        app.set_focus(Focus::Parent);
        assert_keys(&app, &["j/k move", "l/Enter open", "o/O pane"], &["scroll"]);
        app.set_focus(Focus::List);

        // The schedule of the Agenda tab has no task here.
        app.set_tab(Tab::Agenda);
        assert_keys(&app, &["v/V view"], &["[/]", "x/X done", "Bksp"]);
        app.set_view(AgendaView::Month);
        assert_keys(
            &app,
            &["h/l day", "j/k week", "Enter day", "[/] month", ". today"],
            &["x/X done", "j/k move"],
        );
        app.set_view(AgendaView::Year);
        assert_keys(&app, &["Enter month", "[/] year"], &["Bksp", "[/] month"]);
        // The word after the keys is the size of the step in each view.
        app.set_view(AgendaView::Day);
        assert_keys(&app, &["[/] day", ". today"], &["[/] week"]);
        app.set_view(AgendaView::Week);
        assert_keys(&app, &["[/] week"], &["[/] day"]);
        app.set_view(AgendaView::Year);

        // No line is wider than the screen, and a narrow screen does not
        // give all its rows to the keys.
        for width in [30, 60, 100, 250] {
            let lines = key_lines(&app, width);
            assert!(lines.len() <= MAX_KEY_ROWS, "{width}");
            for line in &lines {
                assert!(line.chars().count() <= usize::from(width), "{line:?}");
            }
        }
        assert_eq!(key_lines(&app, 250).len(), 1);
    }

    /// Draws the screen of an app on a terminal of 100 by 20 and returns
    /// the text.
    fn drawn(app: &App) -> String {
        drawn_at(app, 100, 20)
    }

    /// Draws the screen of an app on a terminal of a size and returns the
    /// text.
    fn drawn_at(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut list_state = ListState::default();
        terminal
            .draw(|frame| draw(frame, app, &mut list_state, None))
            .unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn the_scrollbar_is_where_the_mouse_finds_it() {
        let lines: String = (1..=60).map(|number| format!("Task {number}\n")).collect();
        let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
        let today = Date::new(2026, 11, 27).unwrap();
        let app = App::load(&storage, Config::default().rules(), today).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let mut list_state = ListState::default();
        terminal
            .draw(|frame| draw(frame, &app, &mut list_state, None))
            .unwrap();
        let areas = Areas::for_app(Rect::new(0, 0, 100, 30), &app);
        let (column, top, bottom) = bar_track(areas.list_frame);
        let symbol = |row: u16| {
            terminal.backend().buffer()[(column, row)]
                .symbol()
                .to_string()
        };
        // The arrows are the first and the last rows of the scrollbar, and
        // the thumb is at the top of the track, because the list is at its
        // first row.
        assert_eq!(symbol(top), "▲");
        assert_eq!(symbol(bottom), "▼");
        assert_eq!(symbol(top + 1), "█");
        assert_eq!(areas.bar_at(column, top + 1, &app), Some(Bar::List));
        // The corners of the frame are not the scrollbar.
        assert_eq!(areas.bar_at(column, top - 1, &app), None);
        assert_eq!(areas.bar_at(column, bottom + 1, &app), None);
    }

    #[test]
    fn the_help_screen_floats_in_the_middle_and_shows_every_key() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob\nSend mail\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        assert_eq!(
            super::super::keys::action_for(&app, KeyCode::Char('?')),
            Some(super::super::keys::Action::Help)
        );
        assert!(key_lines(&app, 100)[0].starts_with(" ? help"));

        app.set_help(true);
        let text = drawn_at(&app, 100, 30);
        for part in [
            HELP_TITLE,
            HELP_CLOSE,
            // The keys of the longest entry set the column, so the word of
            // a shorter entry comes after spaces.
            "j/k/↓/↑ ",
            "Tab/1-6/Shift+Tab  tab",
            "Ctrl+C",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
        // The panel is in the middle and as large as its entries, so the
        // tabs and the start of the list stay in view around it.
        assert!(text.contains(" 2 Next "), "{text}");
        assert!(text.contains("> todo:1"), "{text}");
        let buffer = {
            let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
            let mut list_state = ListState::default();
            terminal
                .draw(|frame| draw(frame, &app, &mut list_state, None))
                .unwrap();
            terminal.backend().buffer().clone()
        };
        let (title, row) = place_of(&buffer, HELP_TITLE, 0).expect("the panel has a title");
        assert!(
            title > 20 && title < 50,
            "the title starts at column {title}"
        );
        assert!(row > 1, "the panel starts at row {row}");

        // On a screen of this size, every key fits, so the help does not
        // scroll.
        assert_eq!(help_overflow(&app, Rect::new(0, 0, 100, 30)), 0);
    }

    #[test]
    fn the_help_screen_scrolls_to_every_key_on_a_small_screen() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob\nSend mail\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_help(true);
        let screen = Rect::new(0, 0, MIN_WIDTH, 12);
        // A low and narrow screen has room for one column of few rows. The
        // rows that do not fit scroll, and the frame says how.
        let limit = help_overflow(&app, screen);
        assert!(limit > 0);
        app.set_help_limit(limit);
        let first = drawn_at(&app, MIN_WIDTH, 12);
        assert!(first.contains(HELP_SCROLL.trim()), "{first}");
        assert!(!first.contains(HELP_CUT.trim()), "{first}");

        // Each row comes into view as the help scrolls, down to the last
        // row, Ctrl+C.
        let mut seen = first;
        for _ in 0..limit {
            app.scroll_help(1);
            seen.push_str(&drawn_at(&app, MIN_WIDTH, 12));
        }
        for entry in help(&app) {
            assert!(
                seen.contains(entry.action),
                "{:?} never shows",
                entry.action
            );
        }
        assert!(seen.contains("Ctrl+C"), "{seen}");
        // The help stops at its last row, and it opens again at its first.
        app.scroll_help(5);
        assert_eq!(app.help_scroll(), limit);
        app.set_help(false);
        app.set_help(true);
        assert_eq!(app.help_scroll(), 0);
    }

    #[test]
    fn an_error_in_the_status_line_has_a_mark() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();

        app.message = "completed todo:1".to_string();
        let text = drawn(&app);
        assert!(text.contains("   completed todo:1"), "{text}");
        assert!(!text.contains("! completed"), "{text}");

        app.show_error("cannot write todo.txt".to_string());
        let text = drawn(&app);
        assert!(text.contains("   ! cannot write todo.txt"), "{text}");
    }

    #[test]
    fn a_terminal_below_the_smallest_size_shows_only_a_message() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let app = App::load(&storage, Config::default().rules(), today).unwrap();
        let message = "The terminal is too small.";

        let text = drawn_at(&app, MIN_WIDTH - 1, MIN_HEIGHT);
        assert!(text.contains(message), "{text}");
        assert!(
            text.contains("Make it at least 40x10. It is 39x10."),
            "{text}"
        );
        assert!(!text.contains("Call Bob"), "{text}");
        let text = drawn_at(&app, MIN_WIDTH, MIN_HEIGHT - 1);
        assert!(text.contains(message), "{text}");
        // A very small screen wraps the message and does not panic.
        drawn_at(&app, 8, 2);

        let text = drawn_at(&app, MIN_WIDTH, MIN_HEIGHT);
        assert!(!text.contains(message), "{text}");
        assert!(text.contains("Call Bob"), "{text}");
    }

    #[test]
    fn the_bottom_row_shows_the_input_line_the_question_and_the_filter() {
        let mut storage =
            MemoryStorage::with_files(&[("todo.txt", "Call Bob @phone\nOrder tiles +kitchen\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();

        app.ask(Prompt::Add);
        *app.input_mut().unwrap() = Input::new("Buy grout".to_string());
        let text = drawn(&app);
        assert!(text.contains(" add to inbox: Buy grout"), "{text}");
        assert!(text.contains("Enter accept  Esc cancel"), "{text}");
        app.cancel();

        app.ask_delete();
        let text = drawn(&app);
        // The question names the task with its text.
        assert!(text.contains(" delete todo:1?  Call Bob @phone"), "{text}");
        assert!(text.contains("y delete  another key cancel"), "{text}");
        app.cancel();

        app.ask(Prompt::Filter);
        *app.input_mut().unwrap() = Input::new("+kitchen".to_string());
        app.submit(&mut storage).unwrap();
        let text = drawn(&app);
        assert!(text.contains("filter: +kitchen"), "{text}");
        assert!(text.contains("> todo:2  Order tiles +kitchen"), "{text}");
        assert!(!text.contains("Call Bob"), "{text}");
    }

    #[test]
    fn the_notes_tab_has_three_columns_in_a_wide_terminal() {
        let storage = MemoryStorage::with_files(&[
            ("notes/projects/plan.md", "# Plan\n\nBuy tiles first.\n"),
            ("notes/idea.md", "# Idea\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        // Another tab has two parts.
        let plain = Areas::for_app(screen(100, 30), &app);
        assert_eq!(plain.parent_frame, None);
        assert_eq!(plain.views, None);
        assert_eq!(columns(plain.list_frame), (0, 55));

        // The Notes tab opens in notes/. That folder has no folder above
        // it, so the first of the three columns is empty there.
        app.set_tab(Tab::Notes);
        let top = Areas::for_app(screen(100, 30), &app);
        assert_eq!(top.parent_frame.map(columns), Some((0, 20)));
        assert_eq!(columns(top.list_frame), (20, 30));
        assert_eq!(top.detail_frame.map(columns), Some((50, 50)));
        assert!(app.parent_rows().is_empty());
        assert!(drawn(&app).contains(" notes/ "));
        assert!(drawn(&app).contains(PARENT_TITLE));

        // Inside a folder, the first column shows the folder above.
        app.open_selected();
        let areas = Areas::for_app(screen(100, 30), &app);
        assert_eq!(areas.parent_frame.map(columns), Some((0, 20)));
        assert_eq!(columns(areas.list_frame), (20, 30));
        assert_eq!(areas.detail_frame.map(columns), Some((50, 50)));
        // The contents of each column are inside its border.
        assert_eq!(areas.parent.map(columns), Some((1, 18)));
        assert_eq!(columns(areas.list), (21, 28));
        assert_eq!(areas.detail.map(columns), Some((51, 48)));
        // A place of the screen is in the frame of one pane.
        assert_eq!(areas.pane_at(5, 5), Some(Focus::Parent));
        assert_eq!(areas.pane_at(0, 1), Some(Focus::Parent));
        assert_eq!(areas.pane_at(25, 5), Some(Focus::List));
        // The selected row is a note, so the third column has the preview
        // above the things that belong to the note.
        assert_eq!(areas.pane_at(70, 5), Some(Focus::Preview));
        let related = areas.detail_frame.unwrap();
        assert_eq!(areas.pane_at(70, related.y + 1), Some(Focus::Detail));
        assert_eq!(areas.pane_at(5, 0), None);
        // A narrow terminal shows only the folder.
        let narrow = Areas::for_app(screen(60, 20), &app);
        assert_eq!(narrow.parent_frame, None);
        assert_eq!(narrow.detail_frame, None);

        // In projects/, the first column shows notes/ with projects/ in
        // it, and the third shows the note.
        let text = drawn(&app);
        assert!(text.contains(PARENT_TITLE), "{text}");
        assert!(text.contains("projects/  (1)"), "{text}");
        assert!(text.contains("> plan  Plan"), "{text}");
        assert!(text.contains("Buy tiles first."), "{text}");
        // The frame of the list has the path of the shown folder.
        assert!(text.contains(" notes/projects/ "), "{text}");
        // A note has its preview above the things that belong to it.
        assert!(text.contains(" Preview "), "{text}");
        assert!(text.contains(" Related "), "{text}");
        assert!(text.contains(NOTHING_RELATED_PART), "{text}");
        let areas = Areas::for_app(screen(100, 16), &app);
        let (preview, related) = (areas.preview_frame.unwrap(), areas.detail_frame.unwrap());
        assert_eq!(columns(preview), columns(related));
        assert_eq!(preview.y + preview.height, related.y);
    }

    #[test]
    fn the_agenda_tab_draws_the_month_grid() {
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "Call Bob due:2026-11-27\nPay rent due:2026-11-30\n",
        )]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Month);
        let text = drawn_at(&app, 120, 20);
        for part in [
            " Schedule  Day  Week  Month  Year ",
            "November 2026",
            "Mon Tue Wed Thu Fri Sat Sun",
            "23  24  25  26  27• 28  29",
            "30•",
            "Friday 27 November 2026 (today)",
            "todo:1  Call Bob due:2026-11-27",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }

        // The frame of the grid is 78 of the 120 columns. The bar is the
        // first row inside the frame, and the grid starts below the bar.
        let areas = Areas::for_app(screen(120, 20), &app);
        assert_eq!(columns(areas.list_frame), (0, 78));
        assert_eq!(
            areas.views.map(|bar| (bar.x, bar.y, bar.width)),
            Some((1, 2, 76))
        );
        assert_eq!((areas.list.x, areas.list.y), (1, 3));
        assert_eq!(areas.view_at(1, 2), Some(AgendaView::Schedule));
        assert_eq!(areas.view_at(12, 2), Some(AgendaView::Day));
        assert_eq!(areas.view_at(23, 2), Some(AgendaView::Month));
        assert_eq!(areas.view_at(60, 2), None);
        assert_eq!(areas.view_at(1, 3), None);
        let month = AgendaView::Month;
        assert_eq!(areas.day_at(1 + 16, 9, month, today, false), Some(today));
        assert_eq!(areas.day_at(1 + 28, 9, month, today, false), None);
        assert_eq!(areas.day_at(1 + 16, 2, month, today, false), None);
        // Another tab has no bar.
        app.set_tab(Tab::Next);
        assert_eq!(Areas::for_app(screen(120, 20), &app).views, None);
    }

    #[test]
    fn the_agenda_tab_draws_the_ganzhi_month_grid() {
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "Call Bob due:2026-11-27\nPay rent due:2026-12-10\n",
        )]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_ganzhi(true);
        app.set_view(AgendaView::Month);
        let text = drawn_at(&app, 120, 20);
        for part in [
            "Agenda · 丙午年",
            "丙午年 己亥月 · 2026-11-07 – 2026-12-06",
            "Fri",
            " 7 乙酉",
            "27•乙巳",
            "Friday 27 November 2026 (today) · 丙午年",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
        // The day pillar sits in the day, and the details pane has the
        // whole title with the lunar date.
        assert_eq!(
            app.detail()[0],
            "Friday 27 November 2026 (today) · 丙午年 己亥月 乙巳日 · 农历十月十九"
        );

        // A day of the grid is found by the place that the 干支 grid gives
        // it. The month starts on Saturday 2026-11-07, so the 27th is in
        // the fourth week of the grid, on Friday.
        let areas = Areas::for_app(screen(120, 20), &app);
        assert_eq!(
            areas.day_at(
                areas.list.x + 4 * calendar::GANZHI_CELL_WIDTH,
                areas.list.y + 2 + 3,
                AgendaView::Month,
                today,
                true
            ),
            Some(today)
        );
        // The Gregorian grid is narrower, so that place is outside it.
        assert_eq!(
            areas.day_at(
                areas.list.x + 4 * calendar::GANZHI_CELL_WIDTH,
                areas.list.y + 2 + 3,
                AgendaView::Month,
                today,
                false
            ),
            None
        );
    }

    #[test]
    fn the_year_view_draws_the_ganzhi_months() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob due:2026-11-27\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_ganzhi(true);
        app.set_view(AgendaView::Year);
        let text = drawn_at(&app, 200, 50);
        for part in [
            "Agenda · 丙午年",
            " 庚寅月 ",
            " 己亥月 ",
            " 辛丑月 ",
            "Friday 27 November 2026 (today) · 丙午年",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }

        // The 10th 干支 month starts at column 30 of the year grid, and
        // its first day is 2026-11-07. The 27th is in the fourth week.
        let areas = Areas::for_app(screen(200, 50), &app);
        assert_eq!(
            areas.day_at(
                areas.list.x + 30 + 1 + 4 * 4,
                areas.list.y + 18 + 1 + 4,
                AgendaView::Year,
                today,
                true
            ),
            Some(today)
        );
    }

    #[test]
    fn the_year_view_draws_each_month() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob due:2026-11-27\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Year);
        // The grid has 130 of the 200 columns, which is room for 4 months
        // in a row, and room for all 3 rows of months.
        let text = drawn_at(&app, 200, 50);
        for part in [
            "January 2026",
            "April 2026",
            "December 2026",
            "23  24  25  26  27• 28  29",
            "Friday 27 November 2026 (today)",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }

        // Each month has a border with its name.
        assert!(text.contains("┌ November 2026 "), "{text}");

        // November is the third month of the third row, so its border
        // starts 60 columns and 18 rows into the grid. The grid starts
        // 1 column from the left side and 3 rows below the top of the
        // screen: the tabs, the border, and the bar of the views. Inside
        // the border of a month, the names of the weekdays are the first
        // row.
        let areas = Areas::for_app(screen(200, 50), &app);
        assert_eq!((areas.list.x, areas.list.y), (1, 3));
        let year = AgendaView::Year;
        assert_eq!(
            areas.day_at(1 + 60 + 1 + 16, 3 + 18 + 1 + 1 + 4, year, today, false),
            Some(today)
        );
        // The first of January 2026 is a Thursday.
        assert_eq!(
            areas.day_at(1 + 1 + 12, 3 + 1 + 1, year, today, false),
            Date::new(2026, 1, 1)
        );
        // The border of a month is no day.
        assert_eq!(areas.day_at(1, 3 + 2, year, today, false), None);
    }

    #[test]
    fn a_large_screen_shows_the_tasks_and_the_notes_in_each_day() {
        let storage = MemoryStorage::with_files(&[
            (
                "todo.txt",
                "Call Bob due:2026-11-27\nPay rent due:2026-11-30\n",
            ),
            ("journal/2026-11-27.md", "# Friday\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Month);
        let text = drawn_at(&app, 160, 40);
        // The grid has 104 of the 160 columns, so a day is 14 wide. A day
        // shows the number of its tasks and not their texts.
        let weekdays = format!("  {:<14}{:<14}Wed", "Mon", "Tue");
        for part in [
            "November 2026",
            weekdays.as_str(),
            "1 task",
            "# Friday",
            "27",
            "Friday 27 November 2026 (today)",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }

        // A click on a day of the large grid finds the day. The grid
        // starts 1 column from the left side and 3 rows below the top of
        // the screen, and it has 2 rows of its own above the weeks. The
        // 27th is the fifth day of the fifth week.
        let areas = Areas::for_app(screen(160, 40), &app);
        assert_eq!((areas.list.x, areas.list.y, areas.list.width), (1, 3, 102));
        let month = AgendaView::Month;
        // Two days share one line of their borders, so a day is 14
        // columns from the next one. The height of a week depends on the
        // number of bottom rows with keys.
        let grid = Grid::fit(areas.list.width, areas.list.height, 6);
        assert_eq!(grid.cell_width, 14);
        assert!(!grid.is_compact());
        let (left, top) = (1 + 4 * 14, 3 + 2 + 4 * grid.cell_height);
        let below = top + grid.cell_height - 1;
        assert_eq!(
            areas.day_at(left + 1, top + 1, month, today, false),
            Some(today)
        );
        assert_eq!(
            areas.day_at(left + 13, below, month, today, false),
            Some(today)
        );
        assert_eq!(
            areas.day_at(left + 14, top + 1, month, today, false),
            Date::new(2026, 11, 28)
        );
        assert_eq!(
            areas.day_at(left + 1, top - 1, month, today, false),
            Date::new(2026, 11, 20)
        );
        assert_eq!(areas.day_at(1 + 7 * 14, top + 1, month, today, false), None);
        // The boxes of the days share their borders, so the corner between
        // four days is one character.
        assert!(text.contains("┼"), "{text}");
    }

    #[test]
    fn a_day_with_too_many_lines_says_how_many_do_not_fit() {
        let texts = ["a", "b", "c"].map(str::to_string);
        let shown = |rows: usize| -> Vec<String> {
            day_lines(Theme::default(), &texts, rows)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(shown(3), vec!["a", "b", "c"]);
        assert_eq!(shown(5), vec!["a", "b", "c"]);
        assert_eq!(shown(2), vec!["a", "+2 more"]);
        assert_eq!(shown(1), vec!["+3 more"]);
        assert!(shown(0).is_empty());
    }

    /// Draws the screen of an app on a terminal of 140 by 30 and returns
    /// the cells, with their styles.
    fn cells(app: &App) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
        let mut list_state = ListState::default();
        terminal
            .draw(|frame| draw(frame, app, &mut list_state, None))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    /// Returns the place of the first cell of a text on the screen, at or
    /// after a column. The texts of these tests have only ASCII
    /// characters, so each character is one cell.
    fn place_of(buffer: &ratatui::buffer::Buffer, text: &str, from: u16) -> Option<(u16, u16)> {
        let area = buffer.area;
        (area.y..area.y + area.height).find_map(|row| {
            let line: String = (area.x + from..area.x + area.width)
                .map(|column| buffer[(column, row)].symbol().to_string())
                .collect();
            let column = u16::try_from(line.find(text)?).ok()?;
            Some((area.x + from + column, row))
        })
    }

    /// Asserts that a task on the screen has the styles of an open task:
    /// its text is not dim, and its project and its context have their
    /// colors. `from` is the first column of the pane to look in.
    fn assert_open_task_styles(app: &App, from: u16, place: &str) {
        let buffer = cells(app);
        let text = place_of(&buffer, "Pay rent", from)
            .unwrap_or_else(|| panic!("{place}: the task is not on the screen:\n{buffer:?}"));
        let cell = &buffer[text];
        assert!(
            !cell.modifier.contains(Modifier::DIM),
            "{place}: the text of an open task is dim"
        );
        // The project is found together with the context after it, so
        // that the title of a project and a day of a grid do not match.
        for (word, style) in [
            ("+home @bank", Style::new().fg(ratatui::style::Color::Cyan)),
            ("@bank", Style::new().fg(ratatui::style::Color::Magenta)),
        ] {
            let found = place_of(&buffer, word, from)
                .unwrap_or_else(|| panic!("{place}: {word} is not on the screen"));
            let cell = &buffer[found];
            assert_eq!(cell.fg, style.fg.unwrap(), "{place}: the color of {word}");
            assert!(
                !cell.modifier.contains(Modifier::DIM),
                "{place}: {word} is dim"
            );
        }
    }

    #[test]
    fn an_open_task_has_its_styles_in_every_pane() {
        // Two tasks are due today. The first one is the selected row in
        // some views, and the selected row is reversed, so the tests look
        // at the second one.
        let storage = MemoryStorage::with_files(&[(
            "todo.txt",
            "Call Bob +work @phone due:2026-11-27\nPay rent +home @bank due:2026-11-27\n",
        )]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        assert_open_task_styles(&app, 0, "the Next tab");

        app.set_tab(Tab::Agenda);
        assert_open_task_styles(&app, 0, "the schedule");
        app.set_view(AgendaView::Day);
        assert_open_task_styles(&app, 0, "the day view");
        app.set_view(AgendaView::Week);
        assert_open_task_styles(&app, 0, "the week view");

        // Next to a grid of days, the tasks are in the pane of the day, at
        // the right of the grid.
        for view in [AgendaView::Month, AgendaView::Year] {
            app.set_view(view);
            let areas = Areas::for_app(screen(140, 30), &app);
            let pane = areas.detail.expect("a wide screen has a pane for the day");
            assert_open_task_styles(&app, pane.x, &format!("the day pane of {view:?}"));
        }

        // The details of a project have its tasks. The first project in
        // the order of the names is +home.
        app.set_tab(Tab::Projects);
        let areas = Areas::for_app(screen(140, 30), &app);
        let pane = areas.detail.expect("a wide screen has a details pane");
        assert_open_task_styles(&app, pane.x, "the details of a project");
    }

    #[test]
    fn the_template_picker_floats_in_the_middle_and_shows_templates() {
        let storage = MemoryStorage::with_files(&[
            ("notes/templates/meeting.md", "# {{title}}\n"),
            ("notes/templates/work/standup.md", "# Standup\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.open_template_picker(&storage).unwrap();
        let text = drawn(&app);
        assert!(text.contains("New note from template"), "{text}");
        assert!(text.contains("> meeting"), "{text}");
        assert!(text.contains("work/standup"), "{text}");
        assert!(text.contains("choose a template"), "{text}");
    }

    #[test]
    fn a_click_on_ctrl_n_in_the_agenda_tab_returns_ctrl_n() {
        let storage = MemoryStorage::new();
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        let areas = Areas::for_app(screen(200, 30), &app);
        let line = key_lines(&app, 200).join("\n");
        let column = line.find("Ctrl+N journal").expect(&line);
        let clicked = key_at(
            &app,
            &areas,
            u16::try_from(column).unwrap(),
            areas.status.y + 1,
        );
        assert_eq!(
            clicked,
            Some(KeyEvent::new(
                KeyCode::Char('n'),
                ratatui::crossterm::event::KeyModifiers::CONTROL
            ))
        );
    }
}
