//! The full-screen interface, `cairn tui`.
//!
//! - [`state`] holds the tab, the rows, and the selection. It does not know
//!   about the terminal.
//! - [`view`] computes the layout and draws the screen.
//! - [`watch`] reports the files that another program changed.
//! - This module owns the terminal. It reads the keys and the mouse and
//!   calls the state.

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

use self::state::{App, Mode, Prompt, Tab};
use self::view::Areas;
use self::watch::Watch;

/// The longest time without a new drawing of the screen. The pomodoro timer
/// in the status line counts down at this pace.
const TICK: Duration = Duration::from_millis(500);
/// The number of rows that one step of the mouse wheel moves the selection.
const WHEEL_ROWS: isize = 3;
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
                let areas = Areas::new(Rect::new(0, 0, size.width, size.height));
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
    match key.code {
        KeyCode::Char('q') => app.quit = true,
        // Esc removes the filter first, and quits when no filter is set.
        KeyCode::Esc => {
            if !app.clear_filter() {
                app.quit = true;
            }
        }
        KeyCode::Char('j') | KeyCode::Down => app.move_by(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_by(-1),
        KeyCode::Char('g') | KeyCode::Home => app.select_first(),
        KeyCode::Char('G') | KeyCode::End => app.select_last(),
        KeyCode::Tab | KeyCode::Char('l') | KeyCode::Right => app.next_tab(),
        KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => app.previous_tab(),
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
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(tab) = areas.tab_at(mouse.column, mouse.row) {
                app.set_tab(tab);
            } else if let Some(index) =
                areas.row_at(mouse.column, mouse.row, offset, app.rows().len())
            {
                app.select(index);
            }
        }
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
        assert_eq!(tab_for_digit('6'), Some(Tab::Notes));
        assert_eq!(tab_for_digit('7'), Some(Tab::Review));
        for other in ['0', '8', '9', 'a'] {
            assert_eq!(tab_for_digit(other), None, "{other}");
        }
    }

    #[test]
    fn the_mouse_selects_tabs_and_rows_and_scrolls() {
        let mut app = app();
        let areas = Areas::new(Rect::new(0, 0, 100, 30));
        let click = MouseEventKind::Down(MouseButton::Left);

        // A click on the third row of the list selects it.
        on_mouse(mouse(click, 5, 3), &areas, 0, &mut app);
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
}
