//! The layout and the drawing of the full-screen interface.
//!
//! The layout is a function of the size of the terminal. The drawing and the
//! mouse use the same function, so a click always lands on the thing that
//! the screen shows at that place.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use std::collections::BTreeMap;

use cairn_core::storage::SEPARATOR;
use cairn_core::{Date, ListKind};

use crate::app::task_ref;

use super::calendar::{Grid, Month, YearGrid, HEADER_ROWS, MONTH_HEIGHT, WEEKDAY_LABELS};
use super::state::{AgendaView, App, Divider, Focus, Mode, RowKind, Splits, Tab};

/// The details pane appears from this width of the terminal.
const WIDE: u16 = 80;
/// The text in the month grid at a place without a day.
const EMPTY_CELL: &str = "   ";
/// The character after a day of the month grid that has a due task, a
/// note, or a pomodoro session.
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
        let key_rows = app.map_or(0, |app| key_lines(app, screen.width).len());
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

        let (parent_frame, list_frame, detail_frame) = if screen.width < WIDE {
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
            if app.is_some_and(|app| app.preview().is_some()) {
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

    /// Returns true if a place of the screen is in the frame of the folder
    /// above.
    pub fn in_parent(&self, column: u16, row: u16) -> bool {
        self.parent_frame
            .is_some_and(|area| contains(area, column, row))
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
    /// tells the month or the year that the grid shows.
    pub fn day_at(&self, column: u16, row: u16, view: AgendaView, selected: Date) -> Option<Date> {
        if !contains(self.list, column, row) {
            return None;
        }
        let (across, down) = (column - self.list.x, row - self.list.y);
        match view {
            AgendaView::Month => {
                let month = Month::of(selected)?;
                let grid = Grid::fit(self.list.width, self.list.height, month.weeks().len());
                // A place at the right of the grid is no day.
                if across >= grid.width() {
                    return None;
                }
                month.date_at(across, down, grid)
            }
            AgendaView::Year => YearGrid::fit(self.list.width, self.list.height, selected.month())
                .date_at(selected.year(), across, down),
            _ => None,
        }
    }

    /// Returns the position of the row of the details pane at a place of the
    /// screen. `count` is the number of rows of the details.
    pub fn detail_row_at(&self, column: u16, row: u16, app: &App, count: usize) -> Option<usize> {
        let area = self.detail?;
        if !contains(area, column, row) {
            return None;
        }
        let index = detail_offset(app, area.height) + usize::from(row - area.y);
        (index < count).then_some(index)
    }

    /// Returns the position of the row of the list at a place of the screen.
    /// `offset` is the position of the first row that the list shows, and
    /// `count` is the number of rows of the list.
    pub fn row_at(&self, column: u16, row: u16, offset: usize, count: usize) -> Option<usize> {
        if !contains(self.list, column, row) {
            return None;
        }
        let index = offset + usize::from(row - self.list.y);
        (index < count).then_some(index)
    }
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

/// Returns the number of columns of a text. The labels of the tabs have
/// only ASCII characters, so each character takes one column.
fn width(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or(u16::MAX)
}

/// Draws the whole screen. `timer` is the line about the pomodoro timer.
pub fn draw(frame: &mut Frame, app: &App, list_state: &mut ListState, timer: Option<&str>) {
    let areas = Areas::for_app(frame.area(), app);
    let selected_style = Style::new().add_modifier(Modifier::REVERSED);

    let labels: Vec<Span> = Tab::ALL
        .into_iter()
        .map(|tab| {
            let style = if tab == app.tab() {
                selected_style
            } else {
                Style::new()
            };
            Span::styled(tab_label(tab), style)
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(labels)), areas.tabs);

    // Each pane has a border with a title, so that the panes are easy to
    // tell apart.
    // The frame of the pane that has the focus is bold.
    let frame_style = |focus: Focus| {
        if app.focus() == focus {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        }
    };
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
        frame.render_widget(Block::bordered().title(PARENT_TITLE), outer);
        draw_parent(frame, app, area);
    }

    let detail: Vec<Line<'static>> = app.detail().into_iter().map(Line::from).collect();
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
            .map(|row| ListItem::new(row.text.as_str()))
            .collect();
        let list = List::new(items)
            .highlight_symbol(SELECTED_MARK)
            .highlight_style(selected_style);
        list_state.select(if app.rows().is_empty() {
            None
        } else {
            Some(app.selected())
        });
        frame.render_stateful_widget(list, areas.list, list_state);
    }

    if let (Some(outer), Some(area), Some(lines)) =
        (areas.preview_frame, areas.preview, app.preview())
    {
        // The preview is text to read, so a long line goes on in the next
        // row.
        frame.render_widget(Block::bordered().title(PREVIEW_TITLE), outer);
        let lines: Vec<Line> = lines.into_iter().map(Line::from).collect();
        let text = Paragraph::new(lines).wrap(Wrap { trim: false });
        frame.render_widget(text, area);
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
}

/// Draws the first column of the Notes tab: the folder above the shown
/// folder, with the shown folder marked.
fn draw_parent(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app.parent_rows();
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| ListItem::new(row.text.as_str()))
        .collect();
    let list = List::new(items).highlight_style(Style::new().add_modifier(Modifier::BOLD));
    let mut state = ListState::default();
    state.select(app.parent_selected());
    frame.render_stateful_widget(list, area, &mut state);
}

/// Draws the month grid in a part of the screen. A part that is large
/// enough gets a grid with the tasks and the notes in each day. `below` is
/// the text about the selected day, for a terminal without a details pane.
fn draw_calendar(
    frame: &mut Frame,
    app: &App,
    day: Date,
    area: Rect,
    below: Option<Vec<Line<'static>>>,
) {
    let Some(month) = Month::of(day) else {
        return;
    };
    let days = month.days();
    let items = match (days.first(), days.last()) {
        (Some(first), Some(last)) => app.month_items(*first, *last),
        _ => BTreeMap::new(),
    };
    let weeks = month.weeks();
    let grid = Grid::fit(area.width, area.height, weeks.len());
    if grid.is_compact() {
        let mut lines = month_lines(app, day, &month, &items);
        if let Some(below) = below {
            lines.push(Line::default());
            lines.extend(below);
        }
        frame.render_widget(Paragraph::new(lines), area);
        return;
    }

    let dim = Style::new().add_modifier(Modifier::DIM);
    frame.render_widget(Paragraph::new(month.title()).style(dim), area);
    let cell_width = usize::from(grid.cell_width);
    let labels: String = WEEKDAY_LABELS
        .iter()
        .map(|label| format!("{label:<cell_width$}"))
        .collect();
    let label_row = Rect::new(area.x, area.y.saturating_add(1), area.width, 1);
    frame.render_widget(Paragraph::new(labels), area.intersection(label_row));

    // One column stays free between two days.
    let text_width = usize::from(grid.cell_width.saturating_sub(1));
    let item_rows = usize::from(grid.cell_height.saturating_sub(1));
    for (week_index, week) in (0u16..).zip(&weeks) {
        for (day_index, cell) in (0u16..).zip(week) {
            let Some(date) = cell else {
                continue;
            };
            let mut style = Style::new();
            if *date == app.today() {
                style = style.add_modifier(Modifier::BOLD);
            }
            if *date == day {
                style = style.add_modifier(Modifier::REVERSED);
            }
            // The number fills the width of the day, so that the selected
            // day shows as a bar.
            let number = format!("{:<text_width$}", date.day());
            let mut lines = vec![Line::styled(number, style)];
            let texts = items.get(date).map_or(&[][..], Vec::as_slice);
            lines.extend(day_lines(texts, item_rows));
            let cell_area = Rect::new(
                area.x.saturating_add(day_index * grid.cell_width),
                area.y
                    .saturating_add(HEADER_ROWS)
                    .saturating_add(week_index * grid.cell_height),
                grid.cell_width.saturating_sub(1),
                grid.cell_height,
            );
            frame.render_widget(Paragraph::new(lines), area.intersection(cell_area));
        }
    }
}

/// Returns the lines of a day of a large grid, below its number. If the
/// day has more lines than rows, the last row shows how many do not fit.
fn day_lines(texts: &[String], rows: usize) -> Vec<Line<'static>> {
    if texts.len() <= rows {
        return texts.iter().cloned().map(Line::from).collect();
    }
    let shown = rows.saturating_sub(1);
    let mut lines: Vec<Line<'static>> = texts.iter().take(shown).cloned().map(Line::from).collect();
    if rows > 0 {
        lines.push(Line::styled(
            format!("+{} more", texts.len() - shown),
            Style::new().add_modifier(Modifier::DIM),
        ));
    }
    lines
}

