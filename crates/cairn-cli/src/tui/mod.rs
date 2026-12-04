//! The full-screen interface, `cairn tui`.
//!
//! - [`state`] holds the tab, the rows, and the selection. It does not know
//!   about the terminal.
//! - [`browse`] builds the folders of the notes, and [`calendar`] builds
//!   the grids of days.
//! - [`keys`] has the table of the keys: what each key does, and when the
//!   bottom rows show it.
//! - [`preview`] runs the program that previews a note, if the config
//!   file names one.
//! - [`signals`] catches the signals that end the interface from outside,
//!   so that the terminal is given back first.
//! - [`theme`] has the colors and the styles.
//! - [`view`] computes the layout and draws the screen.
//! - [`watch`] reports the files that another program changed.
//! - This module owns the terminal. It reads the keys and the mouse and
//!   calls the state.

mod browse;
mod calendar;
mod keys;
mod preview;
mod signals;
mod state;
pub mod theme;
mod view;
mod watch;

use std::io;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use cairn_core::Settings;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEvent, KeyEventKind, KeyboardEnhancementFlags, MouseButton, MouseEvent,
    MouseEventKind, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    enable_raw_mode, supports_keyboard_enhancement, EnterAlternateScreen,
};
use ratatui::layout::Rect;
use ratatui::widgets::ListState;
use ratatui::{DefaultTerminal, Terminal};
use tui_input::backend::crossterm::EventHandler;
use tui_input::Input;

use crate::app::{CliResult, Clock, Ctx};
use crate::pomo;

use self::keys::{Action, HelpAction};
use self::preview::Previewer;
use self::signals::EndSignals;
use self::state::{App, Bar, Focus, Mode};
use self::view::{Areas, BarPress};
use self::watch::Watch;

/// The longest wait for an event. After it, the interface checks the
/// files, the clock, and the pomodoro timer, and draws the screen again if
/// one of them changed.
const TICK: Duration = Duration::from_millis(500);
/// The longest wait for an event while the program for the preview of a
/// note runs, so that its lines show soon after it ends.
const PREVIEW_WAIT: Duration = Duration::from_millis(50);
/// The most events that the interface handles before it draws the screen
/// again. A long stream of events still shows on the screen as it comes.
const MAX_BATCH: usize = 256;
/// The number of rows that one step of the mouse wheel moves the selection.
const WHEEL_ROWS: isize = 3;
/// The message when a person asks for the editor and no editor is set.
const NO_EDITOR: &str = "set $VISUAL or $EDITOR to edit a note";
/// The message when a person asks to edit the config file and no editor is set.
const NO_EDITOR_CONFIG: &str = "set $VISUAL or $EDITOR to edit the config file";
/// True if the terminal supports kitty keyboard enhancement flags (needed
/// for chords such as `Ctrl+,`). Checked once after raw mode is active.
static ENHANCED_KEYS: OnceLock<bool> = OnceLock::new();

fn enhanced_keys() -> bool {
    *ENHANCED_KEYS.get_or_init(|| supports_keyboard_enhancement().unwrap_or(false))
}
/// The text between two lines of a timer command in the status line.
const LINE_SEPARATOR: &str = "  ";
/// How long a message that is not an error stays in the status line.
const MESSAGE_TIME: Duration = Duration::from_secs(3);
/// The most characters that one paste adds to the input line. A longer
/// paste is cut, and the status line says so.
const MAX_PASTE: usize = 4096;
/// The message for Esc when there is no level to go back from.
const ESCAPE_DOES_NOT_QUIT: &str = "nothing to go back from. q quits.";
/// The name of the main thread. Only a panic of this thread gives the
/// terminal back.
const MAIN_THREAD: &str = "main";
/// The message for a paste while no input line is open.
const PASTE_NEEDS_INPUT: &str = "paste into the input line, for example after a or /";

/// Runs the interface until the person quits.
pub fn run(ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut app = App::load(&ctx.storage, ctx.rules.clone(), ctx.today)?;
    app.set_theme(ctx.theme);
    app.set_ganzhi(ctx.ganzhi);
    let mut terminal = ratatui::init();
    release_modes_on_panic(ctx.mouse);
    if let Err(error) = enter_modes(ctx.mouse) {
        // The terminal is already in the mode of the interface. Give it
        // back before the error goes to the person.
        leave_modes(ctx.mouse);
        ratatui::restore();
        return Err(error.into());
    }
    let signals = EndSignals::register();
    let result = event_loop(&mut terminal, &mut app, ctx, &signals);
    // Give the terminal back in every case, also after an error and after
    // a signal from outside.
    leave_modes(ctx.mouse);
    ratatui::restore();
    // A signal such as SIGTERM ends the process now, as it would have
    // without the interface.
    signals.end_as_asked();
    result
}

