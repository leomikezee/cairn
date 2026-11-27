//! The full-screen interface, `cairn tui`.
//!
//! - [`state`] holds the tab, the rows, and the selection. It does not know
//!   about the terminal.
//! - [`browse`] builds the folders of the notes, and [`calendar`] builds
//!   the month grid.
//! - [`view`] computes the layout and draws the screen.
//! - [`watch`] reports the files that another program changed.
//! - This module owns the terminal. It reads the keys and the mouse and
//!   calls the state.

mod browse;
mod calendar;
mod state;
mod view;
mod watch;

use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
use ratatui::DefaultTerminal;
use tui_input::backend::crossterm::EventHandler;

use crate::app::{CliResult, Clock, Ctx};
use crate::pomo;

use self::state::{AgendaView, App, Focus, Mode, Prompt, Tab};
use self::view::Areas;
use self::watch::Watch;

/// The longest time without a new drawing of the screen. The pomodoro timer
/// in the status line counts down at this pace.
const TICK: Duration = Duration::from_millis(500);
/// The number of rows that one step of the mouse wheel moves the selection.
const WHEEL_ROWS: isize = 3;
/// The number of days that the selected day moves for one line of the
/// month grid.
const DAYS_IN_WEEK: i64 = 7;
/// The text between two lines of a timer command in the status line.
const LINE_SEPARATOR: &str = "  ";

/// Runs the interface until the person quits.
pub fn run(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut app = App::load(&ctx.storage, ctx.rules.clone(), ctx.today)?;
    let mut terminal = ratatui::init();
    if ctx.mouse {
        // Without this call the terminal keeps the mouse for its own text
        // selection, and the interface gets no mouse events.
        execute!(io::stdout(), EnableMouseCapture)?;
    }
    let result = event_loop(&mut terminal, &mut app, ctx);
    // Give the terminal back in every case, also after an error.
    if ctx.mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut list_state = ListState::default();
    let mut watch = Watch::start(ctx.storage.root());
    while !app.quit {
        // Read the files that another program changed. While the input
        // line or a question is open, the change waits, so that the task
        // of the question stays the task on the screen.
        if let Some(watch) = &mut watch {
            if matches!(app.mode(), Mode::Normal) && watch.poll() {
                let pending = watch.take();
                app.reload_changed(&ctx.storage, pending.lists, pending.notes)?;
            }
        }
        // The interface stays open, so it reads the clock for each drawing.
        // The date can change, and the timer needs the current time.
        if let Some(clock) = Clock::read() {
            ctx.set_clock(clock);
            app.set_today(clock.today);
        }
        let timer = pomo::summary(&ctx.state_dir, ctx.now);
        terminal.draw(|frame| view::draw(frame, app, &mut list_state, timer.as_deref()))?;
        // Wait for an event, and draw again after a tick so that the timer
        // counts down.
        if !event::poll(TICK)? {
            continue;
        }
        match event::read()? {
            // A terminal can report the release of a key too. Act only on
            // the press.
            Event::Key(key) if key.kind == KeyEventKind::Press => on_key(key, app, ctx)?,
            // The mouse does nothing while the input line or a question is
            // open.
            Event::Mouse(mouse) if matches!(app.mode(), Mode::Normal) => {
                let size = terminal.size()?;
                let screen = Rect::new(0, 0, size.width, size.height);
                let areas = Areas::for_app(screen, app);
                on_mouse(mouse, &areas, list_state.offset(), app);
            }
            _ => {}
        }
    }
    Ok(())
}

