//! The full-screen interface, `cairn tui`.
//!
//! - [`state`] holds the tab, the rows, and the selection. It does not know
//!   about the terminal.
//! - [`view`] computes the layout and draws the screen.
//! - This module owns the terminal. It reads the keys and the mouse and
//!   calls the state.

mod state;
mod view;

use std::io;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
    MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
use ratatui::DefaultTerminal;

use crate::app::{CliResult, Ctx};
use crate::pomo;

use self::state::{App, Tab};
use self::view::Areas;

/// The longest time without a new drawing of the screen. The pomodoro timer
/// in the status line counts down at this pace.
const TICK: Duration = Duration::from_millis(500);
/// The number of rows that one step of the mouse wheel moves the selection.
const WHEEL_ROWS: isize = 3;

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
    while !app.quit {
        let timer = pomo::summary(&ctx.state_dir, now());
        terminal.draw(|frame| view::draw(frame, app, &mut list_state, timer.as_deref()))?;
        // Wait for an event, and draw again after a tick so that the timer
        // counts down.
        if !event::poll(TICK)? {
            continue;
        }
        match event::read()? {
            // A terminal can report the release of a key too. Act only on
            // the press.
            Event::Key(key) if key.kind == KeyEventKind::Press => on_key(key.code, app, ctx)?,
            Event::Mouse(mouse) => {
                let size = terminal.size()?;
                let areas = Areas::new(Rect::new(0, 0, size.width, size.height));
                on_mouse(mouse, &areas, list_state.offset(), app);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Returns the current time in seconds after 1970-01-01 00:00 UTC. The
/// interface stays open, so it reads the clock for each drawing.
fn now() -> i64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

fn on_key(key: KeyCode, app: &mut App, ctx: &mut Ctx<'_>) -> CliResult<()> {
    match key {
        KeyCode::Char('q') | KeyCode::Esc => app.quit = true,
        KeyCode::Char('j') | KeyCode::Down => app.move_by(1),
        KeyCode::Char('k') | KeyCode::Up => app.move_by(-1),
        KeyCode::Char('g') | KeyCode::Home => app.select_first(),
        KeyCode::Char('G') | KeyCode::End => app.select_last(),
        KeyCode::Tab | KeyCode::Char('l') | KeyCode::Right => app.next_tab(),
        KeyCode::BackTab | KeyCode::Char('h') | KeyCode::Left => app.previous_tab(),
        KeyCode::Char('x') => app.complete(&mut ctx.storage)?,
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
        for other in ['0', '7', '9', 'a'] {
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