/// Turns on the modes of the terminal that `ratatui::init` does not know
/// about:
///
/// - Bracketed paste, so that pasted text comes as one event. Without
///   it, each pasted character would be a key, and a paste in the list
///   would complete and delete tasks.
/// - The mouse, if the config file allows it. Without it the terminal
///   keeps the mouse for its own text selection, and the interface gets
///   no mouse events.
fn enter_modes(mouse: bool) -> io::Result<()> {
    execute!(io::stdout(), EnableBracketedPaste)?;
    if enhanced_keys() {
        execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )?;
    }
    if mouse {
        execute!(io::stdout(), EnableMouseCapture)?;
    }
    Ok(())
}

/// Turns off the modes of [`enter_modes`]. It can run more than once.
fn leave_modes(mouse: bool) {
    if mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    if ENHANCED_KEYS.get().copied().unwrap_or(false) {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(io::stdout(), DisableBracketedPaste);
}

/// Turns off the modes of [`enter_modes`] if the interface panics.
///
/// `ratatui::init` installs a panic hook that restores the screen and the
/// raw mode, but it does not know about these modes. Without this hook,
/// the shell after a panic gets an escape code for each move of the mouse.
/// The new hook runs first and then calls the hook of ratatui, which
/// prints the panic message on the restored screen.
///
/// The hook is installed once. [`take_terminal`] takes the terminal back
/// after the editor without a hook of its own, so the hooks do not pile up.
///
/// Only a panic of the main thread gives the terminal back. A panic of
/// another thread, such as the program for the preview of a note, ends only
/// that thread, and the interface goes on drawing. If that panic restored
/// the terminal, the interface would draw on a screen that is no longer in
/// raw mode.
fn release_modes_on_panic(mouse: bool) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().name() != Some(MAIN_THREAD) {
            return;
        }
        leave_modes(mouse);
        previous(info);
    }));
}

/// Takes the terminal back after another program had it, as
/// `ratatui::try_init` does, but without a new panic hook. The hook of
/// [`release_modes_on_panic`] stays the only one.
fn take_terminal() -> io::Result<DefaultTerminal> {
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    Terminal::new(CrosstermBackend::new(io::stdout()))
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    ctx: &mut Ctx<'_>,
    signals: &EndSignals,
) -> CliResult<()> {
    let mut list_state = ListState::default();
    let mut watch = Watch::start(ctx.storage.root());
    let mut previewer = Previewer::new(ctx.preview_command.clone());
    let mut messages = MessageTimer::new(Instant::now());
    // The screen is drawn again only when something on it can have
    // changed: after an event, after a change of the files, or when the
    // date, the timer, or the message changes. The first pass draws it.
    let mut dirty = true;
    let mut timer: Option<String> = None;
    while !app.quit {
        // A signal from outside, such as SIGTERM, ends the interface at
        // most one TICK late, as a quit does.
        if signals.received().is_some() {
            break;
        }
        // Read the files that another program changed. While the input
        // line or a question is open, the change waits, so that the task
        // of the question stays the task on the screen.
        if let Some(watch) = &mut watch {
            if matches!(app.mode(), Mode::Normal) && watch.poll() {
                let pending = watch.take();
                // New settings change the views, so read everything again.
                let result = if pending.settings {
                    reload_settings(app, ctx)
                } else {
                    app.reload_changed(&ctx.storage, pending.lists, pending.notes)
                };
                report(app, result);
                dirty = true;
            }
        }
        // The interface stays open, so it reads the clock at each tick.
        // The date can change, and the timer needs the current time.
        if let Some(clock) = Clock::read() {
            ctx.set_clock(clock);
            if app.today() != clock.today {
                app.set_today(clock.today);
                dirty = true;
            }
        }
        // An old message goes away at most one TICK late.
        let had_message = !app.message.is_empty();
        messages.tick(app, Instant::now());
        if had_message && app.message.is_empty() {
            dirty = true;
        }
        // The line of the timer changes as it counts down, and when
        // another program starts or stops the timer.
        let now_timer = pomo::summary(&ctx.state_dir, ctx.now);
        if now_timer != timer {
            timer = now_timer;
            app.set_timer(timer.is_some());
            dirty = true;
        }
        // The program for the preview of a note runs in another thread.
        // When it ends, the screen shows its lines, or the drawing starts a
        // run for the note that is selected now.
        if previewer.poll() {
            dirty = true;
        }

        let size = terminal.size()?;
        let screen = Rect::new(0, 0, size.width, size.height);
        // A narrow screen shows only the list, so no other pane can have
        // the focus.
        app.set_narrow(view::narrow(screen));
        if dirty {
            // The preview of a note scrolls only as far as its last row,
            // and that depends on the size of its pane.
            let areas = Areas::for_app(screen, app);
            // If the config file names a program for the preview of a
            // note, the preview is what the program prints for the
            // selected note. The program runs in another thread, only when
            // the note or the width changes, and the built-in preview shows
            // until it ends.
            let external = match (app.preview_note(), areas.preview) {
                (Some(note), Some(pane)) => {
                    previewer.lines(ctx.storage.root(), &note.path, &note.text, pane.width)
                }
                _ => None,
            };
            app.set_external_preview(external);
            app.set_preview_limit(view::preview_overflow(app, &areas));
            // The help screen scrolls only as far as its last row, and
            // that depends on the size of the screen.
            app.set_help_limit(view::help_overflow(app, screen));
            terminal.draw(|frame| view::draw(frame, app, &mut list_state, timer.as_deref()))?;
            dirty = false;
        }
        // Wait for an event. After a TICK without one, the loop checks
        // the files, the clock, and the timer again. While the preview
        // program runs, the loop looks for its end more often.
        let wait = if previewer.busy() { PREVIEW_WAIT } else { TICK };
        if !event::poll(wait)? {
            continue;
        }
        // Every event can change the screen, also a resize of the
        // terminal, which `on_event` ignores.
        dirty = true;
        // Handle every event that already waits, and then draw once. The
        // mouse wheel and a drag send many events, faster than the screen
        // can be drawn for each one. Without this, the events would wait in
        // a queue, and the keys after them would come late. A click ends
        // the batch, so that the events after it find the screen that the
        // click made.
        for _ in 0..MAX_BATCH {
            let event = event::read()?;
            let click = matches!(event, Event::Mouse(mouse) if matches!(mouse.kind, MouseEventKind::Down(_)));
            on_event(event, app, ctx, terminal, list_state.offset())?;
            // `Ctrl+,` can change `preview_command` in the config file.
            previewer.set_command(ctx.preview_command.clone());
            if click || app.quit || !event::poll(Duration::ZERO)? {
                break;
            }
        }
    }
    Ok(())
}

