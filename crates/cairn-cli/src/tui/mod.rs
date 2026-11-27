//! The full-screen interface, `cairn tui`.
//!
//! - [`state`] holds the tab, the rows, and the selection. It does not know
//!   about the terminal.
//! - [`browse`] builds the folders of the notes, and [`calendar`] builds
//!   the month grid.
//! - [`preview`] runs the program that previews a note, if the config
//!   file names one.
//! - [`theme`] has the colours and the styles.
//! - [`view`] computes the layout and draws the screen.
//! - [`watch`] reports the files that another program changed.
//! - This module owns the terminal. It reads the keys and the mouse and
//!   calls the state.

mod browse;
mod calendar;
mod preview;
mod state;
pub mod theme;
mod view;
mod watch;

use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
use ratatui::DefaultTerminal;
use tui_input::backend::crossterm::EventHandler;

use crate::app::{CliResult, Clock, Ctx};
use crate::pomo;

use self::preview::Previewer;
use self::state::{AgendaView, App, Focus, Mode, Prompt, Tab};
use self::view::{Areas, KEY_BACKSPACE, KEY_ENTER, KEY_ESC, KEY_TAB};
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
    app.set_theme(ctx.theme);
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
    let mut previewer = Previewer::new(ctx.preview_command.clone());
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
        // The preview of a note scrolls only as far as its last row, and
        // that depends on the size of its pane.
        let size = terminal.size()?;
        let areas = Areas::for_app(Rect::new(0, 0, size.width, size.height), app);
        // If the config file names a program for the preview of a note,
        // the preview is what the program prints for the selected note.
        // The program runs only when the note or the width changes.
        let external = match (app.preview_note(), areas.preview) {
            (Some(note), Some(pane)) => {
                previewer.lines(ctx.storage.root(), &note.path, &note.text, pane.width)
            }
            _ => None,
        };
        app.set_external_preview(external);
        app.set_preview_limit(view::preview_overflow(app, &areas));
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
            Event::Mouse(mouse) => {
                let size = terminal.size()?;
                let screen = Rect::new(0, 0, size.width, size.height);
                let areas = Areas::for_app(screen, app);
                // A click on a key of the bottom rows does what the key
                // does. This works while the input line or a question is
                // open too, for the keys that accept and cancel.
                let key = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    .then(|| view::key_at(app, &areas, mouse.column, mouse.row))
                    .flatten()
                    .and_then(key_code);
                if let Some(code) = key {
                    on_key(KeyEvent::new(code, KeyModifiers::NONE), app, ctx)?;
                } else if matches!(app.mode(), Mode::Normal) {
                    // The other uses of the mouse do nothing while the
                    // input line or a question is open. When the button
                    // goes up after a drag of a task, the task moves to the
                    // row under the mouse.
                    if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
                        if let Some((from, to)) = app.end_row_drag() {
                            app.move_row(&mut ctx.storage, from, to)?;
                        }
                    }
                    on_mouse(mouse, &areas, list_state.offset(), app);
                }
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
    // The same holds for the preview of a note.
    let detail = app.focus() != Focus::List;
    let grid = app.grid_day().is_some() && !detail;
    let dated = matches!(app.agenda_view(), Some(view) if view != AgendaView::Schedule);
    let browser = app.browser() && !detail;
    match key.code {
        KeyCode::Char('q') => app.quit = true,
        // Esc removes the filter first, and quits when no filter is set.
        // It does the same in every pane.
        KeyCode::Esc => {
            if !app.clear_filter() {
                app.quit = true;
            }
        }
        // Enter goes into the thing under the selection: the details pane
        // from the list, a folder, a day of a grid, or the note of a row of
        // the details pane.
        KeyCode::Enter => app.enter(),
        // o goes to the next pane of the tab, and O to the pane before.
        KeyCode::Char('o') => app.cycle_focus(1),
        KeyCode::Char('O') => app.cycle_focus(-1),
        // The keys that go to the left do nothing in a pane that is not
        // the list. The keys that go round the panes give the focus back
        // to the list.
        KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace if detail => {}
        // In the first column of the Notes tab, these keys open the
        // selected row, as they open a folder in the list. The other panes
        // have no place at their right.
        KeyCode::Char('l') | KeyCode::Right if app.focus() == Focus::Parent => app.enter(),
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
        // In the folders of the Notes tab, these keys go into a folder and
        // out of a folder.
        KeyCode::Char('l') | KeyCode::Right if browser => app.open_selected(),
        KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace if browser => app.go_up(),
        KeyCode::Char('j') | KeyCode::Down => app.move_by(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_by(-1),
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
        // The capital letter undoes the small letter.
        KeyCode::Char('X') => app.reopen(&mut ctx.storage)?,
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

/// Returns the key for the text of a key in the bottom rows, such as `x`,
/// `Enter`, or `Tab`. Returns `None` for a text that is not one key, such
/// as `1-6`.
fn key_code(text: &str) -> Option<KeyCode> {
    match text {
        KEY_ENTER => Some(KeyCode::Enter),
        KEY_TAB => Some(KeyCode::Tab),
        KEY_ESC => Some(KeyCode::Esc),
        KEY_BACKSPACE => Some(KeyCode::Backspace),
        _ => {
            let mut characters = text.chars();
            let character = characters.next()?;
            characters
                .next()
                .is_none()
                .then_some(KeyCode::Char(character))
        }
    }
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
            } else if let Some(index) =
                areas.row_at(mouse.column, mouse.row, offset, app.rows().len())
            {
                // A drag of a task goes to the row under the mouse. The
                // task moves when the button goes up.
                app.drag_row_to(index);
            }
        }
        MouseEventKind::Up(MouseButton::Left) => app.set_drag(None),
        MouseEventKind::Down(MouseButton::Left) => {
            let (column, row) = (mouse.column, mouse.row);
            let detail_rows = app.detail_rows().len();
            // The day of a grid of days under the mouse, with the selected
            // day. A click on another place of the grid, such as its border
            // or the space next to the days, is a click on the pane.
            let clicked_day = app
                .grid_day()
                .zip(app.agenda_view())
                .and_then(|(day, view)| {
                    areas
                        .day_at(column, row, view, day)
                        .map(|clicked| (clicked, day))
                });
            if let Some(tab) = areas.tab_at(column, row) {
                app.set_tab(tab);
            } else if let Some(divider) = areas.divider_at(column, row) {
                app.set_drag(Some(divider));
            } else if let Some(view) = areas.view_at(column, row) {
                app.set_view(view);
            } else if areas.in_preview(column, row) {
                app.set_focus(Focus::Preview);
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
            } else if let Some((clicked, day)) = clicked_day {
                // A click on a day of a grid selects the day, and a second
                // click on it opens the view with more detail. The grid
                // has the focus after the click.
                app.set_focus(Focus::List);
                if clicked == day {
                    app.zoom_in();
                } else {
                    app.select_day(clicked);
                }
            } else if let Some(index) =
                areas.parent_row_at(column, row, app, app.parent_rows().len())
            {
                // A click on a row of the first column selects it, and a
                // second click on it opens it.
                if app.focus() == Focus::Parent && index == app.parent_cursor() {
                    app.enter();
                } else {
                    app.set_focus(Focus::Parent);
                    app.select(index);
                }
            } else if let Some(index) = areas.row_at(column, row, offset, app.rows().len()) {
                app.set_focus(Focus::List);
                // A second click on a folder opens it.
                if index == app.selected() {
                    app.open_selected();
                } else {
                    app.select(index);
                }
                // The press can be the start of a drag that moves the task.
                app.start_row_drag(index);
            } else if let Some(pane) = areas.pane_at(column, row) {
                // A click on the border of a pane, or on a place of it
                // without a row, only gives the pane the focus. A pane that
                // cannot have the focus leaves the focus where it is.
                if app.panes().contains(&pane) {
                    app.set_focus(pane);
                }
            }
        }
        MouseEventKind::ScrollDown => on_wheel(1, mouse, areas, offset, app),
        MouseEventKind::ScrollUp => on_wheel(-1, mouse, areas, offset, app),
        _ => {}
    }
}