fn on_key(key: KeyEvent, app: &mut App, ctx: &mut Ctx<'_>) -> CliResult<()> {
    if matches!(app.mode(), Mode::Input { .. }) {
        match key.code {
            KeyCode::Enter => app.submit(&mut ctx.storage)?,
            KeyCode::Esc => app.cancel(),
            // The input line handles the characters, the arrow keys,
            // Backspace, Delete, Home, End, and the Ctrl keys of a shell.
            _ => {
                if let Some(input) = app.input_mut() {
                    input.handle_event(&Event::Key(key));
                }
            }
        }
        return Ok(());
    }
    if matches!(app.mode(), Mode::ConfirmDelete(..)) {
        match key.code {
            KeyCode::Char('y') => app.confirm_delete(&mut ctx.storage)?,
            _ => app.cancel(),
        }
        return Ok(());
    }
    // A grid of days is the month view or the year view of the Agenda
    // tab. A dated view is every view of that tab except the schedule.
    // While the details pane has the focus, the keys that move the
    // selection work in that pane, and not on the grid or on the folders.
    let detail = app.focus() == Focus::Detail;
    let grid = app.grid_day().is_some() && !detail;
    let dated = matches!(app.agenda_view(), Some(view) if view != AgendaView::Schedule);
    let browser = app.browser() && !detail;
    match key.code {
        KeyCode::Char('q') => app.quit = true,
        // Esc goes back from the details pane to the list. In the list, it
        // removes the filter first, and quits when no filter is set.
        KeyCode::Esc if detail => app.set_focus(Focus::List),
        KeyCode::Esc => {
            if !app.clear_filter() {
                app.quit = true;
            }
        }
        // Enter goes into the thing under the selection: the details pane
        // from the list, a folder, a day of a grid, or the note of a row of
        // the details pane.
        KeyCode::Enter => app.enter(),
        KeyCode::Char('o') => app.toggle_focus(),
        KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace if detail => {
            app.set_focus(Focus::List);
        }
        // The details pane has no place at its right.
        KeyCode::Char('l') | KeyCode::Right if detail => {}
        KeyCode::Char('v') => app.cycle_view(1),
        KeyCode::Char('V') => app.cycle_view(-1),
        // In a grid of days, the keys that move the selection move the
        // selected day.
        KeyCode::Char('h') | KeyCode::Left if grid => app.move_day(-1),
        KeyCode::Char('l') | KeyCode::Right if grid => app.move_day(1),
        KeyCode::Char('j') | KeyCode::Down if grid => app.move_day(DAYS_IN_WEEK),
        KeyCode::Char('k') | KeyCode::Up if grid => app.move_day(-DAYS_IN_WEEK),
        // In a dated view, a step is the unit of the view: a day, a week,
        // a month, or a year.
        KeyCode::Char('[') if dated => app.move_period(-1),
        KeyCode::Char(']') if dated => app.move_period(1),
        KeyCode::Char('h') | KeyCode::Left if dated => app.move_period(-1),
        KeyCode::Char('l') | KeyCode::Right if dated => app.move_period(1),
        KeyCode::Char('.') if dated => app.go_today(),
        KeyCode::Backspace if dated => app.zoom_out(),
        // In the folders of the Notes tab, these keys go into a folder and
        // out of a folder.
        KeyCode::Char('l') | KeyCode::Right if browser => app.open_selected(),
        KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace if browser => app.go_up(),
        KeyCode::Char('j') | KeyCode::Down => app.move_by(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_by(-1),
        KeyCode::Char('g') | KeyCode::Home => app.select_first(),
        KeyCode::Char('G') | KeyCode::End => app.select_last(),
        // Only Tab, Shift+Tab, and the numbers change the tab. The arrow
        // keys and h and l do other things in some tabs, so they change the
        // tab in none.
        KeyCode::Tab => app.next_tab(),
        KeyCode::BackTab => app.previous_tab(),
        KeyCode::Char('a') => app.ask(Prompt::Add),
        KeyCode::Char('e') => app.ask(Prompt::Edit),
        KeyCode::Char('t') => app.ask(Prompt::Tag),
        KeyCode::Char('T') => app.ask(Prompt::Untag),
        KeyCode::Char('/') => app.ask(Prompt::Filter),
        KeyCode::Char('x') => app.complete(&mut ctx.storage)?,
        KeyCode::Char('d') => app.ask_delete(),
        KeyCode::Char('J') => app.move_task(&mut ctx.storage, 1)?,
        KeyCode::Char('K') => app.move_task(&mut ctx.storage, -1)?,
        KeyCode::Char('m') => app.move_to_todo(&mut ctx.storage)?,
        KeyCode::Char('p') => {
            let task = app.current_task_text();
            let result = pomo::start_work(ctx, task.as_deref(), None);
            show_timer_result(app, result);
        }
        KeyCode::Char('b') => {
            let result = pomo::start_break(ctx, false, None);
            show_timer_result(app, result);
        }
        KeyCode::Char('P') => {
            let result = pomo::stop(ctx);
            show_timer_result(app, result);
        }
        KeyCode::Char('r') => app.reload(&ctx.storage)?,
        KeyCode::Char(digit) => {
            if let Some(tab) = tab_for_digit(digit) {
                app.set_tab(tab);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Shows the lines of a timer command in the status line. An error, for
/// example a timer that still runs, is a message and does not close the
/// interface.
fn show_timer_result(app: &mut App, result: CliResult<Vec<String>>) {
    app.message = match result {
        Ok(lines) => lines.join(LINE_SEPARATOR),
        Err(error) => error.to_string(),
    };
}

/// Returns the tab for a number key. The key `1` is the first tab.
fn tab_for_digit(digit: char) -> Option<Tab> {
    let number = digit.to_digit(10)? as usize;
    Tab::ALL.get(number.checked_sub(1)?).copied()
}

fn on_mouse(mouse: MouseEvent, areas: &Areas, offset: usize, app: &mut App) {
    match mouse.kind {
        // A drag of the line between two panes moves the line. The drag
        // goes on until the button goes up, also when the mouse leaves the
        // line.
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some(divider) = app.drag() {
                app.move_divider(divider, areas.place_of(mouse.column));
            }
        }
        MouseEventKind::Up(MouseButton::Left) => app.set_drag(None),
        MouseEventKind::Down(MouseButton::Left) => {
            let (column, row) = (mouse.column, mouse.row);
            let detail_rows = app.detail_rows().len();
            if let Some(tab) = areas.tab_at(column, row) {
                app.set_tab(tab);
            } else if let Some(divider) = areas.divider_at(column, row) {
                app.set_drag(Some(divider));
            } else if let Some(view) = areas.view_at(column, row) {
                app.set_view(view);
            } else if let Some(index) = areas.detail_row_at(column, row, app, detail_rows) {
                // A click on a row of the details pane selects it, and a
                // second click on it goes to its note, folder, or project.
                if app.focus() == Focus::Detail && index == app.detail_selected() {
                    app.enter();
                } else {
                    app.set_focus(Focus::Detail);
                    // The pane does not take the focus if it has no row to
                    // select.
                    if app.focus() == Focus::Detail {
                        app.select(index);
                    }
                }
            } else if let (Some(day), Some(view)) = (app.grid_day(), app.agenda_view()) {
                // A click on a day of a grid selects the day, and a second
                // click on it opens the view with more detail.
                match areas.day_at(column, row, view, day) {
                    Some(clicked) if clicked == day => app.zoom_in(),
                    Some(clicked) => app.select_day(clicked),
                    None => {}
                }
            } else if areas.in_parent(column, row) {
                app.set_focus(Focus::List);
                app.go_up();
            } else if let Some(index) = areas.row_at(column, row, offset, app.rows().len()) {
                app.set_focus(Focus::List);
                // A second click on a folder opens it.
                if index == app.selected() {
                    app.open_selected();
                } else {
                    app.select(index);
                }
            }
        }
        // In a grid of days, the wheel moves by one month or one year.
        MouseEventKind::ScrollDown if app.grid_day().is_some() => app.move_period(1),
        MouseEventKind::ScrollUp if app.grid_day().is_some() => app.move_period(-1),
        MouseEventKind::ScrollDown => app.move_by(WHEEL_ROWS),
        MouseEventKind::ScrollUp => app.move_by(-WHEEL_ROWS),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::{Date, MemoryStorage};
    use ratatui::crossterm::event::KeyModifiers;

    fn app() -> App {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\n"),
            ("todo.txt", "one\ntwo\nthree\nfour\nfive\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        App::load(&storage, Config::default().rules(), today).unwrap()
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn a_number_key_selects_a_tab() {
        assert_eq!(tab_for_digit('1'), Some(Tab::Inbox));
        assert_eq!(tab_for_digit('2'), Some(Tab::Next));
        assert_eq!(tab_for_digit('5'), Some(Tab::Notes));
        assert_eq!(tab_for_digit('6'), Some(Tab::Review));
        for other in ['0', '7', '9', 'a'] {
            assert_eq!(tab_for_digit(other), None, "{other}");
        }
    }

    #[test]
    fn the_mouse_selects_tabs_and_rows_and_scrolls() {
        let mut app = app();
        let areas = Areas::new(Rect::new(0, 0, 100, 30));
        let click = MouseEventKind::Down(MouseButton::Left);

        // A click on the third row of the list selects it. The first row
        // is below the tabs and the border of the list.
        on_mouse(mouse(click, 5, 4), &areas, 0, &mut app);
        assert_eq!(app.selected(), 2);
        // A click below the last row and a click on the details pane change
        // nothing.
        on_mouse(mouse(click, 5, 20), &areas, 0, &mut app);
        on_mouse(mouse(click, 70, 1), &areas, 0, &mut app);
        assert_eq!(app.selected(), 2);

        // The wheel moves the selection and stops at the ends.
        on_mouse(mouse(MouseEventKind::ScrollDown, 5, 3), &areas, 0, &mut app);
        assert_eq!(app.selected(), 4);
        on_mouse(mouse(MouseEventKind::ScrollUp, 5, 3), &areas, 0, &mut app);
        on_mouse(mouse(MouseEventKind::ScrollUp, 5, 3), &areas, 0, &mut app);
        assert_eq!(app.selected(), 0);

        // A click on a tab name opens the tab.
        on_mouse(mouse(click, 2, 0), &areas, 0, &mut app);
        assert_eq!(app.tab(), Tab::Inbox);
        assert_eq!(app.rows().len(), 1);
    }

    #[test]
    fn the_mouse_opens_folders_and_selects_days() {
        let storage = MemoryStorage::with_files(&[
            ("todo.txt", "Call Bob due:2026-11-27\n"),
            ("notes/projects/plan.md", "# Plan\n"),
            ("notes/idea.md", "# Idea\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        let screen = Rect::new(0, 0, 100, 30);
        let click = MouseEventKind::Down(MouseButton::Left);

        // In the Notes tab, the list is the second of three columns. A
        // click on the selected folder opens it.
        app.set_tab(Tab::Notes);
        let areas = Areas::for_app(screen, &app);
        let list = areas.list;
        assert!(areas.parent.is_some());
        on_mouse(mouse(click, list.x + 1, list.y), &areas, 0, &mut app);
        assert_eq!(app.rows().len(), 2);
        assert_eq!(app.rows()[0].text, "projects/  (1)");
        // A click on the first column goes back to the folder above.
        on_mouse(mouse(click, 1, 1), &areas, 0, &mut app);
        assert_eq!(app.rows()[0].text, "notes/  (2)");

        // In the Agenda tab, a click on the name of a view opens it. The
        // bar with the names is the first row inside the border of the list.
        app.set_tab(Tab::Agenda);
        let areas = Areas::for_app(screen, &app);
        assert_eq!(areas.parent, None);
        on_mouse(mouse(click, 23, 2), &areas, 0, &mut app);
        assert_eq!(app.agenda_view(), Some(AgendaView::Month));

        // In the month grid, a click on a day selects it. The grid starts
        // below the bar, 1 column from the left side and 3 rows from the
        // top. Monday 30 November is in its sixth week.
        let areas = Areas::for_app(screen, &app);
        on_mouse(mouse(click, 1, 3 + 2 + 5), &areas, 0, &mut app);
        assert_eq!(app.grid_day(), Date::new(2026, 11, 30));
        // A click at the right of the grid changes nothing.
        on_mouse(mouse(click, 30, 5), &areas, 0, &mut app);
        assert_eq!(app.grid_day(), Date::new(2026, 11, 30));
        // The wheel moves by one month.
        on_mouse(mouse(MouseEventKind::ScrollDown, 5, 5), &areas, 0, &mut app);
        assert_eq!(app.grid_day(), Date::new(2026, 12, 30));
        // A second click on the selected day opens the day view. The 30th
        // of December 2026 is a Wednesday in the fifth week.
        on_mouse(mouse(click, 1 + 6, 3 + 2 + 4), &areas, 0, &mut app);
        assert_eq!(app.agenda_view(), Some(AgendaView::Day));
        assert_eq!(
            app.rows()[0].text,
            "Wednesday 30 December 2026 (in 33 days)"
        );
    }

    #[test]
    fn a_drag_moves_the_line_between_two_panes() {
        let storage = MemoryStorage::with_files(&[
            ("todo.txt", "one\ntwo\n"),
            ("notes/projects/plan.md", "# Plan\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        let screen = Rect::new(0, 0, 100, 30);
        let down = MouseEventKind::Down(MouseButton::Left);
        let drag = MouseEventKind::Drag(MouseButton::Left);
        let up = MouseEventKind::Up(MouseButton::Left);

        // The line at the left of the details pane is at column 55. A drag
        // without a line under the mouse moves nothing.
        let areas = Areas::for_app(screen, &app);
        on_mouse(mouse(drag, 70, 5), &areas, 0, &mut app);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 55);
        on_mouse(mouse(down, 55, 5), &areas, 0, &mut app);
        // The press on the line selects no row.
        assert_eq!(app.selected(), 0);
        on_mouse(mouse(drag, 70, 9), &areas, 0, &mut app);
        let areas = Areas::for_app(screen, &app);
        assert_eq!(areas.list_frame.width, 70);
        assert_eq!(areas.detail_frame.map(|detail| detail.x), Some(70));
        // The line stops before a pane closes.
        on_mouse(mouse(drag, 99, 9), &areas, 0, &mut app);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 90);
        on_mouse(mouse(drag, 0, 9), &areas, 0, &mut app);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 10);
        // After the button goes up, a move of the mouse changes nothing.
        on_mouse(mouse(up, 0, 9), &areas, 0, &mut app);
        on_mouse(mouse(drag, 40, 9), &areas, 0, &mut app);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 10);

        // The Notes tab has its own two lines, at columns 19 and 50.
        app.set_tab(Tab::Notes);
        let areas = Areas::for_app(screen, &app);
        assert_eq!((areas.list_frame.x, areas.list_frame.width), (20, 30));
        on_mouse(mouse(down, 19, 5), &areas, 0, &mut app);
        on_mouse(mouse(drag, 30, 5), &areas, 0, &mut app);
        on_mouse(mouse(up, 30, 5), &areas, 0, &mut app);
        let areas = Areas::for_app(screen, &app);
        assert_eq!(areas.parent_frame.map(|parent| parent.width), Some(30));
        assert_eq!((areas.list_frame.x, areas.list_frame.width), (30, 20));
        on_mouse(mouse(down, 50, 5), &areas, 0, &mut app);
        on_mouse(mouse(drag, 60, 5), &areas, 0, &mut app);
        on_mouse(mouse(up, 60, 5), &areas, 0, &mut app);
        let areas = Areas::for_app(screen, &app);
        assert_eq!((areas.list_frame.x, areas.list_frame.width), (30, 30));
        assert_eq!(areas.detail_frame.map(|detail| detail.x), Some(60));

        // The line of a grid of days is another line, so the grid keeps
        // its own width.
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Month);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 65);
    }
}
