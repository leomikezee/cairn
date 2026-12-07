use super::*;
use cairn_core::{Date, MemoryStorage};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use tui_input::Input;

use crate::tui::state::Prompt;
use crate::tui::state::testing::{load, today};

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
    // After the last label, and below the row of tabs, a place finds no tab.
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
    let mut app = load(&storage);
    app.move_by(1);

    let mut terminal = Terminal::new(TestBackend::new(100, 16)).unwrap();
    let mut list_state = ListState::default();
    terminal
        .draw(|frame| {
            draw(
                frame,
                &app,
                &mut list_state,
                Some((Phase::Work, "work 18:42  Order tiles")),
            );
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
    let app = load(&storage);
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
    let mut app = load(&storage);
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
    let mut app = load(&storage);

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
    app.cycle_focus(1);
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
    // Inside a folder, on a note, `l` goes to the preview, so `o/O`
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
        .draw(|frame| {
            draw(frame, app, &mut list_state, None);
        })
        .unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_scrollbar_is_where_the_mouse_finds_it() {
    let lines: String = (1..=60).map(|number| format!("Task {number}\n")).collect();
    let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
    let app = load(&storage);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    let mut list_state = ListState::default();
    terminal
        .draw(|frame| {
            draw(frame, &app, &mut list_state, None);
        })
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
    let mut app = load(&storage);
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
            .draw(|frame| {
                draw(frame, &app, &mut list_state, None);
            })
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
    let mut app = load(&storage);
    app.set_help(true);
    let screen = Rect::new(0, 0, MIN_WIDTH, 12);
    // A low and narrow screen has room for one column of few rows. The
    // rows that do not fit scroll, and the frame says how.
    let limit = help_overflow(&app, screen);
    assert!(limit > 0);
    // The event loop takes the limit from each drawing.
    app.set_viewport(Viewport {
        preview_limit: 0,
        help_limit: limit,
    });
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
    let mut app = load(&storage);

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
    let app = load(&storage);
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
    let mut app = load(&storage);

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
    let mut app = load(&storage);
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
    let today = today();
    let mut app = load(&storage);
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
    let today = today();
    let mut app = load(&storage);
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

    // The mouse finds a day of the grid at the place that the 干支 grid
    // gives it. The month starts on Saturday 2026-11-07, so the 27th is in
    // the fourth week of the grid, on Friday.
    let areas = Areas::for_app(screen(120, 20), &app);
    assert_eq!(
        areas.day_at(
            areas.list.x + 4 * crate::tui::calendar::GANZHI_CELL_WIDTH,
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
            areas.list.x + 4 * crate::tui::calendar::GANZHI_CELL_WIDTH,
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
    let today = today();
    let mut app = load(&storage);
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
    let today = today();
    let mut app = load(&storage);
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
    // screen. Those rows are the tabs, the border, and the bar of the
    // views. Inside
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
    let today = today();
    let mut app = load(&storage);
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
    let november = Month::gregorian(today).unwrap();
    let grid = Grid::for_month(&november, areas.list.width, areas.list.height);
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
    let items = ["a", "b", "c"].map(|name| DayItem::Project(name.to_string()));
    let shown = |rows: usize| -> Vec<String> {
        day_lines(Theme::default(), &items, rows)
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(shown(3), vec!["+a", "+b", "+c"]);
    assert_eq!(shown(5), vec!["+a", "+b", "+c"]);
    assert_eq!(shown(2), vec!["+a", "+2 more"]);
    assert_eq!(shown(1), vec!["+3 more"]);
    assert!(shown(0).is_empty());
}

/// Draws the screen of an app on a terminal of 140 by 30 and returns
/// the cells, with their styles.
fn cells(app: &App) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
    let mut list_state = ListState::default();
    terminal
        .draw(|frame| {
            draw(frame, app, &mut list_state, None);
        })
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
    // The test looks for the project together with the context after
    // it, so that the title of a project and a day of a grid do not match.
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
    let mut app = load(&storage);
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
    let mut app = load(&storage);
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
    let mut app = load(&storage);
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

#[test]
fn a_click_finds_the_first_of_the_things_that_share_its_place() {
    let lines: String = (1..=60).map(|number| format!("Task {number}\n")).collect();
    let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
    let app = load(&storage);
    let areas = Areas::for_app(screen(100, 30), &app);
    let frame = areas.list_frame;
    let border = frame.x + frame.width - 1;

    assert_eq!(areas.hit(2, 0, 0, &app), Some(Hit::Tab(Tab::Inbox)));
    // The list has more rows than fit, so its right border is a scrollbar
    // between the two corners. The scrollbar wins over the line between the
    // panes there. The corner and the left border of the details pane are
    // still the line.
    assert_eq!(
        areas.hit(border, frame.y + 2, 0, &app),
        Some(Hit::Bar(Bar::List))
    );
    assert_eq!(
        areas.hit(border, frame.y, 0, &app),
        Some(Hit::Divider(Divider::Detail))
    );
    assert_eq!(
        areas.hit(border + 1, frame.y + 2, 0, &app),
        Some(Hit::Divider(Divider::Detail))
    );
    // A row of the list counts from the first row in view, and a row of
    // the details pane counts from its own first row.
    let third = areas.list.y + 2;
    assert_eq!(areas.hit(5, third, 0, &app), Some(Hit::Row(Focus::List, 2)));
    assert_eq!(
        areas.hit(5, third, 10, &app),
        Some(Hit::Row(Focus::List, 12))
    );
    let detail = areas.detail.expect("a wide screen has details");
    assert_eq!(
        areas.hit(detail.x + 1, detail.y, 0, &app),
        Some(Hit::Row(Focus::Detail, 0))
    );
    // The border of a pane is the pane, and the bottom rows are nothing.
    assert_eq!(areas.hit(5, frame.y, 0, &app), Some(Hit::Pane(Focus::List)));
    assert_eq!(areas.hit(5, 29, 0, &app), None);
}
