//! The keys of the interface, in one table.
//!
//! Each row of the table is a [`Binding`]: some keys, what each key does,
//! and one condition. The condition says if the keys act now, and which
//! word the bottom rows show for them. The interface reads the table for
//! a key press, for the bottom rows, and for a click on the bottom rows.
//! A key therefore cannot act in one way and show in another.

// `j` and `k` move the selected day in a grid of days by one week.
use cairn_core::agenda::DAYS_IN_WEEK;
use cairn_core::ListKind;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::state::{AgendaView, App, Focus, Mode, Prompt, RowKind, Tab};

/// The character between the two keys of one entry of the bottom rows, as
/// in `x/X`.
const KEY_SEPARATOR: char = '/';
/// The letter that quits the interface with Ctrl, in every mode, as in other
/// terminal programs. The terminal is in raw mode, so Ctrl+C is a key and
/// not a signal.
const QUIT_CHORD: char = 'c';
/// The key that opens the help screen.
const HELP_KEY: char = '?';
/// The name of [`QUIT_CHORD`] on the help screen.
const QUIT_CHORD_LABEL: &str = "Ctrl+C";
/// The letter that stops the interface with Ctrl, in every mode, as a
/// shell stops a program. `fg` in the shell brings it back.
const SUSPEND_CHORD: char = 'z';
/// The name of [`SUSPEND_CHORD`] on the help screen.
#[cfg(unix)]
const SUSPEND_CHORD_LABEL: &str = "Ctrl+Z";
/// The letter that opens the journal note of a day with Ctrl.
const JOURNAL_CHORD: char = 'n';
/// The character that opens Cairn's config file with Ctrl.
const CONFIG_CHORD: char = ',';

/// What a key does. The event loop of the interface applies an action to
/// the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Goes back one level: removes the filter, gives the focus back to
    /// the list, or goes to the folder above. It never quits.
    Escape,
    /// Goes into the thing under the selection.
    Enter,
    CycleFocus(isize),
    /// Gives the focus to the pane at the left, for -1, or at the right,
    /// for 1.
    FocusSide(isize),
    CycleView(isize),
    /// Moves the selected day of a grid of days by a number of days.
    MoveDay(i64),
    /// Moves a dated view by a number of its units.
    MovePeriod(i64),
    Today,
    OpenSelected,
    GoUp,
    /// Moves the selection, or scrolls a pane without rows.
    MoveBy(isize),
    NextTab,
    PreviousTab,
    SetTab(Tab),
    Ask(Prompt),
    /// Opens the selected note in the editor of the person.
    EditNote,
    /// Opens the journal note of a day in the editor, and creates the note
    /// first if the day has none.
    Journal,
    /// Opens the template picker to create a note from a template.
    PickTemplate,
    /// Moves the selection in the template picker.
    MoveTemplate(isize),
    /// Confirms the selected template and asks for the note title.
    ChooseTemplate,
    /// Opens Cairn's config file in the editor and reloads settings.
    EditConfig,
    Complete,
    Reopen,
    AskDelete,
    /// Moves the selected task in its file by a number of rows.
    MoveTask(isize),
    ToTodo,
    /// Asks for the list that the selected task moves to.
    AskMove,
    /// Moves the task of the question to a list.
    MoveTo(ListKind),
    /// Moves every completed task to the archive.
    Archive,
    StartWork,
    StartBreak,
    StopTimer,
    Reload,
    /// Opens the help screen with every key that works now.
    Help,
    /// Accepts the text of the input line.
    Submit,
    /// Closes the input line or the question.
    Cancel,
    ConfirmDelete,
}

/// One key of a binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    code: KeyCode,
    /// True for a `Ctrl+...` key chord.
    control: bool,
    action: Action,
    /// True if the bottom rows show the key. An arrow key that does the
    /// same as a letter is not shown.
    shown: bool,
}

impl Key {
    fn event(self) -> KeyEvent {
        let modifiers = if self.control {
            KeyModifiers::CONTROL
        } else {
            KeyModifiers::NONE
        };
        KeyEvent::new(self.code, modifiers)
    }

    fn label(self) -> String {
        if self.control {
            return match self.code {
                KeyCode::Char(character) => format!("Ctrl+{}", character.to_ascii_uppercase()),
                other => format!("Ctrl+{other:?}"),
            };
        }
        match self.code {
            KeyCode::Char(character) => character.to_string(),
            KeyCode::Enter => "Enter".to_string(),
            KeyCode::Tab => "Tab".to_string(),
            KeyCode::Esc => "Esc".to_string(),
            KeyCode::Backspace => "Bksp".to_string(),
            KeyCode::Left => "←".to_string(),
            KeyCode::Right => "→".to_string(),
            KeyCode::Up => "↑".to_string(),
            KeyCode::Down => "↓".to_string(),
            KeyCode::BackTab => "Shift+Tab".to_string(),
            other => format!("{other:?}"),
        }
    }
}

/// A key that the bottom rows show.
fn key(code: KeyCode, action: Action) -> Key {
    Key {
        code,
        control: false,
        action,
        shown: true,
    }
}

/// A key with a character that the bottom rows show.
fn letter(character: char, action: Action) -> Key {
    key(KeyCode::Char(character), action)
}

/// A `Ctrl+...` chord.
fn ctrl(character: char, action: Action) -> Key {
    Key {
        code: KeyCode::Char(character),
        control: true,
        action,
        shown: true,
    }
}

/// A key that acts and that the bottom rows do not show.
fn hidden(code: KeyCode, action: Action) -> Key {
    Key {
        code,
        control: false,
        action,
        shown: false,
    }
}

