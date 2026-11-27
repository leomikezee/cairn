//! The layout and the drawing of the full-screen interface.
//!
//! The layout is a function of the size of the terminal. The drawing and the
//! mouse use the same function, so a click always lands on the thing that
//! the screen shows at that place.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::task_ref;

use super::state::{App, Mode, Tab};

/// The details pane appears from this width of the terminal.
const WIDE: u16 = 80;
/// The share of the width that the list takes when the details pane shows,
/// in percent.
const LIST_PERCENT: u16 = 55;
/// The text before the selected row of the list.
const SELECTED_MARK: &str = "> ";
/// The keys that the status line shows.
const HINTS: &str = "a add  e edit  t tag  x done  d delete  / filter  p timer  q quit";
/// The text of the status line when no timer runs.
const NO_TIMER: &str = "no timer";

/// The parts of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    /// The row of tab names at the top.
    pub tabs: Rect,
    /// The list of the tab.
    pub list: Rect,
    /// The details of the selected row. `None` in a narrow terminal.
    pub detail: Option<Rect>,
    /// The status line at the bottom.
    pub status: Rect,
}

impl Areas {
    pub fn new(screen: Rect) -> Areas {
        let [tabs, body, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(screen);
        if screen.width >= WIDE {
            let [list, detail] = Layout::horizontal([
                Constraint::Percentage(LIST_PERCENT),
                Constraint::Percentage(100 - LIST_PERCENT),
            ])
            .areas(body);
            Areas {
                tabs,
                list,
                detail: Some(detail),
                status,
            }
        } else {
            Areas {
                tabs,
                list: body,
                detail: None,
                status,
            }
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

/// Returns the number of columns of a text. The labels of the tabs have
/// only ASCII characters, so each character takes one column.
fn width(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or(u16::MAX)
}

/// Draws the whole screen. `timer` is the line about the pomodoro timer.
pub fn draw(frame: &mut Frame, app: &App, list_state: &mut ListState, timer: Option<&str>) {
    let areas = Areas::new(frame.area());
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

    if let Some(area) = areas.detail {
        let lines: Vec<Line> = app.detail().into_iter().map(Line::from).collect();
        let detail = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(Block::default().borders(Borders::LEFT));
        frame.render_widget(detail, area);
    }

    draw_status(frame, app, areas.status, timer);
}

/// Draws the bottom row: the input line while it is open, the question
/// before a task is deleted, or the timer with the keys or a message.
fn draw_status(frame: &mut Frame, app: &App, area: Rect, timer: Option<&str>) {
    let dim = Style::new().add_modifier(Modifier::DIM);
    match app.mode() {
        Mode::Input { prompt, input } => {
            let label = format!(" {}: ", prompt.label());
            let [label_area, text_area] =
                Layout::horizontal([Constraint::Length(width(&label)), Constraint::Min(1)])
                    .areas(area);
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
            let question = format!(" delete {}? y yes  n no", task_ref(kind, *index));
            frame.render_widget(Paragraph::new(question), area);
        }
        Mode::Normal => {
            let mut status = format!(" {}", timer.unwrap_or(NO_TIMER));
            if !app.filter().is_empty() {
                status.push_str(&format!("   filter: {}", app.filter()));
            }
            status.push_str("   ");
            status.push_str(if app.message.is_empty() {
                HINTS
            } else {
                app.message.as_str()
            });
            frame.render_widget(Paragraph::new(status).style(dim), area);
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
        assert_eq!(wide.list, Rect::new(0, 1, 55, 28));
        assert_eq!(wide.detail, Some(Rect::new(55, 1, 45, 28)));

        let narrow = Areas::new(screen(60, 20));
        assert_eq!(narrow.list, Rect::new(0, 1, 60, 18));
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
        assert_eq!(areas.tab_at(17, 0), Some(Tab::All));
        // After the last label, and below the row of tabs, no tab is found.
        assert_eq!(areas.tab_at(99, 0), None);
        assert_eq!(areas.tab_at(0, 1), None);
    }

    #[test]
    fn a_click_on_the_list_finds_the_row() {
        let areas = Areas::new(screen(100, 30));
        assert_eq!(areas.row_at(3, 1, 0, 10), Some(0));
        assert_eq!(areas.row_at(3, 5, 0, 10), Some(4));
        // The list shows the rows from the offset.
        assert_eq!(areas.row_at(3, 5, 20, 40), Some(24));
        // A place below the last row, in the details pane, on the tabs, or
        // on the status line finds no row.
        assert_eq!(areas.row_at(3, 5, 0, 2), None);
        assert_eq!(areas.row_at(70, 5, 0, 10), None);
        assert_eq!(areas.row_at(3, 0, 0, 10), None);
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

        let mut terminal = Terminal::new(TestBackend::new(100, 10)).unwrap();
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
            " 6 Notes ",
            "todo:1  Call Bob @phone due:2026-11-28",
            "> todo:2  Order tiles +kitchen",
            "projects  +kitchen",
            "work 18:42  Order tiles",
            "q quit",
        ] {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
    }

    /// Draws the screen of an app on a terminal of 100 by 10 and returns
    /// the text.
    fn drawn(app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 10)).unwrap();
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
        app.cancel();

        app.ask_delete();
        let text = drawn(&app);
        assert!(text.contains(" delete todo:1? y yes  n no"), "{text}");
        app.cancel();

        app.ask(Prompt::Filter);
        *app.input_mut().unwrap() = Input::new("+kitchen".to_string());
        app.submit(&mut storage).unwrap();
        let text = drawn(&app);
        assert!(text.contains("filter: +kitchen"), "{text}");
        assert!(text.contains("> todo:2  Order tiles +kitchen"), "{text}");
        assert!(!text.contains("Call Bob"), "{text}");
    }
}