/// Returns the lines of the small month grid: the title, the names of the
/// weekdays, and one line for each week. The selected day is reversed,
/// today is bold, and a mark follows a day that has something.
fn month_lines(
    app: &App,
    day: Date,
    month: &Month,
    items: &BTreeMap<Date, Vec<String>>,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(month.title()),
        Line::from(
            WEEKDAY_LABELS
                .iter()
                .map(|label| format!("{label} "))
                .collect::<String>(),
        ),
    ];
    for week in month.weeks() {
        let mut spans = Vec::new();
        for cell in week {
            let Some(date) = cell else {
                spans.push(Span::raw(EMPTY_CELL));
                continue;
            };
            let mut style = Style::new();
            if date == app.today() {
                style = style.add_modifier(Modifier::BOLD);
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
        }
        lines.push(Line::from(spans));
    }
    lines
}

/// Draws the 12 months of the year of a day, each as a small grid. The
/// months that do not fit below the part of the screen do not show.
fn draw_year(frame: &mut Frame, app: &App, day: Date, area: Rect) {
    let year = day.year();
    let (Some(first), Some(last)) = (Date::new(year, 1, 1), Date::new(year, 12, 31)) else {
        return;
    };
    let items = app.month_items(first, last);
    let layout = YearGrid::fit(area.width, area.height, day.month());
    for number in 1..=12 {
        let Some(month) = Date::new(year, number, 1).and_then(Month::of) else {
            continue;
        };
        let Some((across, down)) = layout.origin(number) else {
            continue;
        };
        let place = Rect::new(
            area.x.saturating_add(across),
            area.y.saturating_add(down),
            Grid::COMPACT.width(),
            MONTH_HEIGHT.saturating_sub(1),
        );
        let lines = month_lines(app, day, &month, &items);
        frame.render_widget(Paragraph::new(lines), area.intersection(place));
    }
}