/// The answer of the condition of a binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// The keys do not act.
    Off,
    /// The keys act, and the bottom rows do not show them. A key in this
    /// state has no use now, and its action says so in the status line.
    Hidden,
    /// The keys act, are omitted from the bottom rows to save space, and
    /// appear on the help screen with this word.
    Help(&'static str),
    /// The keys act, and the bottom rows and help screen show them with this
    /// word.
    Shown(&'static str),
}

impl When {
    /// Shows the word if the condition holds, and hides the keys if not.
    fn shown_if(condition: bool, word: &'static str) -> When {
        if condition {
            When::Shown(word)
        } else {
            When::Hidden
        }
    }

    /// Shows the word in the bottom rows if the condition holds, and lists
    /// the keys on the help screen otherwise.
    fn shown_or_help(condition: bool, word: &'static str) -> When {
        if condition {
            When::Shown(word)
        } else {
            When::Help(word)
        }
    }
}

/// One row of the table.
struct Binding {
    keys: Vec<Key>,
    /// A text after the shown keys that is not one of the keys, such as
    /// `1-6` for the number keys.
    extra: Option<HintKey>,
    when: fn(&Situation) -> When,
}

fn bind(keys: Vec<Key>, when: fn(&Situation) -> When) -> Binding {
    Binding {
        keys,
        extra: None,
        when,
    }
}

/// The facts about the state that the conditions of the table read. One
/// value serves every row, so the rows cannot read the state in different
/// ways.
struct Situation {
    /// The input line is open.
    input: bool,
    /// The question before a delete is open.
    confirm: bool,
    /// The question about the list for a task is open. The value is the
    /// list that the task is in.
    moving: Option<ListKind>,
    /// The template picker is open.
    picking_template: bool,
    tab: Tab,
    focus: Focus,
    /// The list pane has the focus.
    in_list: bool,
    /// The focus is on a grid of days: the list pane of the month view or
    /// of the year view.
    grid: bool,
    /// The view of the Agenda tab. `None` in another tab.
    view: Option<AgendaView>,
    /// The focus is on the folders of the Notes tab, in the list pane.
    browser: bool,
    /// The Notes tab can go from the shown folder to a folder above it.
    in_folder: bool,
    /// The selected row is a folder.
    folder: bool,
    /// The selected row is a note, a folder, or a project.
    target: bool,
    /// The selected row is a note.
    note: bool,
    /// The list of the selected task. `None` if the selected row is not a
    /// task.
    task: Option<ListKind>,
    more_panes: bool,
    /// A pane that can have the focus is at the left of the pane that has
    /// it.
    pane_left: bool,
    /// A pane that can have the focus is at the right of the pane that
    /// has it.
    pane_right: bool,
    /// The inbox or the todo list has a completed task.
    archivable: bool,
    /// The tab has more than one row.
    many_rows: bool,
    /// A filter is set.
    filtered: bool,
    /// A pomodoro timer is stored.
    timer: bool,
}

impl Situation {
    fn of(app: &App) -> Situation {
        let focus = app.focus();
        let in_list = focus == Focus::List;
        let selected = app.current().map(|row| row.kind);
        // Each build of the panes builds the rows of the details, so build
        // them once for the three fields that need them.
        let panes = app.panes();
        Situation {
            input: matches!(app.mode(), Mode::Input { .. }),
            confirm: matches!(app.mode(), Mode::ConfirmDelete(..)),
            moving: match app.mode() {
                Mode::MoveTo(kind, _) => Some(*kind),
                _ => None,
            },
            picking_template: matches!(app.mode(), Mode::PickTemplate { .. }),
            tab: app.tab(),
            focus,
            in_list,
            grid: app.grid_day().is_some() && in_list,
            view: app.agenda_view(),
            browser: app.browser() && in_list,
            in_folder: app.can_go_up(),
            folder: matches!(selected, Some(RowKind::Folder(_))),
            target: matches!(
                selected,
                Some(RowKind::Note(_) | RowKind::Folder(_) | RowKind::Project(_))
            ),
            note: matches!(selected, Some(RowKind::Note(_))),
            task: match selected {
                Some(RowKind::Task(kind, _)) => Some(kind),
                _ => None,
            },
            more_panes: panes.len() > 1,
            pane_left: app.side_pane_in(&panes, -1).is_some(),
            pane_right: app.side_pane_in(&panes, 1).is_some(),
            archivable: app.unarchived() > 0,
            many_rows: app.rows().len() > 1,
            filtered: !app.filter().is_empty(),
            timer: app.timer(),
        }
    }

    /// `l` gives the focus to the pane at the right, and the bottom rows
    /// show it. In a dated view `l` moves the day, and on a folder it opens
    /// the folder.
    fn right_pane(&self) -> bool {
        let owned = self.dated() || (self.browser && self.folder);
        self.normal() && self.in_list && !owned && self.pane_right
    }

    /// `h` gives the focus to the pane at the left, and the bottom rows
    /// show it.
    fn left_pane(&self) -> bool {
        self.normal() && matches!(self.focus, Focus::Detail | Focus::Preview) && self.pane_left
    }

    /// No input line, picker, or question is open.
    fn normal(&self) -> bool {
        !self.input && !self.confirm && self.moving.is_none() && !self.picking_template
    }

    /// The Agenda tab shows a view with a date: every view except the
    /// schedule.
    fn dated(&self) -> bool {
        matches!(self.view, Some(view) if view != AgendaView::Schedule)
    }
}

/// Returns the table of the keys. The order of the rows is the order of the
/// bottom rows.
///
/// A condition answers `When::Off` for a key that another row owns in this
/// state, so at most one row acts on a key. For example, `l` moves the day
/// in a grid of days, opens a folder in the Notes tab, and does nothing in
/// the details pane.
fn table() -> Vec<Binding> {
    use Action::*;
    use KeyCode::{BackTab, Backspace, Down, Left, Right, Up};
    let enter = KeyCode::Enter;
    let escape = KeyCode::Esc;
    let tab = KeyCode::Tab;

    // The number keys open the tabs. The bottom rows show their range.
    let mut tabs = vec![key(tab, NextTab), hidden(BackTab, PreviousTab)];
    for (position, tab) in Tab::ALL.into_iter().enumerate() {
        let digit = u32::try_from(position + 1)
            .ok()
            .and_then(|number| char::from_digit(number, 10));
        if let Some(digit) = digit {
            tabs.push(hidden(KeyCode::Char(digit), SetTab(tab)));
        }
    }

    vec![
        // The help screen comes first, so that a narrow screen, which
        // cannot show every key in the bottom rows, still shows this one.
        bind(vec![letter(HELP_KEY, Help)], |s| {
            if s.normal() {
                When::Shown("help")
            } else {
                When::Off
            }
        }),
        // The input line. Every other key goes to the line itself.
        bind(vec![key(enter, Submit)], |s| {
            if s.input {
                When::Shown("accept")
            } else {
                When::Off
            }
        }),
        bind(vec![key(escape, Cancel)], |s| {
            if s.input {
                When::Shown("cancel")
            } else {
                When::Off
            }
        }),
        // The question before a delete. Every key except `y` cancels, so
        // the second row has no key of its own. A click on it presses Esc,
        // which is one of those keys.
        bind(vec![letter('y', ConfirmDelete)], |s| {
            if s.confirm {
                When::Shown("delete")
            } else {
                When::Off
            }
        }),
        // The question about the list for a task. Each list has a key,
        // except the list that the task is in.
        bind(vec![letter('i', MoveTo(ListKind::Inbox))], |s| {
            if s.moving.is_some_and(|from| from != ListKind::Inbox) {
                When::Shown("inbox")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('t', MoveTo(ListKind::Todo))], |s| {
            if s.moving.is_some_and(|from| from != ListKind::Todo) {
                When::Shown("todo")
            } else {
                When::Off
            }
        }),
        // `x` and not `d`, as `x` completes a task outside the question,
        // and `d` deletes one.
        bind(vec![letter('x', MoveTo(ListKind::Done))], |s| {
            if s.moving.is_some_and(|from| from != ListKind::Done) {
                When::Shown("done")
            } else {
                When::Off
            }
        }),
        // The template picker.
        bind(
            vec![
                letter('j', MoveTemplate(1)),
                letter('k', MoveTemplate(-1)),
                hidden(Down, MoveTemplate(1)),
                hidden(Up, MoveTemplate(-1)),
            ],
            |s| {
                if s.picking_template {
                    When::Shown("move")
                } else {
                    When::Off
                }
            },
        ),
        bind(vec![key(enter, ChooseTemplate)], |s| {
            if s.picking_template {
                When::Shown("choose")
            } else {
                When::Off
            }
        }),
        bind(vec![key(escape, Cancel), letter('q', Cancel)], |s| {
            if s.picking_template {
                When::Shown("cancel")
            } else {
                When::Off
            }
        }),
        // Every other key cancels a question.
        Binding {
            keys: Vec::new(),
            extra: Some(HintKey {
                label: "another key".to_string(),
                key: Some(KeyEvent::new(escape, KeyModifiers::NONE)),
            }),
            when: |s| {
                if s.confirm || s.moving.is_some() {
                    When::Shown("cancel")
                } else {
                    When::Off
                }
            },
        },
        // The names of the tabs are on the screen, so the bottom rows leave
        // out their keys.
        Binding {
            keys: tabs,
            extra: Some(HintKey {
                label: format!("1-{}", Tab::ALL.len()),
                key: None,
            }),
            when: |s| {
                if s.normal() {
                    When::Help("tab")
                } else {
                    When::Off
                }
            },
        },
        // The keys that move the selection. In a grid of days they move
        // the selected day.
        bind(
            vec![
                letter('h', MoveDay(-1)),
                letter('l', MoveDay(1)),
                hidden(Left, MoveDay(-1)),
                hidden(Right, MoveDay(1)),
            ],
            |s| {
                if s.normal() && s.grid {
                    When::Shown("day")
                } else {
                    When::Off
                }
            },
        ),
        bind(
            vec![
                letter('j', MoveDay(DAYS_IN_WEEK)),
                letter('k', MoveDay(-DAYS_IN_WEEK)),
                hidden(Down, MoveDay(DAYS_IN_WEEK)),
                hidden(Up, MoveDay(-DAYS_IN_WEEK)),
            ],
            |s| {
                if s.normal() && s.grid {
                    When::Shown("week")
                } else {
                    When::Off
                }
            },
        ),
        bind(
            vec![
                letter('j', MoveBy(1)),
                letter('k', MoveBy(-1)),
                hidden(Down, MoveBy(1)),
                hidden(Up, MoveBy(-1)),
            ],
            |s| {
                if !s.normal() || s.grid {
                    When::Off
                } else if s.focus == Focus::Preview {
                    // The preview of a note has no rows to select.
                    When::Shown("scroll")
                } else {
                    When::shown_if(!s.in_list || s.many_rows, "move")
                }
            },
        ),
        // Enter goes into the thing under the selection. In the folders of
        // the Notes tab, `l` does the same.
        bind(
            vec![
                letter('l', OpenSelected),
                key(enter, Enter),
                hidden(Right, OpenSelected),
            ],
            |s| {
                if s.normal() && s.browser && s.folder {
                    When::Shown("open folder")
                } else {
                    When::Off
                }
            },
        ),
        bind(
            vec![letter('l', Enter), key(enter, Enter), hidden(Right, Enter)],
            |s| {
                if s.normal() && s.focus == Focus::Parent {
                    When::Shown("open")
                } else {
                    When::Off
                }
            },
        ),
        bind(vec![key(enter, Enter)], |s| {
            if !s.normal() || (s.browser && s.folder) || s.focus == Focus::Parent {
                // Another row has Enter in these states.
                When::Off
            } else if s.grid && s.view == Some(AgendaView::Year) {
                When::Shown("month")
            } else if s.grid {
                When::Shown("day")
            } else if matches!(s.focus, Focus::List | Focus::Preview) {
                // `h`, `l`, and `o` show the same in the bottom rows.
                if s.more_panes {
                    When::Help("next pane")
                } else {
                    When::Hidden
                }
            } else {
                When::shown_if(s.focus == Focus::Detail && s.target, "go to")
            }
        }),
        bind(
            vec![letter('h', GoUp), key(Backspace, GoUp), hidden(Left, GoUp)],
            |s| {
                if s.normal() && s.browser {
                    When::shown_if(s.in_folder, "folder above")
                } else {
                    When::Off
                }
            },
        ),
        // Where no other row has them, `h` and `l` and the arrow keys give
        // the focus to the pane at the left or at the right. In a list, `l`
        // goes to the details or to the preview of a note. This is also
        // true on a note in the folders, where `l` has no folder to open.
        // From the details or the preview, `h` goes back to the list.
        bind(
            vec![letter('l', FocusSide(1)), hidden(Right, FocusSide(1))],
            |s| {
                let owned = s.dated() || (s.browser && s.folder);
                if s.normal() && s.in_list && !owned {
                    When::shown_if(s.right_pane(), "right pane")
                } else {
                    When::Off
                }
            },
        ),
        bind(
            vec![letter('h', FocusSide(-1)), hidden(Left, FocusSide(-1))],
            |s| {
                if s.normal() && matches!(s.focus, Focus::Detail | Focus::Preview) {
                    When::shown_if(s.left_pane(), "left pane")
                } else {
                    When::Off
                }
            },
        ),
        // The keys that go round the panes. The bottom rows show them only
        // where `h` and `l` do not show a pane to go to, as in a dated view
        // or on a folder.
        bind(
            vec![letter('o', CycleFocus(1)), letter('O', CycleFocus(-1))],
            |s| {
                if !s.normal() {
                    When::Off
                } else if !s.more_panes {
                    When::Hidden
                } else if s.right_pane() || s.left_pane() {
                    When::Help("pane")
                } else {
                    When::Shown("pane")
                }
            },
        ),
        // The keys of the views of the Agenda tab.
        bind(
            vec![letter('v', CycleView(1)), letter('V', CycleView(-1))],
            |s| {
                if s.normal() {
                    When::shown_if(s.view.is_some(), "view")
                } else {
                    When::Off
                }
            },
        ),
        // The two keys go one step earlier and later. The word is the size
        // of the step, which is the unit of the view.
        bind(
            vec![letter('[', MovePeriod(-1)), letter(']', MovePeriod(1))],
            |s| {
                let step = match s.view {
                    Some(AgendaView::Day) => "day",
                    Some(AgendaView::Week) => "week",
                    Some(AgendaView::Month) => "month",
                    Some(AgendaView::Year) => "year",
                    Some(AgendaView::Schedule) | None => return When::Off,
                };
                if s.normal() {
                    When::Shown(step)
                } else {
                    When::Off
                }
            },
        ),
        // In the day view and the week view, `h` and `l` do the same as
        // `[` and `]`. The bottom rows show only the brackets.
        bind(
            vec![
                letter('h', MovePeriod(-1)),
                letter('l', MovePeriod(1)),
                hidden(Left, MovePeriod(-1)),
                hidden(Right, MovePeriod(1)),
            ],
            |s| {
                if s.normal() && s.dated() && s.in_list && !s.grid {
                    When::Hidden
                } else {
                    When::Off
                }
            },
        ),
        bind(vec![letter('.', Today)], |s| {
            if s.normal() && s.dated() {
                When::Shown("today")
            } else {
                When::Off
            }
        }),
        // A new note, plain or from a template in `notes/templates/`, and
        // creating a template itself. All work in every tab and show in
        // the bottom rows on the Notes tab.
        bind(vec![letter('n', Ask(Prompt::NewNote))], |s| {
            if s.normal() {
                When::shown_or_help(s.tab == Tab::Notes, "new note")
            } else {
                When::Off
            }
        }),
        // `t` makes a note from a template, and `T` makes a template.
        bind(vec![letter('t', PickTemplate)], |s| {
            if s.normal() {
                When::shown_or_help(s.tab == Tab::Notes, "from template")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('T', Ask(Prompt::NewTemplate))], |s| {
            if s.normal() {
                When::shown_or_help(s.tab == Tab::Notes, "new template")
            } else {
                When::Off
            }
        }),
        // The journal note of the day that a dated view shows. In the
        // schedule and in the other tabs, the day is today.
        bind(vec![ctrl(JOURNAL_CHORD, Journal)], |s| {
            if s.normal() {
                When::shown_or_help(s.view.is_some(), "journal")
            } else {
                When::Off
            }
        }),
        // The keys for the selected task. Without a task, a key says in
        // the status line that it needs one.
        bind(vec![letter('a', Ask(Prompt::Add))], |s| {
            if s.normal() {
                When::Shown("add")
            } else {
                When::Off
            }
        }),
        // On a note, `e` opens the note in the editor. On every other row,
        // `e` edits the line of a task.
        bind(vec![letter('e', Ask(Prompt::Edit))], |s| {
            if s.normal() && !s.note {
                When::shown_if(s.task.is_some(), "edit")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('e', EditNote)], |s| {
            if s.normal() && s.note {
                When::Shown("edit note")
            } else {
                When::Off
            }
        }),
        // The capital letter undoes the small letter: X opens a completed
        // task again.
        bind(vec![letter('x', Complete), letter('X', Reopen)], |s| {
            if s.normal() {
                When::shown_if(s.task.is_some(), "done")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('d', AskDelete)], |s| {
            if s.normal() {
                When::shown_if(s.task.is_some(), "delete")
            } else {
                When::Off
            }
        }),
        bind(
            vec![letter('J', MoveTask(1)), letter('K', MoveTask(-1))],
            |s| {
                // Only the Inbox tab and the Next tab are in the order of
                // the file.
                let in_file_order = matches!(s.tab, Tab::Inbox | Tab::Next);
                let useful = s.task.is_some() && s.in_list && in_file_order && s.many_rows;
                if s.normal() {
                    When::shown_if(useful, "move task")
                } else {
                    When::Off
                }
            },
        ),
        bind(vec![letter('m', ToTodo)], |s| {
            if s.normal() {
                When::shown_if(s.task == Some(ListKind::Inbox), "to todo")
            } else {
                When::Off
            }
        }),
        // M asks for the list, so it moves a task of any list to any list.
        // On a task of the inbox, `m` shows the usual move instead.
        bind(vec![letter('M', AskMove)], |s| {
            if !s.normal() {
                When::Off
            } else if s.task == Some(ListKind::Inbox) {
                When::Help("move to list")
            } else {
                When::shown_if(s.task.is_some(), "move to list")
            }
        }),
        // The key works in every tab, because it is about all the lists and
        // not about the selected row. The bottom rows show it in the tabs
        // of the lists and in the review.
        bind(vec![letter('A', Archive)], |s| {
            let list_tab = matches!(s.tab, Tab::Inbox | Tab::Next | Tab::Review);
            if !s.normal() {
                When::Off
            } else if !s.archivable {
                When::Hidden
            } else {
                When::shown_or_help(list_tab, "archive")
            }
        }),
        // p starts the timer and P stops it. The bottom rows show the key
        // that fits the timer now, and a break after a work session.
        bind(vec![letter('p', StartWork)], |s| {
            if s.normal() {
                When::shown_or_help(!s.timer, "start timer")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('P', StopTimer)], |s| {
            if s.normal() {
                When::shown_or_help(s.timer, "stop timer")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('b', StartBreak)], |s| {
            if s.normal() {
                When::shown_or_help(s.timer, "break")
            } else {
                When::Off
            }
        }),
        bind(vec![letter('/', Ask(Prompt::Filter))], |s| {
            if s.normal() {
                When::Shown("filter")
            } else {
                When::Off
            }
        }),
        // The file watcher reads a changed file by itself, so the key is
        // only for a case that it misses.
        bind(vec![letter('r', Reload)], |s| {
            if s.normal() {
                When::Help("reload")
            } else {
                When::Off
            }
        }),
        // Opens Cairn's config file in the editor and reloads settings.
        bind(vec![ctrl(CONFIG_CHORD, EditConfig)], |s| {
            if s.normal() {
                When::Help("config")
            } else {
                When::Off
            }
        }),
        // Esc goes back one level, and never quits. The word says what it
        // does now. With nothing to go back from, the key still works: it
        // says in the status line that q quits.
        bind(vec![key(escape, Escape)], |s| {
            if !s.normal() {
                When::Off
            } else if s.filtered {
                When::Shown("clear filter")
            } else if s.focus != Focus::List {
                When::Shown("back to list")
            } else if s.in_folder {
                // `h/Bksp folder above` is in the bottom rows already.
                When::Help("folder above")
            } else {
                When::Hidden
            }
        }),
        bind(vec![letter('q', Quit)], |s| {
            if s.normal() {
                When::Shown("quit")
            } else {
                When::Off
            }
        }),
    ]
}

/// Returns what a key event does now, handling both plain/Shift keys and
/// `Ctrl+...` chords in the table. Returns `None` if no row of the table
/// owns this key in the current state.
pub fn action_for_event(app: &App, key: KeyEvent) -> Option<Action> {
    let want_control = if is_plain(key) {
        false
    } else if is_ctrl_chord(key) {
        true
    } else {
        return None;
    };
    let situation = Situation::of(app);
    table()
        .into_iter()
        .filter(|binding| (binding.when)(&situation) != When::Off)
        .flat_map(|binding| binding.keys)
        .find(|entry| entry.control == want_control && entry.code == key.code)
        .map(|entry| entry.action)
}

/// Returns what a plain key does now. Returns `None` for a key that no row
/// of the table has in this state.
#[cfg(test)]
pub fn action_for(app: &App, code: KeyCode) -> Option<Action> {
    action_for_event(app, KeyEvent::new(code, KeyModifiers::NONE))
}

/// Returns true for a `Ctrl+...` chord without Alt or Shift.
fn is_ctrl_chord(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
        && !key.modifiers.contains(KeyModifiers::SHIFT)
}

/// What a key does while the help screen is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpAction {
    /// Scrolls the help screen by a number of rows, down or up.
    Scroll(isize),
    Close,
}

/// Returns what a key does while the help screen is open. `j`, `k`, and
/// the arrow keys scroll it. Esc, Enter, `q`, and the key that opened it
/// close it. Another key does nothing, so that a key pressed by mistake
/// neither closes the help nor acts on a row.
pub fn help_action(key: KeyEvent) -> Option<HelpAction> {
    if !is_plain(key) {
        return None;
    }
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => Some(HelpAction::Scroll(1)),
        KeyCode::Char('k') | KeyCode::Up => Some(HelpAction::Scroll(-1)),
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char(HELP_KEY) => {
            Some(HelpAction::Close)
        }
        _ => None,
    }
}

/// Returns true for Ctrl+C, which quits in every mode.
pub fn is_quit_chord(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(QUIT_CHORD)
}

/// Returns true for Ctrl+Z, which stops the interface in every mode.
pub fn is_suspend_chord(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(SUSPEND_CHORD)
}

/// Returns true for a key that quits now: Ctrl+C, or a key whose action in
/// the table is to quit.
pub fn quits(app: &App, key: KeyEvent) -> bool {
    is_quit_chord(key) || action_for_event(app, key) == Some(Action::Quit)
}

/// Returns true if the table can act on a key. The table has only plain
/// keys and Shift, so Ctrl+X does not complete a task and Alt+D does not
/// delete one.
///
/// Ctrl and Alt together are AltGr on some keyboards, which types
/// characters such as `[` and `/`. That key is a plain key.
pub fn is_plain(key: KeyEvent) -> bool {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    control == alt
}

/// One key of an entry of the bottom rows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HintKey {
    /// The text of the key on the screen, such as `x`, `Enter`, or `1-6`.
    label: String,
    /// The key event that a click on the label presses. `None` for a label
    /// that is not one key, such as `1-6`.
    key: Option<KeyEvent>,
}

impl HintKey {
    /// A key with its usual name on the screen.
    fn of(entry: Key) -> HintKey {
        HintKey {
            label: entry.label(),
            key: Some(entry.event()),
        }
    }
}

/// One entry of the bottom rows: its keys and a word for the action, as in
/// `x/X done`. The entry holds the keys themselves, so a click on the entry
/// presses a key and does not read the key back from the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    keys: Vec<HintKey>,
    pub action: &'static str,
}

impl Hint {
    /// Returns the keys as text, with the separator between two keys.
    pub fn keys_text(&self) -> String {
        let labels: Vec<&str> = self.keys.iter().map(|key| key.label.as_str()).collect();
        labels.join(&KEY_SEPARATOR.to_string())
    }

    /// Returns the number of columns of the entry: the keys, a space, and
    /// the action.
    pub fn width(&self) -> usize {
        self.keys_text().chars().count() + 1 + self.action.chars().count()
    }

    /// Returns the key event at a column of the entry. A column on one of
    /// the keys gives that key. A column on the separator, on the space, or
    /// on the word for the action gives the first key.
    pub fn key_at(&self, column: usize) -> Option<KeyEvent> {
        let mut start = 0;
        for key in &self.keys {
            let end = start + key.label.chars().count();
            if (start..end).contains(&column) {
                return key.key;
            }
            // The separator takes one column.
            start = end + 1;
        }
        self.keys.first()?.key
    }
}

/// Returns the entries of the bottom rows: each key that the table shows
/// now, with the word for its action. The entries depend on the tab, on
/// the view, on the pane that has the focus, on the selected row, and on
/// the open question.
///
/// One table gives the entries for every pane, so a key has the same word
/// and the same place in every pane where it does the same thing.
pub fn hints(app: &App) -> Vec<Hint> {
    let situation = Situation::of(app);
    table()
        .into_iter()
        .filter_map(|binding| {
            let When::Shown(action) = (binding.when)(&situation) else {
                return None;
            };
            let shown = binding.keys.iter().filter(|key| key.shown);
            let mut keys: Vec<HintKey> = shown.map(|key| HintKey::of(*key)).collect();
            keys.extend(binding.extra);
            Some(Hint { keys, action })
        })
        .collect()
}

/// One line of the help screen: every key of an action, and the word for
/// the action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpEntry {
    pub keys: String,
    pub action: &'static str,
}

/// Returns the lines of the help screen: each key that works now, also the
/// keys that the bottom rows leave out, with the word for its action. The
/// lines come from the same table as the bottom rows, so the two cannot
/// disagree.
///
/// - An entry of the bottom rows gets its hidden keys, such as the arrow
///   keys next to `j` and `k`. The number keys stay as their range, `1-6`.
/// - A hidden row of the table whose action a shown row has too joins
///   that row. In the day view, `h` and `l` join `[` and `]`.
/// - The last lines are Ctrl+Z, on Unix, and Ctrl+C, which work in every
///   mode.
pub fn help(app: &App) -> Vec<HelpEntry> {
    let situation = Situation::of(app);
    let mut entries: Vec<(Vec<Action>, Vec<String>, &'static str)> = Vec::new();
    let mut unnamed: Vec<Key> = Vec::new();
    for binding in table() {
        match (binding.when)(&situation) {
            When::Off => {}
            When::Hidden => unnamed.extend(binding.keys),
            When::Shown(action) | When::Help(action) => {
                let shown = binding.keys.iter().filter(|key| key.shown);
                let mut labels: Vec<String> = shown.map(|key| key.label()).collect();
                labels.extend(binding.extra.map(|extra| extra.label));
                let left_out = binding
                    .keys
                    .iter()
                    .filter(|key| !key.shown && !matches!(key.code, KeyCode::Char(_)));
                labels.extend(left_out.map(|key| key.label()));
                let actions = binding.keys.iter().map(|key| key.action).collect();
                entries.push((actions, labels, action));
            }
        }
    }
    for key in unnamed {
        let same = entries
            .iter_mut()
            .find(|(actions, ..)| actions.contains(&key.action));
        if let Some((_, labels, _)) = same {
            let label = key.label();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    let mut lines: Vec<HelpEntry> = entries
        .into_iter()
        .map(|(_, labels, action)| HelpEntry {
            keys: labels.join(&KEY_SEPARATOR.to_string()),
            action,
        })
        .collect();
    // Only a Unix shell can stop a program and bring it back.
    #[cfg(unix)]
    lines.push(HelpEntry {
        keys: SUSPEND_CHORD_LABEL.to_string(),
        action: "suspend",
    });
    lines.push(HelpEntry {
        keys: QUIT_CHORD_LABEL.to_string(),
        action: "quit",
    });
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use cairn_core::{Date, MemoryStorage};

    #[test]
    fn h_and_l_go_to_the_pane_at_the_left_and_at_the_right() {
        let storage = MemoryStorage::with_files(&[
            ("todo.txt", "Call Bob +work\n"),
            ("notes/a.md", "# A\n\nSee [[b]].\n"),
            ("notes/b.md", "# B\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        let mut app = App::load(&storage, Config::default().rules(), today).unwrap();
        let press = |app: &mut App, character| match action_for(app, KeyCode::Char(character)) {
            Some(Action::FocusSide(step)) => app.focus_side(step),
            other => panic!("{character} does {other:?}"),
        };

        // The Next tab: the task has a project, so the details can have
        // the focus. l goes there, and h comes back.
        assert!(hints(&app).iter().any(|hint| hint.action == "right pane"));
        press(&mut app, 'l');
        assert_eq!(app.focus(), Focus::Detail);
        assert_eq!(action_for(&app, KeyCode::Char('l')), None);
        press(&mut app, 'h');
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(action_for(&app, KeyCode::Right), Some(Action::FocusSide(1)));

        // The Notes tab, on a note in the folders: l goes to the preview,
        // and h back to the list. h in the list still goes up a folder.
        app.set_tab(Tab::Notes);
        assert!(app.browser());
        assert!(matches!(
            app.current().map(|row| row.kind),
            Some(RowKind::Note(_))
        ));
        press(&mut app, 'l');
        assert_eq!(app.focus(), Focus::Preview);
        press(&mut app, 'h');
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(action_for(&app, KeyCode::Char('h')), Some(Action::GoUp));
    }

    #[test]
    fn the_help_has_the_keys_that_the_bottom_rows_leave_out() {
        let mut app = app();
        let line = |app: &App, action: &str| {
            help(app)
                .into_iter()
                .find(|entry| entry.action == action)
                .map(|entry| entry.keys)
        };
        // The Next tab: the arrow keys beside j and k, and Shift+Tab beside
        // Tab. The number keys stay a range.
        app.set_tab(Tab::Next);
        assert_eq!(line(&app, "help").as_deref(), Some("?"));
        assert_eq!(line(&app, "move").as_deref(), Some("j/k/↓/↑"));
        assert_eq!(line(&app, "tab").as_deref(), Some("Tab/1-6/Shift+Tab"));
        assert_eq!(line(&app, "quit").as_deref(), Some("q"));
        assert_eq!(
            help(&app).last().map(|entry| entry.keys.as_str()),
            Some("Ctrl+C")
        );
        // The day view: h and l do what [ and ] do.
        app.set_tab(Tab::Agenda);
        app.set_view(AgendaView::Day);
        assert_eq!(line(&app, "day").as_deref(), Some("[/]/h/l/←/→"));
        // An open input line has only its own keys, Ctrl+Z on Unix, and
        // Ctrl+C.
        app.ask(Prompt::Add);
        let actions: Vec<&str> = help(&app).iter().map(|entry| entry.action).collect();
        if cfg!(unix) {
            assert_eq!(actions, ["accept", "cancel", "suspend", "quit"]);
        } else {
            assert_eq!(actions, ["accept", "cancel", "quit"]);
        }
    }

    #[test]
    fn only_plain_keys_and_shift_reach_the_table() {
        let with = |code, modifiers| KeyEvent::new(code, modifiers);
        let control = KeyModifiers::CONTROL;
        let alt = KeyModifiers::ALT;
        assert!(is_plain(with(KeyCode::Char('x'), KeyModifiers::NONE)));
        assert!(is_plain(with(KeyCode::Char('X'), KeyModifiers::SHIFT)));
        assert!(is_plain(with(KeyCode::BackTab, KeyModifiers::SHIFT)));
        assert!(!is_plain(with(KeyCode::Char('x'), control)));
        assert!(!is_plain(with(KeyCode::Char('d'), alt)));
        // AltGr types a character, so it is a plain key.
        assert!(is_plain(with(KeyCode::Char('['), control | alt)));

        assert!(is_quit_chord(with(KeyCode::Char('c'), control)));
        assert!(!is_quit_chord(with(KeyCode::Char('c'), KeyModifiers::NONE)));
        assert!(!is_quit_chord(with(KeyCode::Char('x'), control)));
        assert!(is_suspend_chord(with(KeyCode::Char('z'), control)));
        assert!(!is_suspend_chord(with(
            KeyCode::Char('z'),
            KeyModifiers::NONE
        )));
    }

    #[test]
    fn q_and_ctrl_c_quit_and_q_in_the_input_line_is_text() {
        let mut app = app();
        let key = |code, modifiers| KeyEvent::new(code, modifiers);
        let q = key(KeyCode::Char('q'), KeyModifiers::NONE);
        let ctrl_c = key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(quits(&app, q));
        assert!(quits(&app, ctrl_c));
        assert!(!quits(&app, key(KeyCode::Char('x'), KeyModifiers::NONE)));
        app.ask(Prompt::Add);
        assert!(!quits(&app, q));
        assert!(quits(&app, ctrl_c));
    }

    fn app() -> App {
        let storage = MemoryStorage::with_files(&[
            ("inbox.txt", "An idea\n"),
            ("todo.txt", "Call Bob\nSend mail\n"),
            ("notes/a.md", "# A\n"),
            ("notes/projects/b.md", "# B\n"),
        ]);
        let today = Date::new(2026, 11, 27).unwrap();
        App::load(&storage, Config::default().rules(), today).unwrap()
    }

    #[test]
    fn the_timer_keys_follow_the_timer() {
        let mut app = app();
        let shown = |app: &App| -> Vec<&'static str> {
            hints(app).iter().map(|hint| hint.action).collect()
        };
        assert!(shown(&app).contains(&"start timer"));
        assert!(!shown(&app).contains(&"stop timer"));
        assert!(!shown(&app).contains(&"break"));
        app.set_timer(true);
        assert!(!shown(&app).contains(&"start timer"));
        assert!(shown(&app).contains(&"stop timer"));
        assert!(shown(&app).contains(&"break"));
        // Every timer key works in both states, and the help lists them.
        for character in ['p', 'P', 'b'] {
            assert!(action_for(&app, KeyCode::Char(character)).is_some());
        }
        let help: Vec<&str> = help(&app).iter().map(|entry| entry.action).collect();
        for action in ["start timer", "stop timer", "break"] {
            assert!(help.contains(&action), "{action}");
        }
    }

    #[test]
    fn the_bottom_rows_leave_out_keys_that_another_entry_covers() {
        let mut app = app();
        let shown = |app: &App| -> Vec<&'static str> {
            hints(app).iter().map(|hint| hint.action).collect()
        };
        // The Next tab: the tab keys, reload, and the archive have no
        // entry while nothing is completed.
        let next = shown(&app);
        for hidden in ["tab", "reload", "archive"] {
            assert!(!next.contains(&hidden), "{hidden}");
        }
        let help: Vec<&str> = help(&app).iter().map(|entry| entry.action).collect();
        for action in ["tab", "reload"] {
            assert!(help.contains(&action), "{action}");
        }
        // On a task of the inbox, `m` shows and `M` is on the help screen.
        app.set_tab(Tab::Inbox);
        assert!(shown(&app).contains(&"to todo"));
        assert!(!shown(&app).contains(&"move to list"));
        assert_eq!(action_for(&app, KeyCode::Char('M')), Some(Action::AskMove));
        // A completed task shows the archive in the list tabs only.
        let mut app = {
            let storage = MemoryStorage::with_files(&[("todo.txt", "x Done\nOpen\n")]);
            let today = Date::new(2026, 11, 27).unwrap();
            App::load(&storage, Config::default().rules(), today).unwrap()
        };
        app.set_tab(Tab::Next);
        assert!(shown(&app).contains(&"archive"));
        app.set_tab(Tab::Notes);
        assert!(!shown(&app).contains(&"archive"));
        assert_eq!(action_for(&app, KeyCode::Char('A')), Some(Action::Archive));
    }

    #[test]
    fn at_most_one_row_acts_on_a_key() {
        // In each state that the tabs, the views, and the panes give, a
        // key belongs to one row at most. The first row would win, and the
        // second row would be dead.
        let mut app = app();
        for tab in Tab::ALL {
            app.set_tab(tab);
            for _ in 0..AgendaView::ALL.len() {
                app.cycle_view(1);
                for _ in 0..=app.panes().len() {
                    app.cycle_focus(1);
                    let situation = Situation::of(&app);
                    let mut seen: Vec<(KeyCode, bool)> = Vec::new();
                    for binding in table() {
                        if (binding.when)(&situation) == When::Off {
                            continue;
                        }
                        for key in binding.keys {
                            let id = (key.code, key.control);
                            assert!(
                                !seen.contains(&id),
                                "{id:?} is in two rows in the tab {tab:?}"
                            );
                            seen.push(id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_that_the_bottom_rows_show_does_something() {
        let mut app = app();
        for tab in Tab::ALL {
            app.set_tab(tab);
            for hint in hints(&app) {
                for key in &hint.keys {
                    if let Some(event) = key.key {
                        assert!(
                            action_for_event(&app, event).is_some(),
                            "{:?} is shown and does nothing in the tab {tab:?}",
                            key.label
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_edit_key_edits_a_task_or_opens_a_note() {
        let mut app = app();
        let edit = |app: &App| action_for(app, KeyCode::Char('e'));
        let shown = |app: &App| -> Vec<&'static str> {
            hints(app).iter().map(|hint| hint.action).collect()
        };
        // The Next tab has a task under the selection.
        assert_eq!(edit(&app), Some(Action::Ask(Prompt::Edit)));
        assert!(shown(&app).contains(&"edit"));

        // In the Notes tab, the first row is a folder, and a folder has
        // nothing to edit. The key still answers, with a message.
        app.set_tab(Tab::Notes);
        assert_eq!(edit(&app), Some(Action::Ask(Prompt::Edit)));
        assert!(!shown(&app).contains(&"edit"));

        // Inside the folder, the row is a note.
        app.open_selected();
        assert_eq!(edit(&app), Some(Action::EditNote));
        assert!(shown(&app).contains(&"edit note"));
        assert_eq!(
            app.current_note_path(),
            Some("notes/projects/b.md".to_string())
        );
    }

    #[test]
    fn the_question_about_a_list_has_a_key_for_each_other_list() {
        let mut app = app();
        // The Next tab has a task of the todo list under the selection.
        assert_eq!(action_for(&app, KeyCode::Char('M')), Some(Action::AskMove));
        app.ask_move();
        let action = |character| action_for(&app, KeyCode::Char(character));
        assert_eq!(action('i'), Some(Action::MoveTo(ListKind::Inbox)));
        assert_eq!(action('x'), Some(Action::MoveTo(ListKind::Done)));
        // The task is in the todo list, so that list has no key. The keys
        // of the tab do not work while the question is open.
        assert_eq!(action('t'), None);
        assert_eq!(action('d'), None);
        assert_eq!(action('e'), None);
        let shown: Vec<&str> = hints(&app).iter().map(|hint| hint.action).collect();
        assert_eq!(shown, vec!["inbox", "done", "cancel"]);
    }

    #[test]
    fn the_keys_depend_on_the_state() {
        let mut app = app();
        let action = |app: &App, character| action_for(app, KeyCode::Char(character));
        // The Next tab has rows of tasks.
        assert_eq!(action(&app, 'j'), Some(Action::MoveBy(1)));
        assert_eq!(action(&app, 'x'), Some(Action::Complete));
        assert_eq!(action(&app, '2'), Some(Action::SetTab(Tab::Next)));
        assert_eq!(action(&app, '9'), None);
        // The brackets have no use outside a dated view.
        assert_eq!(action(&app, '['), None);
        assert_eq!(action_for(&app, KeyCode::Down), Some(Action::MoveBy(1)));
        assert_eq!(
            action_for(&app, KeyCode::BackTab),
            Some(Action::PreviousTab)
        );

        // A question takes the keys of the tab away.
        app.ask_delete();
        assert_eq!(action(&app, 'y'), Some(Action::ConfirmDelete));
        assert_eq!(action(&app, 'x'), None);
        assert_eq!(action_for(&app, KeyCode::Esc), None);
        app.cancel();

        // The help screen has its own keys. A key that is not one of them
        // does nothing.
        let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert_eq!(
            help_action(press(KeyCode::Char('j'))),
            Some(HelpAction::Scroll(1))
        );
        assert_eq!(
            help_action(press(KeyCode::Up)),
            Some(HelpAction::Scroll(-1))
        );
        for code in [
            KeyCode::Esc,
            KeyCode::Enter,
            KeyCode::Char('q'),
            KeyCode::Char('?'),
        ] {
            assert_eq!(
                help_action(press(code)),
                Some(HelpAction::Close),
                "{code:?}"
            );
        }
        assert_eq!(help_action(press(KeyCode::Char('x'))), None);
        assert_eq!(help_action(press(KeyCode::Char('d'))), None);

        // The input line has two keys of its own.
        app.ask(Prompt::Add);
        assert_eq!(action_for(&app, KeyCode::Enter), Some(Action::Submit));
        assert_eq!(action_for(&app, KeyCode::Esc), Some(Action::Cancel));
        assert_eq!(action(&app, 'q'), None);
        assert_eq!(
            action_for_event(
                &app,
                KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL)
            ),
            None
        );
        app.cancel();

        // New note, template, journal, archive, and config shortcuts.
        assert_eq!(action(&app, 'n'), Some(Action::Ask(Prompt::NewNote)));
        assert_eq!(action(&app, 't'), Some(Action::PickTemplate));
        assert_eq!(action(&app, 'T'), Some(Action::Ask(Prompt::NewTemplate)));
        assert_eq!(action(&app, 'N'), None);
        assert_eq!(action(&app, 'A'), Some(Action::Archive));
        assert_eq!(
            action_for_event(
                &app,
                KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL)
            ),
            Some(Action::Journal)
        );
        assert_eq!(
            action_for_event(
                &app,
                KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL)
            ),
            None
        );
        assert_eq!(
            action_for_event(
                &app,
                KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL)
            ),
            Some(Action::EditConfig)
        );

        // Help lists all five global note/template/config shortcuts even
        // outside Notes and Agenda tabs.
        let help_entries = help(&app);
        for (keys_label, action_label) in [
            ("n", "new note"),
            ("t", "from template"),
            ("T", "new template"),
            ("Ctrl+N", "journal"),
            ("Ctrl+,", "config"),
        ] {
            assert!(
                help_entries
                    .iter()
                    .any(|e| e.keys == keys_label && e.action == action_label),
                "missing ({keys_label}, {action_label}) in {help_entries:?}"
            );
        }

        // Template picker mode owns j/k, Enter, and Esc/q.
        let with_templates =
            MemoryStorage::with_files(&[("notes/templates/a.md", "# {{title}}\n")]);
        let mut picker_app = App::load(
            &with_templates,
            Config::default().rules(),
            Date::new(2026, 11, 27).unwrap(),
        )
        .unwrap();
        picker_app.open_template_picker(&with_templates).unwrap();
        assert_eq!(action(&picker_app, 'j'), Some(Action::MoveTemplate(1)));
        assert_eq!(action(&picker_app, 'k'), Some(Action::MoveTemplate(-1)));
        assert_eq!(
            action_for(&picker_app, KeyCode::Enter),
            Some(Action::ChooseTemplate)
        );
        assert_eq!(action_for(&picker_app, KeyCode::Esc), Some(Action::Cancel));
        assert_eq!(action(&picker_app, 'q'), Some(Action::Cancel));
        assert_eq!(action(&picker_app, 'x'), None);
    }
}