/// Does one step of the mouse wheel, down for 1 and up for -1. The wheel
/// works on the pane under the mouse:
///
/// - The preview of a note scrolls, if it has more rows than its pane.
/// - A list scrolls, if it has more rows than its pane. The selected row
///   stays as it is, so the wheel can take it out of view.
fn on_wheel(step: isize, mouse: MouseEvent, areas: &Areas, offset: usize, app: &mut App) {
    let (column, row) = (mouse.column, mouse.row);
    if areas.in_preview(column, row) {
        // The preview scrolls only if it has more rows than its pane, which
        // is when it has a scrollbar.
        if view::preview_overflow(app, areas) > 0 {
            app.scroll_preview(step * WHEEL_ROWS);
        }
    } else if !areas.in_list(column, row) || app.grid_day().is_some() {
        // The other panes are short lists, and a grid of days has no
        // scrollbar. They do not scroll, and the wheel does not go to
        // another month or year.
    } else {
        let height = usize::from(areas.list.height);
        app.scroll_list(step * WHEEL_ROWS, offset, height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::{Date, MemoryStorage};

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
    fn the_text_of_a_key_in_the_bottom_rows_gives_the_key() {
        assert_eq!(key_code("x"), Some(KeyCode::Char('x')));
        assert_eq!(key_code("X"), Some(KeyCode::Char('X')));
        assert_eq!(key_code("["), Some(KeyCode::Char('[')));
        assert_eq!(key_code("/"), Some(KeyCode::Char('/')));
        assert_eq!(key_code(KEY_ENTER), Some(KeyCode::Enter));
        assert_eq!(key_code(KEY_TAB), Some(KeyCode::Tab));
        assert_eq!(key_code(KEY_ESC), Some(KeyCode::Esc));
        assert_eq!(key_code(KEY_BACKSPACE), Some(KeyCode::Backspace));
        // A range of keys and a word are not one key.
        assert_eq!(key_code("1-6"), None);
        assert_eq!(key_code("another key"), None);
        assert_eq!(key_code(""), None);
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

        // The list fits in its pane, so the wheel does nothing. It never
        // changes the selected row.
        on_mouse(mouse(MouseEventKind::ScrollDown, 5, 3), &areas, 0, &mut app);
        on_mouse(mouse(MouseEventKind::ScrollUp, 5, 3), &areas, 0, &mut app);
        assert_eq!(app.selected(), 2);
        assert_eq!(app.list_scroll(), None);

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
        // A click on the border of the first column only gives that
        // column the focus. The shown folder stays.
        let areas = Areas::for_app(screen, &app);
        on_mouse(mouse(click, 1, 1), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::Parent);
        assert_eq!(app.rows()[0].text, "projects/  (1)");
        // A click on the border of the list gives the focus back to it.
        let border = areas.list_frame;
        on_mouse(mouse(click, border.x + 3, border.y), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);
        // In the vault folder, the first column has no rows, so a click on
        // it leaves the focus on the list.
        app.go_up();
        on_mouse(mouse(click, 1, 1), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);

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
        // A click on the border of the pane of the day gives that pane the
        // focus, and a click on the border of the grid gives the focus
        // back to the grid. The task that is due on the 27th is a row of
        // the pane of the day, so the pane can have the focus.
        app.select_day(today);
        let areas = Areas::for_app(screen, &app);
        let day_pane = areas
            .detail_frame
            .expect("a wide screen has a pane for the day");
        on_mouse(
            mouse(click, day_pane.x + 3, day_pane.y),
            &areas,
            0,
            &mut app,
        );
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(app.agenda_view(), Some(AgendaView::Month));
        let grid = areas.list_frame;
        on_mouse(mouse(click, grid.x + 3, grid.y), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);
        // A click on a day gives the focus to the grid too.
        app.set_focus(Focus::Detail);
        on_mouse(mouse(click, 1, 3 + 2 + 5), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.grid_day(), Date::new(2026, 11, 30));

        // A grid has no scrollbar, so the wheel does nothing. It does not
        // go to another month.
        on_mouse(mouse(MouseEventKind::ScrollDown, 5, 5), &areas, 0, &mut app);
        on_mouse(mouse(MouseEventKind::ScrollUp, 5, 5), &areas, 0, &mut app);
        assert_eq!(app.grid_day(), Date::new(2026, 11, 30));
        // A second click on the selected day opens the day view.
        on_mouse(mouse(click, 1, 3 + 2 + 5), &areas, 0, &mut app);
        assert_eq!(app.agenda_view(), Some(AgendaView::Day));
        assert_eq!(app.rows()[0].text, "Monday 30 November 2026 (in 3 days)");
    }

    #[test]
    fn the_wheel_scrolls_a_long_list_and_keeps_the_selected_row() {
        let lines: String = (1..=60).map(|number| format!("Task {number}\n")).collect();
        let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        // The pane of the list has 26 rows for the 60 tasks.
        let areas = Areas::new(Rect::new(0, 0, 100, 30));
        assert_eq!(areas.list.height, 26);
        let down = MouseEventKind::ScrollDown;
        let up = MouseEventKind::ScrollUp;

        // The second argument of the wheel is the first row in view.
        on_mouse(mouse(down, 5, 5), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), Some(3));
        assert_eq!(app.selected(), 0);
        on_mouse(mouse(up, 5, 5), &areas, 3, &mut app);
        assert_eq!(app.list_scroll(), Some(0));
        // The list stops when its last row is in view.
        on_mouse(mouse(down, 5, 5), &areas, 33, &mut app);
        assert_eq!(app.list_scroll(), Some(34));
        on_mouse(mouse(down, 5, 5), &areas, 34, &mut app);
        assert_eq!(app.list_scroll(), Some(34));
        assert_eq!(app.selected(), 0);
        // The wheel over the details pane does not scroll the list.
        on_mouse(mouse(up, 70, 5), &areas, 34, &mut app);
        assert_eq!(app.list_scroll(), Some(34));

        // A key that moves the selection brings the list back to it.
        app.move_by(1);
        assert_eq!(app.list_scroll(), None);
        assert_eq!(app.selected(), 1);
    }

    #[test]
    fn the_wheel_scrolls_the_preview_of_a_note_only_if_it_does_not_fit() {
        // The first note has 81 lines, and the second one has 1 line.
        let mut long = String::from("# Plan\n");
        for number in 1..=40 {
            long.push_str(&format!("\nline {number}\n"));
        }
        let storage = MemoryStorage::with_files(&[
            ("notes/plan.md", long.as_str()),
            ("notes/short.md", "# Short\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        app.set_tab(Tab::Notes);
        app.open_selected();
        let screen = Rect::new(0, 0, 100, 30);
        let areas = Areas::for_app(screen, &app);
        let preview = areas.preview.expect("a note has a preview");
        let (column, row) = (preview.x + 1, preview.y + 1);
        let down = MouseEventKind::ScrollDown;
        let up = MouseEventKind::ScrollUp;

        // The long note does not fit in the pane, so it scrolls. The wheel
        // works while the list has the focus.
        assert!(view::preview_overflow(&app, &areas) > 0);
        on_mouse(mouse(down, column, row), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), 3);
        assert_eq!(app.focus(), Focus::List);
        on_mouse(mouse(up, column, row), &areas, 0, &mut app);
        on_mouse(mouse(up, column, row), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), 0);

        // A click on the preview gives it the focus. The keys then scroll
        // it. Without a screen, it stops at the last line of the note: 1
        // line of the header, 1 empty line, and 81 lines of text.
        let click = MouseEventKind::Down(MouseButton::Left);
        on_mouse(mouse(click, column, row), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::Preview);
        app.move_by(2);
        assert_eq!(app.preview_scroll(), 2);
        app.select_last();
        assert_eq!(app.preview_scroll(), 82);
        // The screen sets how far the preview scrolls: as far as the rows
        // that do not fit in the pane.
        let limit = view::preview_overflow(&app, &areas);
        app.set_preview_limit(limit);
        assert_eq!(app.preview_scroll(), limit);
        app.select_first();
        assert_eq!(app.preview_scroll(), 0);

        // The short note fits in the pane. It has no scrollbar, and the
        // wheel does nothing.
        app.set_focus(Focus::List);
        app.move_by(1);
        let areas = Areas::for_app(screen, &app);
        assert_eq!(view::preview_overflow(&app, &areas), 0);
        on_mouse(mouse(down, column, row), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), 0);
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