/// Returns the position of the first row that the details pane shows, for
/// a pane with a number of rows. The pane scrolls so that the selected row
/// is in view. The drawing and the mouse use the same position.
pub fn detail_offset(app: &App, height: u16) -> usize {
    if app.focus() != Focus::Detail {
        return 0;
    }
    (app.detail_selected() + 1).saturating_sub(usize::from(height))
}

/// Returns the title of the frame of the list: the name of the tab and the
/// number of its rows, or the shown folder in the Notes tab. The number
/// does not count the titles in a list, such as the name of a day.
fn list_title(app: &App) -> String {
    if app.browser() {
        let folder = app.folder();
        return if folder.is_empty() {
            format!(" {} ", app.tab().title())
        } else {
            format!(" {folder}{SEPARATOR} ")
        };
    }
    if app.grid_day().is_some() {
        return format!(" {} ", app.tab().title());
    }
    let count = app
        .rows()
        .iter()
        .filter(|row| row.kind != RowKind::Heading)
        .count();
    format!(" {} ({count}) ", app.tab().title())
}

/// Returns the title of the frame of the details pane.
fn detail_title(app: &App) -> &'static str {
    if app.grid_day().is_some() {
        DAY_TITLE
    } else if app.preview().is_some() {
        RELATED_TITLE
    } else if app.tab() == Tab::Notes {
        FOLDER_TITLE
    } else {
        DETAIL_TITLE
    }
}