/// Does what one event of the terminal asks for. `drawn_offset` is the
/// first row of the list on the screen that was drawn last.
fn on_event(
    event: Event,
    app: &mut App,
    ctx: &mut Ctx<'_>,
    terminal: &mut DefaultTerminal,
    drawn_offset: usize,
) -> CliResult<()> {
    let size = terminal.size()?;
    let screen = Rect::new(0, 0, size.width, size.height);
    // A screen below the smallest size shows only a message. A key that
    // changes something would act on rows that the person cannot see, so
    // only the keys that quit work, and the mouse does nothing.
    let too_small = view::too_small(screen);
    // In a batch of events, the wheel can have scrolled the list since the
    // last drawing. The list shows that row first at the next drawing.
    let offset = app.list_scroll().unwrap_or(drawn_offset);
    match event {
        // A terminal can report the release of a key too. Act only on the
        // press.
        Event::Key(key) if key.kind == KeyEventKind::Press && too_small => {
            if keys::quits(app, key) {
                app.quit = true;
            }
        }
        Event::Mouse(_) | Event::Paste(_) if too_small => {}
        Event::Paste(text) => paste(app, &text),
        // A click closes the help screen, and the wheel scrolls it.
        Event::Mouse(mouse) if app.help_open() => match mouse.kind {
            MouseEventKind::Down(_) => app.set_help(false),
            MouseEventKind::ScrollDown => app.scroll_help(WHEEL_ROWS),
            MouseEventKind::ScrollUp => app.scroll_help(-WHEEL_ROWS),
            _ => {}
        },
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            let result = on_key(key, app, ctx, terminal);
            report(app, result);
        }
        Event::Mouse(mouse) => {
            let areas = Areas::for_app(screen, app);
            // A click on a key of the bottom rows does what the key does.
            // The click works while the input line or a question is open
            // too.
            let key = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                .then(|| view::key_at(app, &areas, mouse.column, mouse.row))
                .flatten();
            if let Some(key) = key {
                let result = on_key(key, app, ctx, terminal);
                report(app, result);
            } else if matches!(app.mode(), Mode::PickTemplate { .. }) {
                match mouse.kind {
                    MouseEventKind::ScrollDown => app.move_template(1),
                    MouseEventKind::ScrollUp => app.move_template(-1),
                    _ => {}
                }
            } else if matches!(app.mode(), Mode::Normal) {
                // The other uses of the mouse do nothing while the input
                // line or a question is open. When the button goes up after
                // a drag of a task, the task moves to the row under the
                // mouse.
                if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
                    if let Some((from, to)) = app.end_row_drag() {
                        let result = app.move_row(&mut ctx.storage, from, to);
                        report(app, result);
                    }
                }
                on_mouse(mouse, &areas, offset, app);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Does what a key does now. The table of the keys says what that is.
///
/// A key that the table does not have in this state has the default of the
/// mode. The input line takes the key as text, the question before a delete
/// takes it as a no, and the tab ignores it.
///
/// Ctrl+C quits in every mode. Another key with Ctrl or Alt is not in the
/// table, so it goes only to the input line, for its shell keys.
fn on_key(
    key: KeyEvent,
    app: &mut App,
    ctx: &mut Ctx<'_>,
    terminal: &mut DefaultTerminal,
) -> CliResult<()> {
    if keys::is_quit_chord(key) {
        app.quit = true;
        return Ok(());
    }
    if keys::is_suspend_chord(key) {
        return suspend(app, ctx, terminal);
    }
    // The help screen only shows the keys. Its own keys scroll it and close
    // it, and another key does nothing, so that no key acts on a row while
    // the help covers the rows.
    if app.help_open() {
        match keys::help_action(key) {
            Some(HelpAction::Scroll(step)) => app.scroll_help(step),
            Some(HelpAction::Close) => app.set_help(false),
            None => {}
        }
        return Ok(());
    }
    if let Some(action) = keys::action_for_event(app, key) {
        return apply(action, app, ctx, terminal);
    }
    if matches!(app.mode(), Mode::ConfirmDelete(..) | Mode::MoveTo(..)) {
        app.cancel();
    } else if let Some(input) = app.input_mut() {
        // The input line handles the characters, the arrow keys,
        // Backspace, Delete, Home, End, and the Ctrl keys of a shell.
        input.handle_event(&Event::Key(key));
    }
    Ok(())
}

/// Stops the interface, as a shell stops a program on Ctrl+Z, and takes
/// the screen back when the shell continues it with `fg`.
///
/// The terminal is in raw mode, so Ctrl+Z is a key and not a signal. The
/// interface gives the terminal back to the shell first and then sends
/// the signal to itself. The process stops inside `raise`. The files that
/// another program changed meanwhile come from the watcher, as always.
#[cfg(unix)]
fn suspend(_app: &mut App, ctx: &mut Ctx<'_>, terminal: &mut DefaultTerminal) -> CliResult<()> {
    leave_modes(ctx.mouse);
    ratatui::restore();
    let stopped = signal_hook::low_level::raise(signal_hook::consts::SIGTSTP);
    // Take the screen back before anything else, also after an error. A
    // new terminal draws the whole screen again.
    *terminal = take_terminal()?;
    enter_modes(ctx.mouse)?;
    stopped?;
    Ok(())
}

/// Says that Ctrl+Z needs Unix. Other systems have no shell that stops a
/// program and brings it back.
#[cfg(not(unix))]
fn suspend(app: &mut App, _ctx: &mut Ctx<'_>, _terminal: &mut DefaultTerminal) -> CliResult<()> {
    app.message = "Ctrl+Z works only on Unix".to_string();
    Ok(())
}

/// Opens a note in the editor of the person, and reads the vault again
/// after the editor ends. `path` gives the vault path of the note, and it
/// runs only if an editor is set, so that it can create the note.
///
/// The editor needs the whole terminal. The interface leaves its screen,
/// waits for the editor, and takes the screen back.
fn edit_note<F>(
    app: &mut App,
    ctx: &mut Ctx<'_>,
    terminal: &mut DefaultTerminal,
    path: F,
) -> CliResult<()>
where
    F: FnOnce(&mut App, &mut Ctx<'_>) -> CliResult<Option<String>>,
{
    if ctx.editor.is_none() {
        app.show_error(NO_EDITOR.to_string());
        return Ok(());
    }
    let Some(path) = path(app, ctx)? else {
        return Ok(());
    };
    open_note_in_editor(app, ctx, terminal, &path)
}

/// Leaves the interface, opens `path` (a vault path) in the editor, restores
/// the interface, and reloads the vault.
fn open_note_in_editor(
    app: &mut App,
    ctx: &mut Ctx<'_>,
    terminal: &mut DefaultTerminal,
    path: &str,
) -> CliResult<()> {
    leave_modes(ctx.mouse);
    ratatui::restore();
    let edited = crate::note::open_in_editor(ctx, path);
    // Take the screen back before anything else, also after an error of
    // the editor. A new terminal draws the whole screen again.
    *terminal = take_terminal()?;
    enter_modes(ctx.mouse)?;
    edited?;
    app.reload(&ctx.storage)
}

/// Opens Cairn's config file in the editor and reloads the settings when
/// the editor exits. If the edited config file is invalid, keeps the
/// previous settings and reports the error in the status line.
fn edit_config(app: &mut App, ctx: &mut Ctx<'_>, terminal: &mut DefaultTerminal) -> CliResult<()> {
    if ctx.editor.is_none() {
        app.show_error(NO_EDITOR_CONFIG.to_string());
        return Ok(());
    }
    let Some(path) = ctx.config_path.clone() else {
        app.show_error("this platform has no config directory".to_string());
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mouse_before = ctx.mouse;
    leave_modes(mouse_before);
    ratatui::restore();
    let edited = crate::note::open_file_in_editor(ctx, &path);
    let reloaded = crate::config::load(&path);
    let mouse_after = reloaded.as_ref().map_or(mouse_before, |cfg| cfg.mouse());
    // Take the screen back before anything else, also after an error of
    // the editor. A new terminal draws the whole screen again.
    *terminal = take_terminal()?;
    enter_modes(mouse_after)?;
    edited?;
    match reloaded {
        Ok(config) => {
            ctx.on_finish = config.on_finish();
            ctx.mouse = config.mouse();
            ctx.theme = config.theme(ctx.no_color);
            ctx.preview_command = config.preview_command();
            app.set_theme(ctx.theme);
            app.message = "config reloaded".to_string();
        }
        Err(error) => {
            app.show_error(error.to_string());
        }
    }
    Ok(())
}

/// Reads the settings file of the vault and the whole vault again. The
/// watcher calls it when the settings file changes, and the reload key
/// calls it too. If the settings file is not valid, keeps the previous
/// settings and returns the error.
fn reload_settings(app: &mut App, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let settings = Settings::load(&ctx.storage)?;
    ctx.rules = settings.rules();
    ctx.lengths = settings.lengths();
    ctx.ganzhi = settings.ganzhi();
    app.set_ganzhi(ctx.ganzhi);
    app.reload_with_rules(&ctx.storage, ctx.rules.clone())
}

/// Applies an action of a key to the state. The terminal is here for the
/// one action that gives it to another program.
fn apply(
    action: Action,
    app: &mut App,
    ctx: &mut Ctx<'_>,
    terminal: &mut DefaultTerminal,
) -> CliResult<()> {
    match action {
        Action::Quit => app.quit = true,
        Action::Escape => {
            if !app.back() {
                app.message = ESCAPE_DOES_NOT_QUIT.to_string();
            }
        }
        Action::Enter => app.enter(),
        Action::CycleFocus(step) => app.cycle_focus(step),
        Action::FocusSide(step) => app.focus_side(step),
        Action::CycleView(step) => app.cycle_view(step),
        Action::MoveDay(days) => app.move_day(days),
        Action::MovePeriod(steps) => app.move_period(steps),
        Action::Today => app.go_today(),
        Action::OpenSelected => app.open_selected(),
        Action::GoUp => app.go_up(),
        Action::MoveBy(delta) => app.move_by(delta),
        // Only Tab, Shift+Tab, and the numbers change the tab. The arrow
        // keys and h and l do other things in some tabs, so they change the
        // tab in none.
        Action::NextTab => app.next_tab(),
        Action::PreviousTab => app.previous_tab(),
        Action::SetTab(tab) => app.set_tab(tab),
        Action::Ask(prompt) => app.ask(prompt),
        Action::EditNote => {
            edit_note(app, ctx, terminal, |app, _| Ok(app.current_note_path()))?;
        }
        Action::Journal => edit_note(app, ctx, terminal, |app, ctx| {
            app.journal_note(&mut ctx.storage).map(Some)
        })?,
        Action::PickTemplate => app.open_template_picker(&ctx.storage)?,
        Action::MoveTemplate(delta) => app.move_template(delta),
        Action::ChooseTemplate => app.choose_template(),
        Action::EditConfig => edit_config(app, ctx, terminal)?,
        Action::Complete => app.complete(&mut ctx.storage)?,
        Action::Reopen => app.reopen(&mut ctx.storage)?,
        Action::AskDelete => app.ask_delete(),
        Action::MoveTask(delta) => app.move_task(&mut ctx.storage, delta)?,
        Action::ToTodo => app.move_to_todo(&mut ctx.storage)?,
        Action::AskMove => app.ask_move(),
        Action::MoveTo(list) => app.move_to_list(&mut ctx.storage, list)?,
        Action::Archive => app.archive(&mut ctx.storage)?,
        Action::StartWork => {
            let task = app.current_task_text();
            let result = pomo::start_work(ctx, task.as_deref(), None);
            show_timer_result(app, result);
        }
        Action::StartBreak => {
            let result = pomo::start_break(ctx, false, None);
            show_timer_result(app, result);
        }
        Action::StopTimer => {
            let result = pomo::stop(ctx);
            show_timer_result(app, result);
        }
        Action::Help => app.set_help(true),
        Action::Reload => reload_settings(app, ctx)?,
        Action::Submit => {
            if let Some(path) = app.submit_at(&mut ctx.storage, ctx.hour, ctx.minute)? {
                if ctx.editor.is_some() {
                    open_note_in_editor(app, ctx, terminal, &path)?;
                }
            }
        }
        Action::Cancel => app.cancel(),
        Action::ConfirmDelete => app.confirm_delete(&mut ctx.storage)?,
    }
    Ok(())
}

/// Puts pasted text into the input line, at the cursor. The input line has
/// one line, so the text becomes one line. Without an open input line, a
/// paste does nothing and says so: its characters are text and never keys.
fn paste(app: &mut App, text: &str) {
    let Some(input) = app.input_mut() else {
        app.message = PASTE_NEEDS_INPUT.to_string();
        return;
    };
    let mut line = one_line(text);
    let cut = line.chars().count() > MAX_PASTE;
    if cut {
        line = line.chars().take(MAX_PASTE).collect();
    }
    let cursor = input.cursor();
    let value = input.value();
    let at = value
        .char_indices()
        .nth(cursor)
        .map_or(value.len(), |(index, _)| index);
    let joined = format!("{}{line}{}", &value[..at], &value[at..]);
    *input = Input::new(joined).with_cursor(cursor + line.chars().count());
    if cut {
        app.message = format!("the paste was cut to {MAX_PASTE} characters");
    }
}

/// Returns pasted text as one line. A line break becomes a space, and so
/// does a tab or another control character, which the input line cannot
/// show.
fn one_line(text: &str) -> String {
    text.lines()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect()
}

/// Shows the error of an action in the status line. A file that the
/// interface cannot read or write is a message and does not close the
/// interface. Only an error of the terminal itself closes it.
fn report(app: &mut App, result: CliResult<()>) {
    if let Err(error) = result {
        app.show_error(error.to_string());
    }
}

/// Clears a message of the status line that is not an error, after the
/// message was on the screen for [`MESSAGE_TIME`]. An error stays, so that
/// the person can read it and act on it.
struct MessageTimer {
    /// The message that the timer saw last.
    text: String,
    /// The time when that message first showed.
    since: Instant,
}

impl MessageTimer {
    fn new(now: Instant) -> MessageTimer {
        MessageTimer {
            text: String::new(),
            since: now,
        }
    }

    /// Starts the time of a new message, or clears an old message.
    fn tick(&mut self, app: &mut App, now: Instant) {
        if app.message != self.text {
            self.text.clone_from(&app.message);
            self.since = now;
        } else if !app.message.is_empty()
            && !app.message_is_error()
            && now.duration_since(self.since) >= MESSAGE_TIME
        {
            app.message.clear();
            self.text.clear();
        }
    }
}

/// Shows the lines of a timer command in the status line. An error, for
/// example a timer that still runs, is a message too.
fn show_timer_result(app: &mut App, result: CliResult<Vec<String>>) {
    match result {
        Ok(lines) => app.message = lines.join(LINE_SEPARATOR),
        Err(error) => report(app, Err(error)),
    }
}

fn on_mouse(mouse: MouseEvent, areas: &Areas, offset: usize, app: &mut App) {
    match mouse.kind {
        // A drag of the line between two panes moves the line. The drag
        // goes on until the button goes up, also when the mouse leaves the
        // line.
        MouseEventKind::Drag(MouseButton::Left) => {
            // A drag of a scrollbar scrolls the pane to the place of the
            // mouse, also when the mouse leaves the scrollbar.
            if let Some(bar) = app.bar_drag() {
                let place = areas.bar_place(bar, mouse.row, bar_last(bar, areas, app));
                scroll_bar_to(bar, place, areas, app);
            } else if let Some(divider) = app.drag() {
                app.move_divider(divider, areas.place_of(mouse.column));
            } else if let Some(index) =
                areas.row_at(mouse.column, mouse.row, offset, app.rows().len())
            {
                // A drag of a task goes to the row under the mouse. The
                // task moves when the button goes up.
                app.drag_row_to(index);
            }
        }
        MouseEventKind::Up(MouseButton::Left) => {
            app.set_drag(None);
            app.set_bar_drag(None);
        }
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
                        .day_at(column, row, view, day, app.ganzhi())
                        .map(|clicked| (clicked, day))
                });
            if let Some(tab) = areas.tab_at(column, row) {
                app.set_tab(tab);
            } else if let Some(bar) = areas.bar_at(column, row, app) {
                // A press on an arrow of a scrollbar scrolls one row. A
                // press on its track scrolls the pane to that place, and a
                // drag of the scrollbar starts. The focus stays where it
                // is, as it does for the wheel.
                match areas.bar_press(bar, row, bar_last(bar, areas, app)) {
                    BarPress::Up => scroll_bar_by(bar, -1, areas, offset, app),
                    BarPress::Down => scroll_bar_by(bar, 1, areas, offset, app),
                    BarPress::To(place) => {
                        app.set_bar_drag(Some(bar));
                        scroll_bar_to(bar, place, areas, app);
                    }
                }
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

/// Returns the largest position of the pane of a scrollbar: the number of
/// its rows that do not fit in it.
fn bar_last(bar: Bar, areas: &Areas, app: &App) -> usize {
    match bar {
        Bar::List => view::list_overflow(app, areas),
        // The last drawing counted the rows of the preview.
        Bar::Preview => app.preview_limit(),
    }
}

/// Scrolls the pane of a scrollbar so that it shows the row at `place`
/// first.
fn scroll_bar_to(bar: Bar, place: usize, areas: &Areas, app: &mut App) {
    match bar {
        Bar::List => app.scroll_list_to(place, usize::from(areas.list.height)),
        Bar::Preview => app.scroll_preview_to(place),
    }
}

/// Scrolls the pane of a scrollbar by a number of rows, down or up.
/// `offset` is the first row that the list shows now.
fn scroll_bar_by(bar: Bar, step: isize, areas: &Areas, offset: usize, app: &mut App) {
    match bar {
        Bar::List => app.scroll_list(step, offset, usize::from(areas.list.height)),
        Bar::Preview => app.scroll_preview(step),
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
        // The preview scrolls only if it has more rows than its pane. It
        // has a scrollbar in that case. The last drawing counted the rows.
        // Counting them again here would wrap every line of the note for
        // each step of the wheel.
        if app.preview_limit() > 0 {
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
    use super::state::{AgendaView, Tab};
    use super::*;
    use cairn_core::Rules;
    use cairn_core::{Date, MemoryStorage};
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    fn app() -> App {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\n"),
            ("todo.txt", "one\ntwo\nthree\nfour\nfive\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        App::load(&storage, Rules::standard(), today).unwrap()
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
    fn a_paste_goes_into_the_input_line_as_one_line() {
        let mut app = app();
        // Without an input line, the paste is not keys: `x` and `d` do
        // nothing to the tasks.
        let rows = app.rows().len();
        paste(&mut app, "xdy");
        assert_eq!(app.message, PASTE_NEEDS_INPUT);
        assert_eq!(app.rows().len(), rows);
        assert!(matches!(app.mode(), Mode::Normal));

        // In the input line, the text goes in at the cursor, and line
        // breaks and tabs become spaces.
        app.ask(state::Prompt::Add);
        *app.input_mut().unwrap() = Input::new("Buy  tiles".to_string()).with_cursor(4);
        paste(&mut app, "grout\r\nand\tglue\n");
        let input = app.input_mut().unwrap();
        assert_eq!(input.value(), "Buy grout and glue tiles");
        assert_eq!(input.cursor(), 4 + "grout and glue".len());

        // A very long paste is cut.
        *app.input_mut().unwrap() = Input::new(String::new());
        paste(&mut app, &"a".repeat(MAX_PASTE + 10));
        assert_eq!(app.input_mut().unwrap().value().len(), MAX_PASTE);
        assert_eq!(app.message, "the paste was cut to 4096 characters");
    }

    #[test]
    fn a_message_goes_away_after_a_time_and_an_error_stays() {
        let mut app = app();
        let start = Instant::now();
        let mut messages = MessageTimer::new(start);
        let later = |seconds| start + Duration::from_secs(seconds);

        app.message = "completed todo:1".to_string();
        messages.tick(&mut app, start);
        messages.tick(&mut app, later(2));
        assert_eq!(app.message, "completed todo:1");
        messages.tick(&mut app, later(3));
        assert_eq!(app.message, "");

        // A new message starts its own time.
        app.message = "reloaded".to_string();
        messages.tick(&mut app, later(4));
        messages.tick(&mut app, later(6));
        assert_eq!(app.message, "reloaded");

        app.show_error("cannot write todo.txt".to_string());
        assert!(app.message_is_error());
        messages.tick(&mut app, later(7));
        messages.tick(&mut app, later(60));
        assert_eq!(app.message, "cannot write todo.txt");
        // Another message replaces the error, and it is not an error.
        app.message = "added inbox:2".to_string();
        assert!(!app.message_is_error());
        messages.tick(&mut app, later(61));
        messages.tick(&mut app, later(64));
        assert_eq!(app.message, "");
    }

    #[test]
    fn a_number_key_selects_a_tab() {
        let app = app();
        let tab = |digit| keys::action_for(&app, KeyCode::Char(digit));
        assert_eq!(tab('1'), Some(Action::SetTab(Tab::Inbox)));
        assert_eq!(tab('2'), Some(Action::SetTab(Tab::Next)));
        assert_eq!(tab('5'), Some(Action::SetTab(Tab::Notes)));
        assert_eq!(tab('6'), Some(Action::SetTab(Tab::Review)));
        for other in ['0', '7', '9'] {
            assert_eq!(tab(other), None, "{other}");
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
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        let screen = Rect::new(0, 0, 100, 30);
        let click = MouseEventKind::Down(MouseButton::Left);

        // The Notes tab opens in the folder of the notes, and the list is
        // the second of three columns. A click on the selected folder
        // opens it.
        app.set_tab(Tab::Notes);
        let areas = Areas::for_app(screen, &app);
        let list = areas.list;
        assert!(areas.parent.is_some());
        assert_eq!(app.rows().len(), 2);
        assert_eq!(app.rows()[0].text, "projects/  (1)");
        on_mouse(mouse(click, list.x + 1, list.y), &areas, 0, &mut app);
        assert_eq!(app.folder(), "notes/projects");
        // Inside a folder, the first column shows the folder above. A
        // click on the border of the first column only gives that column
        // the focus. The shown folder stays.
        let areas = Areas::for_app(screen, &app);
        on_mouse(mouse(click, 1, 1), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::Parent);
        assert_eq!(app.folder(), "notes/projects");
        // A click on the border of the list gives the focus back to it.
        let border = areas.list_frame;
        on_mouse(mouse(click, border.x + 3, border.y), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);
        // Back in the top folder, the first column has no rows, so a click
        // on it leaves the focus on the list.
        app.go_up();
        let areas = Areas::for_app(screen, &app);
        on_mouse(mouse(click, 1, 1), &areas, 0, &mut app);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.folder(), "notes");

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
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        // The pane of the list has 26 rows for the 60 tasks.
        let areas = Areas::new(Rect::new(0, 0, 100, 30));
        assert_eq!(areas.list.height, 26);
        let down = MouseEventKind::ScrollDown;
        let up = MouseEventKind::ScrollUp;

        // The third argument of `on_mouse` is the first row in view.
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
    fn a_drag_of_the_scrollbar_of_the_list_scrolls_the_list() {
        let lines: String = (1..=60).map(|number| format!("Task {number}\n")).collect();
        let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        let screen = Rect::new(0, 0, 100, 30);
        let areas = Areas::for_app(screen, &app);
        let frame = areas.list_frame;
        let last = 60 - usize::from(areas.list.height);
        // The scrollbar is on the right border of the list. Its first and
        // last rows are the arrows, and the track is between them.
        let column = frame.x + frame.width - 1;
        let (top, bottom) = (frame.y + 1, frame.y + frame.height - 2);
        let down = MouseEventKind::Down(MouseButton::Left);
        let drag = MouseEventKind::Drag(MouseButton::Left);
        let up = MouseEventKind::Up(MouseButton::Left);

        // A press on the end of the track scrolls to the end, and a drag
        // goes with the mouse, also past the ends of the track.
        on_mouse(mouse(down, column, bottom - 1), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), Some(last));
        on_mouse(mouse(drag, column, top + 1), &areas, last, &mut app);
        assert_eq!(app.list_scroll(), Some(0));
        on_mouse(mouse(drag, 20, screen.height - 1), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), Some(last));
        on_mouse(mouse(drag, 20, 0), &areas, last, &mut app);
        assert_eq!(app.list_scroll(), Some(0));
        // The selected row and the line between the panes stay.
        assert_eq!(app.selected(), 0);
        assert_eq!(Areas::for_app(screen, &app).list_frame, frame);
        // After the button goes up, a drag does not scroll.
        on_mouse(mouse(up, 20, 0), &areas, 0, &mut app);
        on_mouse(mouse(drag, column, bottom - 1), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), Some(0));

        // The arrows scroll one row.
        on_mouse(mouse(down, column, bottom), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), Some(1));
        on_mouse(mouse(down, column, top), &areas, 1, &mut app);
        assert_eq!(app.list_scroll(), Some(0));
        on_mouse(mouse(up, column, top), &areas, 0, &mut app);

        // The left border of the details pane still moves the line.
        let detail = areas.detail_frame.expect("a wide screen has details");
        on_mouse(mouse(down, detail.x, 5), &areas, 0, &mut app);
        on_mouse(mouse(drag, 70, 5), &areas, 0, &mut app);
        on_mouse(mouse(up, 70, 5), &areas, 0, &mut app);
        assert_eq!(Areas::for_app(screen, &app).list_frame.width, 70);

        // A list that fits has no scrollbar, so its border is the line.
        let storage = MemoryStorage::with_files(&[("todo.txt", "one\ntwo\n")]);
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        let areas = Areas::for_app(screen, &app);
        assert_eq!(areas.bar_at(column, top + 1, &app), None);
        on_mouse(mouse(down, column, top + 1), &areas, 0, &mut app);
        assert_eq!(app.list_scroll(), None);
        assert!(app.drag().is_some());
    }

    #[test]
    fn a_drag_of_the_scrollbar_of_the_preview_scrolls_the_preview() {
        let mut long = String::from("# Plan\n");
        for number in 1..=40 {
            long.push_str(&format!("\nline {number}\n"));
        }
        let storage = MemoryStorage::with_files(&[("notes/plan.md", long.as_str())]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        app.set_tab(Tab::Notes);
        let screen = Rect::new(0, 0, 100, 30);
        let areas = Areas::for_app(screen, &app);
        // The drawing of the screen sets the limit, as the event loop does.
        let limit = view::preview_overflow(&app, &areas);
        assert!(limit > 0);
        app.set_preview_limit(limit);
        let frame = areas.preview_frame.expect("a note has a preview");
        let column = frame.x + frame.width - 1;
        let (top, bottom) = (frame.y + 1, frame.y + frame.height - 2);
        let down = MouseEventKind::Down(MouseButton::Left);
        let drag = MouseEventKind::Drag(MouseButton::Left);

        on_mouse(mouse(down, column, bottom - 1), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), limit);
        on_mouse(mouse(drag, column, top + 1), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), 0);
        on_mouse(
            mouse(MouseEventKind::Up(MouseButton::Left), column, top),
            &areas,
            0,
            &mut app,
        );
        on_mouse(mouse(down, column, bottom), &areas, 0, &mut app);
        assert_eq!(app.preview_scroll(), 1);
        // The focus stays on the list, as it does for the wheel.
        assert_eq!(app.focus(), Focus::List);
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
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
        app.set_tab(Tab::Notes);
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
        // The screen sets how far the preview scrolls. The limit is the
        // number of rows that do not fit in the pane.
        let limit = view::preview_overflow(&app, &areas);
        app.set_preview_limit(limit);
        assert_eq!(app.preview_scroll(), limit);
        app.select_first();
        assert_eq!(app.preview_scroll(), 0);

        // The short note fits in the pane. It has no scrollbar, and the
        // wheel does nothing. The drawing of the screen sets its limit, as
        // the event loop does before each batch of events.
        app.set_focus(Focus::List);
        app.move_by(1);
        let areas = Areas::for_app(screen, &app);
        assert_eq!(view::preview_overflow(&app, &areas), 0);
        app.set_preview_limit(view::preview_overflow(&app, &areas));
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
        let mut app = App::load(&storage, Rules::standard(), today).unwrap();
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