/// Returns each key that can do something now, with a word for its action.
/// The keys depend on the tab, on the view, on the pane that has the focus,
/// on the selected row, and on the open question. A key that would do
/// nothing is not in the list.
fn keys(app: &App) -> Vec<(&'static str, &'static str)> {
    match app.mode() {
        Mode::Input { .. } => return vec![("Enter", "accept"), ("Esc", "cancel")],
        Mode::ConfirmDelete(..) => return vec![("y", "delete"), ("another key", "cancel")],
        Mode::Normal => {}
    }
    let tab = app.tab();
    let detail = app.focus() == Focus::Detail;
    // In the details pane, the keys that move the selection move it there,
    // also next to a grid of days.
    let grid = app.grid_day().is_some() && !detail;
    let selected = app.current().map(|row| row.kind);
    let task = match selected {
        Some(RowKind::Task(kind, _)) => Some(kind),
        _ => None,
    };
    let mut keys = vec![("Tab/1-6", "tab")];

    // The keys that move the selection.
    if grid {
        keys.extend([("h/l", "day"), ("j/k", "week")]);
    } else if detail || app.rows().len() > 1 {
        keys.extend([("j/k", "move"), ("g/G", "first/last")]);
    }

    // The keys that go into the selection and out of it.
    if detail {
        if matches!(
            selected,
            Some(RowKind::Note(_) | RowKind::Folder(_) | RowKind::Project(_))
        ) {
            keys.push(("Enter", "go to"));
        }
        keys.push(("o/h/Esc", "list"));
    } else {
        let folder = matches!(selected, Some(RowKind::Folder(_)));
        if grid {
            if app.agenda_view() == Some(AgendaView::Year) {
                keys.push(("Enter", "month"));
            } else {
                keys.push(("Enter", "day"));
            }
        } else if folder && app.browser() {
            keys.push(("l/Enter", "open folder"));
        }
        if app.browser() && !app.folder().is_empty() {
            keys.push(("h/Bksp", "folder above"));
        }
        if app.can_focus_detail() {
            keys.push(if grid || folder {
                ("o", "details")
            } else {
                ("Enter/o", "details")
            });
        }
    }

    // The keys of the views of the Agenda tab.
    if let Some(view) = app.agenda_view() {
        keys.push(("v/V", "view"));
        if view != AgendaView::Schedule {
            keys.extend([("[", "earlier"), ("]", "later"), (".", "today")]);
        }
        if !detail {
            match view {
                AgendaView::Day | AgendaView::Week => keys.push(("Bksp", "month")),
                AgendaView::Month => keys.push(("Bksp", "year")),
                AgendaView::Schedule | AgendaView::Year => {}
            }
        }
    }

    // The keys for the selected task.
    keys.push(("a", "add"));
    if let Some(list) = task {
        keys.extend([
            ("e", "edit"),
            ("t", "tag"),
            ("T", "untag"),
            ("x", "done"),
            ("d", "delete"),
        ]);
        if !detail && matches!(tab, Tab::Inbox | Tab::Next) && app.rows().len() > 1 {
            keys.push(("J/K", "move task"));
        }
        if list == ListKind::Inbox {
            keys.push(("m", "to todo"));
        }
    }

    keys.extend([
        ("p", "start timer"),
        ("b", "break"),
        ("P", "stop timer"),
        ("/", "filter"),
        ("r", "reload"),
    ]);
    if !detail && !app.filter().is_empty() {
        keys.push(("Esc", "clear filter"));
    }
    keys.push(("q", "quit"));
    keys
}

/// Returns the lines of keys for the bottom rows, for a screen of a width.
/// A key and its action stay on one line. The lines stop at a largest
/// number, so that the keys cannot take the whole screen.
pub fn key_lines(app: &App, width: u16) -> Vec<String> {
    let width = usize::from(width);
    let mut lines: Vec<String> = Vec::new();
    for (key, action) in keys(app) {
        let item = format!("{key} {action}");
        match lines.last_mut() {
            Some(line) if line.chars().count() + KEY_GAP.len() + item.chars().count() <= width => {
                line.push_str(KEY_GAP);
                line.push_str(&item);
            }
            _ => lines.push(format!("{KEY_INDENT}{item}")),
        }
    }
    lines.truncate(MAX_KEY_ROWS);
    lines
}

/// Draws the bottom rows. The first row has the timer, the filter, and the
/// message about the last action, or the input line, or the question
/// before a task is deleted. The rows below it have every key that works
/// now.
fn draw_status(frame: &mut Frame, app: &App, area: Rect, timer: Option<&str>) {
    let dim = Style::new().add_modifier(Modifier::DIM);
    let [first, below] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let lines: Vec<Line> = key_lines(app, area.width)
        .into_iter()
        .map(Line::from)
        .collect();
    frame.render_widget(Paragraph::new(lines).style(dim), below);
    match app.mode() {
        Mode::Input { prompt, input } => {
            let label = format!(" {}: ", prompt.label());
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
            let question = format!(" delete {}?", task_ref(kind, *index));
            frame.render_widget(Paragraph::new(question), first);
        }
        Mode::Normal => {
            let mut status = format!(" {}", timer.unwrap_or(NO_TIMER));
            if !app.filter().is_empty() {
                status.push_str(&format!("   filter: {}", app.filter()));
            }
            if !app.message.is_empty() {
                status.push_str("   ");
                status.push_str(&app.message);
            }
            frame.render_widget(Paragraph::new(status), first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::{Date, MemoryStorage};
    use ratatui::backend::TestBackend;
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
            "x done",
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
    fn the_bottom_rows_have_only_the_keys_that_can_do_something() {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\n"),
            ("todo.txt", "Call Bob +work\nSend mail\n"),
            ("notes/plan.md", "# Plan\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();

        // The Next tab has two tasks, and the first one has a project.
        assert_keys(
            &app,
            &[
                "Tab/1-6 tab",
                "j/k move",
                "Enter/o details",
                "x done",
                "J/K move task",
                "p start timer",
                "q quit",
            ],
            &[
                "to todo",
                "open folder",
                "clear filter",
                "go to",
                "o/h/Esc list",
            ],
        );
        // The second task has nothing to select in its details.
        app.move_by(1);
        assert_keys(&app, &["x done"], &["details"]);

        // In the details pane, the selected row is the project of the
        // task. It is not a task, so the keys for a task are gone.
        app.select_first();
        app.toggle_focus();
        assert_keys(
            &app,
            &["Enter go to", "o/h/Esc list", "j/k move"],
            &["x done", "J/K move task", "details"],
        );

        // The Inbox tab has one task. It can go to the todo list, and it
        // has no other row to move to.
        app.set_tab(Tab::Inbox);
        assert_keys(
            &app,
            &["m to todo", "x done", "a add"],
            &["J/K move task", "j/k move"],
        );

        // The Notes tab starts in the vault folder, on a folder.
        app.set_tab(Tab::Notes);
        assert_keys(
            &app,
            &["l/Enter open folder", "o details"],
            &["x done", "folder above", "Enter/o"],
        );
        app.open_selected();
        assert_keys(&app, &["h/Bksp folder above"], &["open folder", "x done"]);

        // The schedule of the Agenda tab has no task here.
        app.set_tab(Tab::Agenda);
        assert_keys(&app, &["v/V view"], &["] later", "x done", "Bksp"]);
        app.set_view(AgendaView::Month);
        assert_keys(
            &app,
            &[
                "h/l day",
                "j/k week",
                "Enter day",
                "[ earlier",
                "] later",
                ". today",
                "Bksp year",
            ],
            &["x done", "j/k move"],
        );
        app.set_view(AgendaView::Year);
        assert_keys(&app, &["Enter month"], &["Bksp"]);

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

    /// Draws the screen of an app on a terminal of 100 by 16 and returns
    /// the text.
    fn drawn(app: &App) -> String {
        drawn_at(app, 100, 16)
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
        assert!(text.contains(" delete todo:1?"), "{text}");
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

        app.set_tab(Tab::Notes);
        let areas = Areas::for_app(screen(100, 30), &app);
        assert_eq!(areas.parent_frame.map(columns), Some((0, 20)));
        assert_eq!(columns(areas.list_frame), (20, 30));
        assert_eq!(areas.detail_frame.map(columns), Some((50, 50)));
        // The contents of each column are inside its border.
        assert_eq!(areas.parent.map(columns), Some((1, 18)));
        assert_eq!(columns(areas.list), (21, 28));
        assert_eq!(areas.detail.map(columns), Some((51, 48)));
        assert!(areas.in_parent(5, 5));
        assert!(!areas.in_parent(25, 5));
        // A narrow terminal shows only the folder.
        let narrow = Areas::for_app(screen(60, 20), &app);
        assert_eq!(narrow.parent_frame, None);
        assert_eq!(narrow.detail_frame, None);

        // Open notes/ and then projects/. The first column shows notes/
        // with projects/ in it, and the third shows the note.
        app.open_selected();
        app.open_selected();
        let text = drawn(&app);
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
            "Mo Tu We Th Fr Sa Su",
            "23 24 25 26 27•28 29",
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
        assert_eq!(areas.day_at(13, 9, month, today), Some(today));
        assert_eq!(areas.day_at(22, 9, month, today), None);
        assert_eq!(areas.day_at(13, 2, month, today), None);
        // Another tab has no bar.
        app.set_tab(Tab::Next);
        assert_eq!(Areas::for_app(screen(120, 20), &app).views, None);
    }

    #[test]
    fn the_year_view_draws_each_month() {
        let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob due:2026-11-27\n")]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Year);
        // The grid has 104 of the 160 columns, which is room for 4 months
        // in a row, and 37 rows, which is room for all 3 rows of months.
        let text = drawn_at(&app, 160, 40);
        for part in [
            "January 2026",
            "April 2026",
            "December 2026",
            "23 24 25 26 27•28 29",
            "Friday 27 November 2026 (today)",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }

        // November is the third month of the third row. The grid starts
        // 1 column from the left side and 3 rows below the top of the
        // screen: the tabs, the border, and the bar of the views.
        let areas = Areas::for_app(screen(160, 40), &app);
        let year = AgendaView::Year;
        assert_eq!(
            areas.day_at(1 + 46 + 12, 3 + 18 + 6, year, today),
            Some(today)
        );
        assert_eq!(
            areas.day_at(1 + 9, 3 + 2, year, today),
            Date::new(2026, 1, 1)
        );
        assert_eq!(areas.day_at(1 + 21, 3 + 2, year, today), None);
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
        let weekdays = format!("{:<14}{:<14}We", "Mo", "Tu");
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
        // starts 2 rows below the top of the screen and has 2 rows of its
        // own above the weeks. The 27th is the fifth day of the fifth
        // week, and a week is 5 rows high.
        let areas = Areas::for_app(screen(160, 40), &app);
        assert_eq!((areas.list.x, areas.list.y, areas.list.width), (1, 3, 102));
        let month = AgendaView::Month;
        assert_eq!(areas.day_at(57, 25, month, today), Some(today));
        assert_eq!(areas.day_at(70, 29, month, today), Some(today));
        assert_eq!(areas.day_at(71, 25, month, today), Date::new(2026, 11, 28));
        assert_eq!(areas.day_at(57, 24, month, today), Date::new(2026, 11, 20));
        assert_eq!(areas.day_at(101, 25, month, today), None);
    }

    #[test]
    fn a_day_with_too_many_lines_says_how_many_do_not_fit() {
        let texts = ["a", "b", "c"].map(str::to_string);
        let shown = |rows: usize| -> Vec<String> {
            day_lines(&texts, rows)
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
}
