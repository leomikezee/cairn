use super::testing::{at, load, today};
use super::*;
use crate::tui::calendar::DayItem;
use cairn_core::MemoryStorage;

fn storage() -> MemoryStorage {
    MemoryStorage::with_files(&[
        ("inbox.txt", "An idea\nAnother idea\n"),
        (
            "todo.txt",
            "(A) Call Bob @phone due:2026-11-28\n\
             Order tiles +kitchen note:202611271030\n\
             Quote from Ann +kitchen @waiting due:2026-11-20\n\
             Renew passport +travel t:2026-12-15\n",
        ),
        (
            "notes/202611271030-tile-choices.md",
            "---\nid: \"202611271030\"\ntitle: Tile choices\ntype: permanent\ntags: [kitchen]\n---\n\nWhite or grey.\nSee [[Grout]] and [[missing]].\n",
        ),
        ("notes/grout.md", "# Grout\n\nBack to [[Tile choices]].\n"),
    ])
}

fn app() -> App {
    load(&storage())
}

fn texts(app: &App) -> Vec<&str> {
    app.rows().iter().map(|row| row.text.as_str()).collect()
}

#[test]
fn opens_on_the_next_actions() {
    let app = app();
    assert_eq!(app.tab(), Tab::Next);
    assert_eq!(
        texts(&app),
        vec![
            "todo:1  (A) Call Bob @phone due:2026-11-28",
            "todo:2  Order tiles +kitchen note:202611271030",
        ]
    );
}

#[test]
fn each_tab_has_its_rows() {
    let mut app = app();
    app.set_tab(Tab::Inbox);
    assert_eq!(
        texts(&app),
        vec!["inbox:1  An idea", "inbox:2  Another idea"]
    );
    app.set_tab(Tab::Agenda);
    assert_eq!(
        texts(&app),
        vec![
            "2026-11-20  7 days ago  Quote from Ann +kitchen @waiting due:2026-11-20",
            "2026-11-28  tomorrow  Call Bob @phone due:2026-11-28",
        ]
    );
    app.set_tab(Tab::Projects);
    assert_eq!(
        texts(&app),
        vec!["+kitchen  2 open, 1 next", "+travel  1 open, 0 next"]
    );
    // The Notes tab starts in the folder of the notes.
    app.set_tab(Tab::Notes);
    assert_eq!(app.folder(), "notes");
    assert_eq!(
        texts(&app),
        vec!["202611271030  Tile choices", "grout  Grout"]
    );
}

#[test]
fn the_selection_stays_in_the_list_and_each_tab_keeps_its_place() {
    let mut app = app();
    app.move_by(-1);
    assert_eq!(app.selected(), 0);
    app.move_by(1);
    assert_eq!(app.selected(), 1);
    app.move_by(5);
    assert_eq!(app.selected(), 1);
    app.select_first();
    assert_eq!(app.selected(), 0);
    app.select_last();
    assert_eq!(app.selected(), 1);

    // Each tab keeps its own selected row.
    app.select_first();
    app.next_tab();
    assert_eq!(app.tab(), Tab::Agenda);
    assert_eq!(app.selected(), 0);
    app.select(1);
    app.previous_tab();
    assert_eq!(app.tab(), Tab::Next);
    assert_eq!(app.selected(), 0);
    app.set_tab(Tab::Agenda);
    assert_eq!(app.selected(), 1);

    // The tabs wrap at both ends.
    app.set_tab(Tab::Inbox);
    app.previous_tab();
    assert_eq!(app.tab(), Tab::Review);
    app.next_tab();
    assert_eq!(app.tab(), Tab::Inbox);
}

#[test]
fn completing_a_task_writes_the_file_and_updates_the_list() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:1");
    // The completed task moved to the archive, so the next task is on
    // the first line now.
    assert_eq!(
        texts(&app),
        vec!["todo:1  Order tiles +kitchen note:202611271030"]
    );
    let text = todo(&storage);
    assert!(text.starts_with("Order tiles"), "{text}");
    assert_eq!(
        storage.read("done.txt").unwrap().unwrap(),
        "x 2026-11-27 Call Bob @phone due:2026-11-28 pri:A\n"
    );

    // A row that is not a task changes nothing.
    app.set_tab(Tab::Notes);
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, NEEDS_TASK);
    assert_eq!(storage.read("todo.txt").unwrap().unwrap(), text);
}

#[test]
fn the_journal_note_is_for_the_day_of_the_view_or_for_today() {
    let mut storage = storage();
    let mut app = load(&storage);
    // The Next tab has no day, so the note is for today.
    assert_eq!(
        app.journal_note(&mut storage).unwrap(),
        "journal/2026-11-27.md"
    );
    assert_eq!(
        storage.read("journal/2026-11-27.md").unwrap().as_deref(),
        Some("# 2026-11-27\n")
    );

    // The schedule of the Agenda tab has no day either.
    app.set_tab(Tab::Agenda);
    assert_eq!(
        app.journal_note(&mut storage).unwrap(),
        "journal/2026-11-27.md"
    );
    // A dated view has a day, and the note is for that day.
    app.set_view(AgendaView::Day);
    app.move_day(3);
    assert_eq!(
        app.journal_note(&mut storage).unwrap(),
        "journal/2026-11-30.md"
    );
    assert!(storage.exists("journal/2026-11-30.md").unwrap());
}

#[test]
fn a_task_moves_to_the_list_that_a_person_names() {
    let mut storage = storage();
    let mut app = load(&storage);
    // The selected task is the first task of the todo list.
    app.ask_move();
    assert!(matches!(app.mode(), Mode::MoveTo(ListKind::Todo, 0)));
    app.move_to_list(&mut storage, ListKind::Inbox).unwrap();
    assert!(matches!(app.mode(), Mode::Normal));
    assert_eq!(app.message, "moved to inbox:3");
    assert_eq!(
        storage.read("inbox.txt").unwrap().unwrap(),
        "An idea\nAnother idea\n(A) Call Bob @phone due:2026-11-28\n"
    );
    assert!(!todo(&storage).contains("Call Bob"));

    // A person can leave the question without a move.
    let before = storage.clone();
    app.ask_move();
    app.cancel();
    assert!(matches!(app.mode(), Mode::Normal));
    assert_eq!(storage, before);

    // The list that the task is in is not a place to move it to.
    app.ask_move();
    app.move_to_list(&mut storage, ListKind::Todo).unwrap();
    assert_eq!(app.message, "the task is already in that list");
    assert_eq!(storage, before);
}

#[test]
fn archiving_moves_the_completed_tasks_to_the_archive() {
    let mut storage = storage();
    // A person completed this task in an editor, so it is still in the
    // todo list.
    let text = format!("x 2026-11-26 Paid the bill\n{}", todo(&storage));
    storage.write("todo.txt", &text).unwrap();
    let mut app = load(&storage);
    assert_eq!(app.unarchived(), 1);
    // A task that the interface completes goes to the archive at once.
    app.complete(&mut storage).unwrap();
    assert_eq!(app.unarchived(), 1);

    app.archive(&mut storage).unwrap();
    assert_eq!(app.message, "archived 1 completed tasks");
    assert_eq!(app.unarchived(), 0);
    assert_eq!(
        storage.read("done.txt").unwrap().unwrap(),
        "x 2026-11-27 Call Bob @phone due:2026-11-28 pri:A\n\
         x 2026-11-26 Paid the bill\n"
    );
    assert!(!todo(&storage).contains("Paid the bill"));

    // With nothing to archive, the files stay as they are.
    let before = storage.clone();
    app.archive(&mut storage).unwrap();
    assert_eq!(app.message, "archived 0 completed tasks");
    assert_eq!(storage, before);
}

/// Opens the input line for a question, types a text, and presses
/// Enter.
fn answer(app: &mut App, storage: &mut MemoryStorage, prompt: Prompt, text: &str) {
    app.ask(prompt);
    *app.input_mut().expect("the input line is open") = Input::new(text.to_string());
    app.submit(storage).unwrap();
}

fn todo(storage: &MemoryStorage) -> String {
    storage.read("todo.txt").unwrap().unwrap()
}

#[test]
fn adds_a_task_to_the_inbox() {
    let mut storage = storage();
    let mut app = load(&storage);
    answer(&mut app, &mut storage, Prompt::Add, "Buy grout +kitchen");
    assert_eq!(app.message, "added inbox:3");
    assert!(matches!(app.mode(), Mode::Normal));
    assert_eq!(
        storage.read("inbox.txt").unwrap().unwrap(),
        "An idea\nAnother idea\n2026-11-27 Buy grout +kitchen\n"
    );

    // An empty line adds nothing.
    answer(&mut app, &mut storage, Prompt::Add, "   ");
    assert_eq!(
        storage.read("inbox.txt").unwrap().unwrap().lines().count(),
        3
    );
}

#[test]
fn edits_the_line_of_the_selected_task() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.ask(Prompt::Edit);
    // The input line starts with the line of the file.
    assert_eq!(
        app.input_mut().unwrap().value(),
        "(A) Call Bob @phone due:2026-11-28"
    );
    app.cancel();
    answer(&mut app, &mut storage, Prompt::Edit, "(B) Call Bob at noon");
    assert_eq!(app.message, "edited todo:1");
    assert!(todo(&storage).starts_with("(B) Call Bob at noon\nOrder tiles"));
}

#[test]
fn editing_needs_a_selected_task() {
    let storage = storage();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    app.ask(Prompt::Edit);
    assert!(matches!(app.mode(), Mode::Normal));
    assert_eq!(app.message, NEEDS_TASK);
}

#[test]
fn deletes_a_task_only_after_a_yes() {
    let mut storage = storage();
    let mut app = load(&storage);
    let before = todo(&storage);
    app.ask_delete();
    assert!(matches!(app.mode(), Mode::ConfirmDelete(ListKind::Todo, 0)));
    app.cancel();
    assert_eq!(todo(&storage), before);

    app.ask_delete();
    app.confirm_delete(&mut storage).unwrap();
    assert_eq!(app.message, "deleted  Call Bob @phone due:2026-11-28");
    assert!(todo(&storage).starts_with("Order tiles"));
    assert_eq!(todo(&storage).lines().count(), 3);
}

#[test]
fn moves_a_task_in_its_file_and_from_the_inbox() {
    let mut storage = storage();
    let mut app = load(&storage);
    // The Next tab shows the first two tasks of the todo list. The
    // first row has no row above it, so it does not move up.
    let before = todo(&storage);
    app.move_task(&mut storage, -1).unwrap();
    assert_eq!(todo(&storage), before);

    app.move_task(&mut storage, 1).unwrap();
    assert_eq!(app.message, "moved to todo:2");
    assert!(todo(&storage).starts_with("Order tiles +kitchen note:202611271030\n(A) Call Bob"));
    // The selection follows the task.
    assert_eq!(app.selected(), 1);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

    // The agenda keeps its order.
    app.set_tab(Tab::Agenda);
    let before = todo(&storage);
    app.move_task(&mut storage, 1).unwrap();
    assert_eq!(todo(&storage), before);

    app.set_tab(Tab::Inbox);
    app.move_to_todo(&mut storage).unwrap();
    assert_eq!(app.message, "moved to todo:5");
    assert_eq!(
        storage.read("inbox.txt").unwrap().unwrap(),
        "Another idea\n"
    );
    assert!(todo(&storage).ends_with("\nAn idea\n"));
}

#[test]
fn the_filter_selects_rows_in_every_tab() {
    let mut storage = storage();
    let mut app = load(&storage);
    answer(&mut app, &mut storage, Prompt::Filter, "+kitchen");
    assert_eq!(app.filter(), "+kitchen");
    assert_eq!(
        texts(&app),
        vec!["todo:2  Order tiles +kitchen note:202611271030"]
    );
    // The filter stays in another tab.
    app.set_tab(Tab::Projects);
    assert_eq!(texts(&app), vec!["+kitchen  2 open, 1 next"]);

    // A row that is not a task matches by the words of its line.
    answer(&mut app, &mut storage, Prompt::Filter, "GROUT");
    app.set_tab(Tab::Notes);
    assert_eq!(texts(&app), vec!["grout  Grout"]);

    // Without the filter, the tab shows its folder again.
    assert!(app.clear_filter());
    assert_eq!(
        texts(&app),
        vec!["202611271030  Tile choices", "grout  Grout"]
    );
    assert!(!app.clear_filter());
}

#[test]
fn esc_goes_back_one_level_and_never_quits() {
    let mut storage = MemoryStorage::with_files(&[
        ("todo.txt", "Call Bob\n"),
        ("notes/projects/plan.md", "# Plan\n\nTiles and grout.\n"),
        ("notes/idea.md", "# Idea\n"),
    ]);
    let mut app = load(&storage);
    // The interface is in a folder of the Notes tab, with a filter, and
    // with the focus on the preview of a note.
    app.set_tab(Tab::Notes);
    assert_eq!(app.rows()[0].text, "projects/  (1)");
    app.open_selected();
    assert_eq!(app.folder(), "notes/projects");
    answer(&mut app, &mut storage, Prompt::Filter, "plan");
    app.set_focus(Focus::Preview);
    assert_eq!(app.focus(), Focus::Preview);

    // Each Esc goes back one level: the filter, the focus, the folder.
    assert!(app.back());
    assert_eq!(app.filter(), "");
    assert_eq!(app.focus(), Focus::Preview);
    assert!(app.back());
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.folder(), "notes/projects");
    assert!(app.back());
    assert_eq!(app.folder(), "notes");
    // The folder above selects the folder that the tab came from.
    assert_eq!(app.rows()[app.selected()].text, "projects/  (1)");
    // With nothing left, Esc does nothing, and it does not quit.
    assert!(!app.back());
    assert!(!app.quit);

    // In another tab, the first Esc already has nothing to do.
    app.set_tab(Tab::Next);
    assert!(!app.back());
    assert!(!app.quit);
}

/// A storage where no note can be read.
struct NoNotes(MemoryStorage);

impl Storage for NoNotes {
    fn list(&self, dir: &str) -> cairn_core::Result<Vec<cairn_core::storage::DirEntry>> {
        self.0.list(dir)
    }

    fn read(&self, path: &str) -> cairn_core::Result<Option<String>> {
        if path.ends_with(".md") {
            return Err(cairn_core::Error::Storage(format!("cannot read {path}")));
        }
        self.0.read(path)
    }

    fn write(&mut self, path: &str, contents: &str) -> cairn_core::Result<()> {
        self.0.write(path, contents)
    }

    fn remove(&mut self, path: &str) -> cairn_core::Result<()> {
        self.0.remove(path)
    }

    fn create_dir(&mut self, dir: &str) -> cairn_core::Result<bool> {
        self.0.create_dir(dir)
    }
}

#[test]
fn a_reload_that_fails_keeps_the_lists_and_the_rows() {
    let mut app = app();
    let before = texts(&app).join("\n");
    let mut changed = storage();
    changed.write("todo.txt", "Task from a phone\n").unwrap();
    let broken = NoNotes(changed);

    assert!(app.reload(&broken).is_err());
    assert_eq!(texts(&app).join("\n"), before);
    assert!(app.reload_changed(&broken, true, true).is_err());
    assert_eq!(texts(&app).join("\n"), before);

    // The rows still belong to the lists in memory. The write check
    // then stops an action on them.
    let mut storage = broken.0;
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, CHANGED_ON_DISK);
    assert_eq!(todo(&storage), "Task from a phone\n");
}

#[test]
fn a_reload_keeps_the_selected_task_when_lines_move() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.move_by(1);
    assert_eq!(
        app.current().unwrap().text,
        "todo:2  Order tiles +kitchen note:202611271030"
    );

    // Another program adds a task above the selected task. The task is
    // one line down, and the selection goes with it.
    let before = todo(&storage);
    storage
        .write("todo.txt", &format!("Task from a phone\n{before}"))
        .unwrap();
    app.reload_changed(&storage, true, false).unwrap();
    assert_eq!(
        app.current().unwrap().text,
        "todo:3  Order tiles +kitchen note:202611271030"
    );
    // The key for a task acts on that task, and not on the task that
    // now has the old position.
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:3");

    // If another program removes the selected task, no task takes its
    // place. A key for a task does nothing until the person selects a
    // row again.
    storage.write("todo.txt", "Only task\n").unwrap();
    app.reload(&storage).unwrap();
    assert_eq!(app.message, SELECTION_LOST);
    assert_eq!(app.current(), None);
    let before = todo(&storage);
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, NEEDS_TASK);
    assert_eq!(todo(&storage), before);
    // A move of the selection, also by no row, selects a row again.
    app.move_by(0);
    assert_eq!(app.current().unwrap().text, "todo:1  Only task");
}

#[test]
fn a_reload_keeps_the_selected_task_of_the_details_pane() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.set_tab(Tab::Projects);
    app.enter();
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

    // Another program adds a task of the project above the selected
    // task. The selection stays on the task, one line down.
    let before = todo(&storage);
    storage
        .write("todo.txt", &format!("Measure the wall +kitchen\n{before}"))
        .unwrap();
    app.reload_changed(&storage, true, false).unwrap();
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
    assert_eq!(app.message, RELOADED_AFTER_CHANGE);
}

#[test]
fn a_reload_keeps_the_selected_note_by_its_path() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    app.select(1);
    assert_eq!(app.current().unwrap().text, "grout  Grout");

    // A new note comes before the selected note in the index, so the
    // position of the selected note changes.
    storage.write("notes/aaa.md", "# Aaa\n").unwrap();
    app.reload_changed(&storage, false, true).unwrap();
    assert_eq!(app.current().unwrap().text, "grout  Grout");
    assert_eq!(app.current_note_path().as_deref(), Some("notes/grout.md"));
}

#[test]
fn a_change_from_another_program_stops_the_write() {
    let mut storage = storage();
    let mut app = load(&storage);
    storage.write("todo.txt", "Task from a phone\n").unwrap();
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, CHANGED_ON_DISK);
    assert_eq!(todo(&storage), "Task from a phone\n");
    assert_eq!(texts(&app), vec!["todo:1  Task from a phone"]);

    // The selected task is gone, so a second key does nothing. After
    // the person selects the task on the screen, the key works on the
    // lists as they are now.
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, NEEDS_TASK);
    assert_eq!(todo(&storage), "Task from a phone\n");
    app.select(0);
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:1");
    assert_eq!(todo(&storage), "");
    assert_eq!(
        storage.read("done.txt").unwrap().unwrap(),
        "x 2026-11-27 Task from a phone\n"
    );
}

#[test]
fn the_review_tab_shows_each_group_below_its_title() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.set_tab(Tab::Review);
    assert_eq!(
        texts(&app),
        vec![
            "Inbox: 2",
            "  inbox:1  An idea",
            "  inbox:2  Another idea",
            "Completed, not archived: 0",
            "Overdue: 1",
            "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
            "Due in the next 7 days: 1",
            "  todo:1  (A) Call Bob @phone due:2026-11-28",
            "@waiting: 1",
            "  todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
            "@someday: 0",
            "t: 1",
            "  todo:4  Renew passport +travel t:2026-12-15",
            "Projects with no next action: 1",
            "  +travel",
            "Done in the last 7 days: 0",
        ]
    );

    // A title is not a task, and it has no details.
    assert_eq!(app.current_task(), None);
    assert!(app.detail().is_empty());
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, NEEDS_TASK);

    // The tasks of the inbox are rows of tasks, so `m` can process
    // them in the review.
    app.select(1);
    assert_eq!(app.current_task(), Some((ListKind::Inbox, 0)));

    // The actions work on a task of the review. A completed task moves
    // to the archive, so it is in the group of the last week and not in
    // the group to archive.
    app.select(5);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:3");
    let rows = texts(&app);
    assert_eq!(rows[3], "Completed, not archived: 0");
    assert_eq!(rows[4], "Overdue: 0");
    assert_eq!(rows[rows.len() - 2], "Done in the last 7 days: 1");
    assert!(
        rows[rows.len() - 1].starts_with("  done:1  x 2026-11-27 Quote"),
        "{rows:?}"
    );

    // The titles stay when a filter is set. The passport task is one
    // line up, because the completed task left the todo list.
    answer(&mut app, &mut storage, Prompt::Filter, "passport");
    let rows = texts(&app);
    assert!(rows.contains(&"Overdue: 0"), "{rows:?}");
    assert!(rows.contains(&"  todo:3  Renew passport +travel t:2026-12-15"));
    assert!(!rows.iter().any(|row| row.contains("Call Bob")), "{rows:?}");
}

#[test]
fn a_change_on_disk_shows_after_a_reload_from_the_watcher() {
    let mut storage = storage();
    let mut app = load(&storage);
    // A reload without a change says nothing.
    app.reload_changed(&storage, true, false).unwrap();
    assert_eq!(app.message, "");

    storage.write("todo.txt", "Task from a phone\n").unwrap();
    app.reload_changed(&storage, true, false).unwrap();
    assert_eq!(texts(&app), vec!["todo:1  Task from a phone"]);
    // The selected task is gone, and the message says so.
    assert_eq!(app.message, SELECTION_LOST);

    storage.write("notes/new.md", "# A new note\n").unwrap();
    app.set_tab(Tab::Notes);
    assert_eq!(app.rows().len(), 2);
    app.reload_changed(&storage, false, true).unwrap();
    assert_eq!(app.rows().len(), 3);
}

fn filed_notes() -> MemoryStorage {
    MemoryStorage::with_files(&[
        (
            "todo.txt",
            "Call Bob due:2026-11-27\nPay rent due:2026-12-01\n",
        ),
        (
            "pomodoro.txt",
            "2026-11-27 09:00 25m Call Bob\n2026-11-27 09:25 5m phase:short-break\n",
        ),
        ("journal/2026-11-27.md", "# Friday\n\nA good day.\n"),
        ("notes/202611271030-tiles.md", "# Tiles\n"),
        ("notes/projects/kitchen/grout.md", "# Grout\n"),
        ("notes/projects/plan.md", "# Plan\n"),
    ])
}

#[test]
fn the_notes_tab_walks_through_the_folders() {
    let storage = filed_notes();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    assert!(app.browser());
    // The tab opens in the folder of the notes. That folder is the top
    // of the tab, so it has no folder above it.
    assert_eq!(app.folder, "notes");
    assert_eq!(texts(&app), vec!["projects/  (2)", "202611271030  Tiles"]);
    assert!(app.parent_rows().is_empty());
    assert_eq!(app.parent_selected(), None);
    assert!(!app.has_folder_above());
    assert!(!app.can_go_up());
    app.go_up();
    assert_eq!(app.folder, "notes");

    // The details of a folder show its contents.
    assert_eq!(
        app.detail(),
        vec!["notes/projects/", "", "kitchen/  (1)", "plan  Plan"]
    );
    app.open_selected();
    assert_eq!(app.folder, "notes/projects");
    assert_eq!(texts(&app), vec!["kitchen/  (1)", "plan  Plan"]);
    // The first column shows the folder above, with this folder
    // selected.
    let above: Vec<String> = app
        .parent_rows()
        .iter()
        .map(|row| row.text.clone())
        .collect();
    assert_eq!(above, vec!["projects/  (2)", "202611271030  Tiles"]);
    assert_eq!(app.parent_selected(), Some(0));
    assert!(app.has_folder_above());

    // A note does not open as a folder.
    app.move_by(1);
    app.open_selected();
    assert_eq!(app.folder, "notes/projects");
    app.move_by(-1);
    app.open_selected();
    assert_eq!(app.folder, "notes/projects/kitchen");

    // The way up selects the folder that it comes from, and stops at
    // the top.
    app.go_up();
    assert_eq!(app.folder, "notes/projects");
    assert_eq!(app.selected(), 0);
    app.go_up();
    assert_eq!(app.folder, "notes");
    assert_eq!(app.selected(), 0);
    app.go_up();
    assert_eq!(app.folder, "notes");
}

#[test]
fn the_journal_folder_has_no_folder_above_and_leads_back_to_the_notes() {
    let storage = filed_notes();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    // A link to a journal note opens the folder of the journal.
    app.show_in_notes("journal".to_string(), &RowKind::Note(0));
    assert_eq!(app.folder, "journal");
    assert_eq!(app.rows().len(), 1);
    // The journal is beside the notes, and not below them. The tab
    // shows no folder above it, and the way up goes to the notes.
    assert!(app.parent_rows().is_empty());
    assert!(!app.has_folder_above());
    assert!(app.can_go_up());
    app.go_up();
    assert_eq!(app.folder, "notes");
    assert_eq!(texts(&app), vec!["projects/  (2)", "202611271030  Tiles"]);
}

#[test]
fn a_folder_that_is_gone_shows_the_folder_above_it() {
    let mut storage = filed_notes();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    app.open_selected();
    app.open_selected();
    assert_eq!(app.folder, "notes/projects/kitchen");
    storage.remove("notes/projects/kitchen/grout.md").unwrap();
    app.reload_changed(&storage, false, true).unwrap();
    assert_eq!(app.folder, "notes/projects");
    assert_eq!(texts(&app), vec!["plan  Plan"]);
}

#[test]
fn the_ganzhi_calendar_moves_by_ganzhi_months_and_years() {
    let mut app = app();
    app.set_tab(Tab::Agenda);
    app.set_ganzhi(true);
    app.set_view(AgendaView::Month);
    assert_eq!(app.grid_day(), Some(today()));
    assert_eq!(
        app.detail()[0],
        "Friday 27 November 2026 (today) · 丙午年 己亥月 乙巳日 · 农历十月十九"
    );

    // The 10th 干支 month starts on 2026-11-07. The 27th is 20 days
    // after its first day. The next month starts on 2026-12-07, so the
    // same place in it is 2026-12-27.
    app.move_period(1);
    assert_eq!(app.grid_day(), Some(Date::new(2026, 12, 27).unwrap()));
    app.move_period(-1);
    assert_eq!(app.grid_day(), Some(today()));

    // A step in the year view moves to the same month and the same
    // place in the next 干支 year.
    app.set_view(AgendaView::Year);
    app.move_period(1);
    assert_eq!(app.grid_day(), Some(Date::new(2027, 11, 27).unwrap()));
    assert_eq!(
        app.detail()[0],
        "Saturday 27 November 2027 (in 365 days) · 丁未年 辛亥月 庚戌日 · 农历十月三十"
    );
    // A date outside the 干支 years still moves by a Gregorian month
    // and year.
    app.select_day(Date::new(1582, 1, 15).unwrap());
    app.set_view(AgendaView::Month);
    app.move_period(1);
    assert_eq!(app.grid_day(), Some(Date::new(1582, 2, 15).unwrap()));
    app.set_view(AgendaView::Year);
    app.move_period(1);
    assert_eq!(app.grid_day(), Some(Date::new(1583, 2, 15).unwrap()));
}

#[test]
fn the_agenda_tab_has_five_views() {
    let storage = filed_notes();
    let mut app = load(&storage);
    // The views belong to the Agenda tab only.
    app.cycle_view(1);
    assert_eq!(app.agenda_view(), None);
    app.set_tab(Tab::Agenda);
    assert_eq!(app.agenda_view(), Some(AgendaView::Schedule));
    assert_eq!(app.rows().len(), 2);
    assert_eq!(app.grid_day(), None);

    // The views go round. The year and the month are grids without
    // rows, and the details pane shows the selected day.
    app.cycle_view(-1);
    assert_eq!(app.agenda_view(), Some(AgendaView::Year));
    assert_eq!(app.grid_day(), Some(today()));
    assert!(app.rows().is_empty());
    app.zoom_in();
    assert_eq!(app.agenda_view(), Some(AgendaView::Month));
    assert_eq!(
        app.detail(),
        vec![
            "Friday 27 November 2026 (today)",
            "Due: 1",
            "  todo:1  Call Bob due:2026-11-27",
            "Done: 0",
            "Journal",
            "  Friday",
            "Pomodoro: 1 work sessions, 30 minutes",
            "  2026-11-27 09:00 25m Call Bob",
            "  2026-11-27 09:25 5m phase:short-break",
        ]
    );

    // A grid marks the days that have something. A note that is not
    // the journal note of a day is not in the calendar, and the task
    // that is due in December is not in this month.
    let first = Date::new(2026, 11, 1).unwrap();
    let last = Date::new(2026, 11, 30).unwrap();
    let items = app.month_items(first, last);
    assert_eq!(items.keys().copied().collect::<Vec<Date>>(), vec![today()]);
    assert_eq!(
        items[&today()],
        vec![
            DayItem::Due(1),
            DayItem::Journal("Friday".to_string()),
            DayItem::Pomodoros(1),
        ]
    );

    app.move_day(1);
    assert_eq!(
        app.detail(),
        vec![
            "Saturday 28 November 2026 (tomorrow)",
            "Due: 0",
            "Done: 0",
            "Pomodoro: 0 work sessions, 0 minutes",
        ]
    );
    // A step is one month in the month view and one year in the year
    // view.
    app.move_day(-8);
    assert_eq!(app.grid_day(), Date::new(2026, 11, 20));
    app.move_period(1);
    assert_eq!(app.grid_day(), Date::new(2026, 12, 20));
    app.set_view(AgendaView::Year);
    assert_eq!(app.agenda_view(), Some(AgendaView::Year));
    app.move_period(-1);
    assert_eq!(app.grid_day(), Date::new(2025, 12, 20));
    app.go_today();
    assert_eq!(app.grid_day(), Some(today()));

    // From the year, the way in goes to the month and then to the day.
    app.zoom_in();
    app.zoom_in();
    assert_eq!(app.agenda_view(), Some(AgendaView::Day));
    assert_eq!(app.grid_day(), None);
    app.cycle_view(1);
    assert_eq!(app.agenda_view(), Some(AgendaView::Week));
}

#[test]
fn a_day_of_the_month_grid_has_counts_and_projects() {
    let storage = MemoryStorage::with_files(&[
        (
            "todo.txt",
            "Order tiles +kitchen due:2026-11-27\n\
             Buy paint +garden +kitchen due:2026-11-27\n\
             Call Bob due:2026-11-27\n\
             Pay rent due:2026-11-28\n\
             x 2026-11-27 Send invoice +work\n",
        ),
        (
            "pomodoro.txt",
            "2026-11-27 09:00 25m Order tiles\n\
             2026-11-27 09:25 5m phase:short-break\n\
             2026-11-27 09:30 25m Order tiles\n\
             2026-11-28 10:00 5m phase:short-break\n",
        ),
    ]);
    let app = load(&storage);
    let first = Date::new(2026, 11, 1).unwrap();
    let last = Date::new(2026, 11, 30).unwrap();
    let items = app.month_items(first, last);
    // A project shows once, on its own line. The day has the projects
    // of the tasks that are due and of the tasks that were completed. A
    // break is not a pomodoro.
    assert_eq!(
        items[&today()],
        vec![
            DayItem::Due(3),
            DayItem::Done(1),
            DayItem::Project("garden".to_string()),
            DayItem::Project("kitchen".to_string()),
            DayItem::Project("work".to_string()),
            DayItem::Pomodoros(2),
        ]
    );
    // The text of each line.
    let texts: Vec<String> = items[&today()].iter().map(ToString::to_string).collect();
    assert_eq!(
        texts,
        [
            "3 tasks",
            "1 done",
            "+garden",
            "+kitchen",
            "+work",
            "2 pomodoros"
        ]
    );
    // A day without a project and without a work session has only its
    // number of tasks.
    let tomorrow = Date::new(2026, 11, 28).unwrap();
    assert_eq!(items[&tomorrow], vec![DayItem::Due(1)]);
}

#[test]
fn the_day_view_and_the_week_view_have_tasks_that_the_keys_work_on() {
    let mut storage = filed_notes();
    let mut app = load(&storage);
    app.set_tab(Tab::Agenda);
    app.set_view(AgendaView::Day);
    assert_eq!(
        texts(&app),
        vec![
            "Friday 27 November 2026 (today)",
            "Due: 1",
            "  todo:1  Call Bob due:2026-11-27",
            "Done: 0",
            "Journal",
            "  Friday",
            "Pomodoro: 1 work sessions, 30 minutes",
            "  2026-11-27 09:00 25m Call Bob",
            "  2026-11-27 09:25 5m phase:short-break",
        ]
    );
    // The view opens with the first task selected.
    assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:1");
    // The task moves from the tasks that are due to the tasks that
    // were completed on the day, and from the todo list to the archive.
    assert_eq!(app.rows()[1].text, "Due: 0");
    assert_eq!(app.rows()[2].text, "Done: 1");
    assert_eq!(
        app.rows()[3].text,
        "  done:1  x 2026-11-27 Call Bob due:2026-11-27"
    );
    // The journal note is a row, and the preview shows the note.
    app.select(5);
    let preview = app.preview().unwrap_or_default();
    assert_eq!(preview.first().map(String::as_str), Some("Friday"));
    assert_eq!(app.detail(), vec![NOTHING_RELATED]);

    // A step is one day in the day view.
    app.move_period(4);
    assert_eq!(
        texts(&app),
        vec![
            "Tuesday 1 December 2026 (in 4 days)",
            "Due: 1",
            "  todo:1  Pay rent due:2026-12-01",
            "Done: 0",
            "Pomodoro: 0 work sessions, 0 minutes",
        ]
    );
    assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));

    // The week view has each day from Monday to Sunday.
    app.set_view(AgendaView::Week);
    assert_eq!(
        texts(&app),
        vec![
            "Monday 30 November 2026 (in 3 days)",
            "Tuesday 1 December 2026 (in 4 days)",
            "  todo:1  Pay rent due:2026-12-01",
            "Wednesday 2 December 2026 (in 5 days)",
            "Thursday 3 December 2026 (in 6 days)",
            "Friday 4 December 2026 (in 7 days)",
            "Saturday 5 December 2026 (in 8 days)",
            "Sunday 6 December 2026 (in 9 days)",
        ]
    );
    assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
    // A step is one week in the week view. The task of the 27th is
    // completed, so the day has the completed task, its journal note,
    // and its sessions.
    app.move_period(-1);
    let rows = texts(&app);
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0], "Monday 23 November 2026 (4 days ago)");
    assert_eq!(
        rows[4..8],
        [
            "Friday 27 November 2026 (today)",
            "  done:1  x 2026-11-27 Call Bob due:2026-11-27",
            "  # Friday",
            "  1 work sessions, 30 minutes",
        ]
    );
}

#[test]
fn the_details_pane_has_rows_that_the_keys_work_on() {
    let mut storage = storage();
    let mut app = load(&storage);
    // The details of a task without a project and a note have no row
    // to select, so the pane does not take the focus.
    app.enter();
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.message, "the details have nothing to select");

    // The details of a project have its tasks and its notes. The
    // selection starts on the first task and steps over the titles.
    app.set_tab(Tab::Projects);
    assert_eq!(app.current_task(), None);
    app.enter();
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(app.detail_selected(), 2);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));
    app.move_by(-1);
    assert_eq!(app.detail_selected(), 2);
    app.move_by(1);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 2)));
    // A task does not move in the details pane.
    app.move_task(&mut storage, -1).unwrap();
    assert!(app.message.contains("Inbox tab"), "{}", app.message);

    // The keys for a task work on the selected row of the pane. After
    // the task is gone from the pane, the selection is on the row
    // above it.
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:3");
    assert!(
        storage
            .read("done.txt")
            .unwrap()
            .unwrap()
            .contains("x 2026-11-27 Quote from Ann +kitchen")
    );
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 1)));

    // The last row is the note of the project. Enter goes to the note
    // in the Notes tab.
    app.select_last();
    assert_eq!(
        app.current().map(|row| row.text),
        Some("  202611271030  Tile choices".to_string())
    );
    app.enter();
    assert_eq!(app.tab(), Tab::Notes);
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.folder(), "notes");
    assert_eq!(
        app.current().map(|row| row.text),
        Some("202611271030  Tile choices".to_string())
    );

    // From a note, the next pane is its preview. The preview has no
    // rows, and the keys scroll it.
    app.enter();
    assert_eq!(app.focus(), Focus::Preview);
    assert_eq!(app.current(), None);
    app.move_by(2);
    assert_eq!(app.preview_scroll(), 2);
    // The pane after the preview has the things that belong to the
    // note, such as the notes that it links to. Enter follows a link.
    app.enter();
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("  Grout".to_string())
    );
    app.enter();
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("grout  Grout".to_string())
    );

    // The details of a task have its project, and Enter goes to it.
    app.set_tab(Tab::Next);
    app.select(1);
    app.cycle_focus(1);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("project   +kitchen".to_string())
    );
    app.enter();
    assert_eq!(app.tab(), Tab::Projects);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("+kitchen  1 open, 1 next".to_string())
    );
}

#[test]
fn the_day_next_to_a_grid_has_tasks_that_the_keys_work_on() {
    let mut storage = filed_notes();
    let mut app = load(&storage);
    app.set_tab(Tab::Agenda);
    app.set_view(AgendaView::Month);
    // A grid has no rows, so the list has no task.
    assert_eq!(app.current_task(), None);
    app.cycle_focus(1);
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(app.current_task(), Some((ListKind::Todo, 0)));
    app.complete(&mut storage).unwrap();
    assert_eq!(app.message, "completed todo:1");
    // The completed task is a row of the day too, from the archive.
    assert_eq!(app.focus(), Focus::Detail);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("  done:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
    );
    // Another day gives the focus back to the grid.
    app.move_day(1);
    assert_eq!(app.focus(), Focus::List);
}

#[test]
fn the_texts_of_the_tasks_start_in_one_column() {
    let lines: String = (1..=10).map(|number| format!("Task {number}\n")).collect();
    let storage = MemoryStorage::with_files(&[("todo.txt", lines.as_str())]);
    let app = load(&storage);
    let rows = texts(&app);
    assert_eq!(rows[0], "todo:1   Task 1");
    assert_eq!(rows[8], "todo:9   Task 9");
    assert_eq!(rows[9], "todo:10  Task 10");
}

#[test]
fn a_note_that_is_linked_in_two_ways_shows_once() {
    let storage = MemoryStorage::with_files(&[
        (
            "notes/202611271030-habits.md",
            "---\nid: \"202611271030\"\ntitle: Atomic Habits\naliases: [habits]\n---\n",
        ),
        (
            "notes/reading.md",
            "# Reading\n\n[[Atomic Habits]], [[202611271030]], and [[habits]].\n\
             Also [[Nonexistent note]].\n",
        ),
    ]);
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    // The second note links to the first one by its title, its id, and
    // an alias. The count is the number of rows.
    app.move_by(1);
    assert_eq!(
        app.detail(),
        vec![
            "Links to (2)",
            "  Atomic Habits",
            "  Nonexistent note (no such note)",
        ]
    );
    // The first note has one note that links to it.
    app.move_by(-1);
    assert_eq!(app.detail(), vec!["Linked from (1)", "  Reading"]);
}

#[test]
fn the_focus_goes_round_the_panes_of_a_note() {
    let storage = storage();
    let mut app = load(&storage);
    // A task has no preview. Its details take the focus if they have a
    // row to select.
    app.select(1);
    app.cycle_focus(1);
    assert_eq!(app.focus(), Focus::Detail);
    app.cycle_focus(1);
    assert_eq!(app.focus(), Focus::List);
    app.set_focus(Focus::Preview);
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.message, "only a note has a preview");

    // A note has a preview and the things that belong to it.
    app.set_tab(Tab::Notes);
    // The round of the panes has the list, the preview, and the things
    // that belong to the note. The top folder of the tab has no folder
    // above it, so the round has no first column.
    assert_eq!(
        app.panes(),
        vec![Focus::List, Focus::Preview, Focus::Detail]
    );
    for focus in [Focus::Preview, Focus::Detail, Focus::List, Focus::Preview] {
        app.cycle_focus(1);
        assert_eq!(app.focus(), focus);
    }
    // The round goes the other way too.
    app.cycle_focus(-1);
    assert_eq!(app.focus(), Focus::List);
    app.cycle_focus(-1);
    assert_eq!(app.focus(), Focus::Detail);
    app.cycle_focus(2);
    assert_eq!(app.focus(), Focus::Preview);
    // Another note starts at the top of its preview.
    app.move_by(3);
    assert_eq!(app.preview_scroll(), 3);
    app.set_focus(Focus::List);
    app.move_by(1);
    assert_eq!(app.preview_scroll(), 0);
    // A tab without a note gives the focus back to the list.
    app.set_focus(Focus::Preview);
    app.set_tab(Tab::Next);
    assert_eq!(app.focus(), Focus::List);
}

#[test]
fn the_folder_above_takes_the_focus_and_opens_its_rows() {
    let storage = filed_notes();
    let mut app = load(&storage);
    let current = |app: &App| app.current().map(|row| row.text);
    app.set_tab(Tab::Notes);
    // The top folder of the tab has no folder above it, so the first
    // column does not take the focus.
    app.set_focus(Focus::Parent);
    assert_eq!(app.focus(), Focus::List);
    assert!(!app.panes().contains(&Focus::Parent));

    // In notes/projects/, the first column shows notes/, and it starts
    // on the folder that the list shows.
    app.open_selected();
    assert_eq!(app.folder(), "notes/projects");
    app.set_focus(Focus::Parent);
    assert_eq!(app.focus(), Focus::Parent);
    assert_eq!(app.parent_cursor(), 0);
    assert_eq!(current(&app), Some("projects/  (2)".to_string()));
    // The keys move the selection in the first column.
    app.move_by(1);
    assert_eq!(current(&app), Some("202611271030  Tiles".to_string()));

    // A note in the first column opens in the folder above, as the
    // selected note. The list has the focus again.
    app.enter();
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.folder(), "notes");
    assert_eq!(current(&app), Some("202611271030  Tiles".to_string()));

    // Enter on a folder of the first column opens that folder.
    app.select(0);
    app.open_selected();
    app.open_selected();
    assert_eq!(app.folder(), "notes/projects/kitchen");
    app.set_focus(Focus::Parent);
    app.move_by(1);
    assert_eq!(current(&app), Some("plan  Plan".to_string()));
    app.move_by(-1);
    assert_eq!(current(&app), Some("kitchen/  (1)".to_string()));
    app.enter();
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.folder(), "notes/projects/kitchen");
    assert_eq!(texts(&app), vec!["grout  Grout"]);
}

#[test]
fn a_completed_task_opens_again() {
    let mut storage = filed_notes();
    let mut app = load(&storage);
    // An open task does not open again.
    let before = todo(&storage);
    app.reopen(&mut storage).unwrap();
    assert_eq!(app.message, "the task is not completed");
    assert_eq!(todo(&storage), before);

    // The day view shows the completed task of the day, so it is the
    // place to open the task again.
    app.complete(&mut storage).unwrap();
    app.set_tab(Tab::Agenda);
    app.set_view(AgendaView::Day);
    assert_eq!(
        app.current().map(|row| row.text),
        Some("  done:1  x 2026-11-27 Call Bob due:2026-11-27".to_string())
    );
    // The reopened task leaves the archive for the end of the todo
    // list.
    app.reopen(&mut storage).unwrap();
    assert_eq!(app.message, "reopened todo:2");
    assert_eq!(
        todo(&storage),
        "Pay rent due:2026-12-01\nCall Bob due:2026-11-27\n"
    );
    assert_eq!(storage.read("done.txt").unwrap().unwrap(), "");
    assert_eq!(app.rows()[1].text, "Due: 1");
    assert_eq!(app.rows()[3].text, "Done: 0");

    // A row that is not a task has no task to open.
    app.set_tab(Tab::Notes);
    app.reopen(&mut storage).unwrap();
    assert_eq!(app.message, NEEDS_TASK);
}

#[test]
fn a_drag_moves_a_task_to_another_row_of_its_list() {
    let lines = "one\ntwo\nthree\nfour\n";
    let mut storage = MemoryStorage::with_files(&[("todo.txt", lines)]);
    let mut app = load(&storage);
    // The button goes down on the first task and up on the third one.
    app.start_row_drag(0);
    assert_eq!(app.row_drag(), Some((0, 0)));
    app.drag_row_to(1);
    app.drag_row_to(2);
    assert_eq!(app.row_drag(), Some((0, 2)));
    let (from, to) = app.end_row_drag().unwrap();
    assert_eq!(app.row_drag(), None);
    app.move_row(&mut storage, from, to).unwrap();
    assert_eq!(todo(&storage), "two\nthree\none\nfour\n");
    assert_eq!(app.message, "moved to todo:3");
    // The selection follows the task.
    assert_eq!(app.selected(), 2);

    // A drag upward works the same way.
    app.start_row_drag(3);
    app.drag_row_to(0);
    let (from, to) = app.end_row_drag().unwrap();
    app.move_row(&mut storage, from, to).unwrap();
    assert_eq!(todo(&storage), "four\ntwo\nthree\none\n");

    // A press and a release on one row is a click, and it moves
    // nothing.
    app.start_row_drag(1);
    assert_eq!(app.end_row_drag(), None);
    assert_eq!(todo(&storage), "four\ntwo\nthree\none\n");

    // A tab that is not in the order of the file starts no drag.
    app.set_tab(Tab::Review);
    app.start_row_drag(1);
    assert_eq!(app.row_drag(), None);
    app.set_tab(Tab::Agenda);
    app.start_row_drag(0);
    assert_eq!(app.row_drag(), None);
}

#[test]
fn the_timer_gets_the_body_of_the_selected_task() {
    let mut app = app();
    let body = |app: &App| app.current_task_line().map(|task| task.body().to_string());
    assert_eq!(
        body(&app).as_deref(),
        Some("Call Bob @phone due:2026-11-28")
    );
    app.set_tab(Tab::Projects);
    assert_eq!(body(&app), None);
}

#[test]
fn the_details_show_the_parts_of_a_task() {
    let mut app = app();
    assert_eq!(
        app.detail(),
        vec![
            "Call Bob @phone due:2026-11-28",
            "",
            "list      todo:1",
            "priority  A",
            "contexts  @phone",
            "due       2026-11-28 (tomorrow)",
            "tags      due:2026-11-28",
        ]
    );
    app.move_by(1);
    let detail = app.detail();
    assert!(
        detail.contains(&"project   +kitchen".to_string()),
        "{detail:?}"
    );
    assert!(
        detail.contains(&"note      202611271030  Tile choices".to_string()),
        "{detail:?}"
    );
}

#[test]
fn the_details_show_a_project_and_a_note() {
    let mut app = app();
    app.set_tab(Tab::Projects);
    assert_eq!(
        app.detail(),
        vec![
            "+kitchen",
            "",
            "todo:2  Order tiles +kitchen note:202611271030",
            "todo:3  Quote from Ann +kitchen @waiting due:2026-11-20",
            "",
            // The note has the tag of the project, and a task of the
            // project refers to it. It shows once.
            "Notes (1)",
            "  202611271030  Tile choices",
        ]
    );
    // A project without a note has no list of notes.
    app.move_by(1);
    assert_eq!(
        app.detail(),
        vec!["+travel", "", "todo:4  Renew passport +travel t:2026-12-15",]
    );
    app.set_tab(Tab::Notes);
    // A note has a preview to read, and below it the things that
    // belong to the note.
    assert_eq!(
        app.preview(),
        Some(
            [
                "Tile choices",
                "type  permanent",
                "#kitchen",
                "",
                "White or grey.",
                "See [[Grout]] and [[missing]].",
            ]
            .map(str::to_string)
            .to_vec()
        )
    );
    assert_eq!(
        app.detail(),
        vec![
            "Links to (2)",
            "  Grout",
            "  missing (no such note)",
            "Linked from (1)",
            "  Grout",
            "Projects (1)",
            "  +kitchen",
            "Tasks (1)",
            "  todo:2  Order tiles +kitchen note:202611271030",
        ]
    );
    // The other note has only links. Only a note has a preview.
    app.move_by(1);
    assert_eq!(
        app.detail(),
        vec![
            "Links to (1)",
            "  Tile choices",
            "Linked from (1)",
            "  Tile choices"
        ]
    );
    app.set_tab(Tab::Next);
    assert_eq!(app.preview(), None);
}

#[test]
fn a_narrow_screen_has_only_the_list_as_a_pane() {
    let storage = MemoryStorage::with_files(&[("todo.txt", "Call Bob +work\n")]);
    let mut app = load(&storage);
    // The task has a project, so a wide screen has the details too.
    assert_eq!(app.panes(), vec![Focus::List, Focus::Detail]);
    app.cycle_focus(1);
    assert_eq!(app.focus(), Focus::Detail);

    // The details pane goes away, and the focus goes back to the list.
    app.set_narrow(true);
    assert_eq!(app.focus(), Focus::List);
    assert_eq!(app.panes(), vec![Focus::List]);
    assert_eq!(app.side_pane(1), None);
    app.cycle_focus(1);
    assert_eq!(app.focus(), Focus::List);

    app.set_narrow(false);
    assert_eq!(app.side_pane(1), Some(Focus::Detail));
}

#[test]
fn an_empty_list_has_no_selection() {
    let mut app = load(&MemoryStorage::new());
    assert!(app.rows().is_empty());
    assert_eq!(app.current(), None);
    app.move_by(3);
    assert_eq!(app.selected(), 0);
    assert_eq!(app.detail(), vec!["Nothing here."]);
}

#[test]
fn names_a_day_from_today() {
    let days = [0, 1, -1, 8, -3].map(relative_day);
    assert_eq!(
        days,
        ["today", "tomorrow", "yesterday", "in 8 days", "3 days ago"]
    );
}

#[test]
fn creates_a_note_and_a_note_from_a_template_in_the_current_folder() {
    let mut storage = MemoryStorage::with_files(&[
        ("notes/projects/tiles.md", "# Tiles\n"),
        (
            "notes/templates/meeting.md",
            "---\nid: \"{{id}}\"\ntitle: \"{{title}}\"\ntype: meeting\n---\n\n# {{title}} ({{date}})\n",
        ),
        ("notes/templates/work/standup.md", "## Notes\n\n{{title}}\n"),
    ]);
    let mut app = load(&storage);

    // Outside the Notes tab, a new note goes into `notes/`.
    app.ask(Prompt::NewNote);
    *app.input_mut().unwrap() = Input::new("Quick idea".to_string());
    let path = app.submit_at(&mut storage, at(10, 30)).unwrap();
    assert_eq!(path.as_deref(), Some("notes/202611271030-quick-idea.md"));
    assert!(storage.exists("notes/202611271030-quick-idea.md").unwrap());

    // Inside a subfolder of the Notes tab, a note from a template goes
    // into that subfolder.
    app.set_tab(Tab::Notes);
    app.open_selected();
    assert_eq!(app.folder(), "notes/projects");
    app.open_template_picker(&storage).unwrap();
    assert!(matches!(
        app.mode(),
        Mode::PickTemplate { templates, selected: 0 }
            if templates == &["meeting", "work/standup"]
    ));
    app.move_template(1);
    app.choose_template();
    assert_eq!(
        app.prompt_label(Prompt::NewNoteFromTemplate),
        "new note (work/standup)"
    );
    *app.input_mut().unwrap() = Input::new("Daily sync".to_string());
    let path = app.submit_at(&mut storage, at(10, 31)).unwrap();
    assert_eq!(
        path.as_deref(),
        Some("notes/projects/202611271031-daily-sync.md")
    );
    assert_eq!(
        storage
            .read("notes/projects/202611271031-daily-sync.md")
            .unwrap()
            .as_deref(),
        Some("---\nid: '202611271031'\ntitle: Daily sync\n---\n\n## Notes\n\nDaily sync\n")
    );
}

#[test]
fn a_new_folder_shows_in_the_notes_tab_before_it_has_a_note() {
    let mut storage = storage();
    let mut app = load(&storage);
    app.set_tab(Tab::Notes);
    app.ask(Prompt::NewFolder);
    assert_eq!(app.prompt_label(Prompt::NewFolder), "new folder in notes/");
    *app.input_mut().unwrap() = Input::new("projects/kitchen".to_string());
    // A folder has nothing to open in the editor.
    assert_eq!(app.submit_at(&mut storage, at(10, 30)).unwrap(), None);
    assert!(
        storage
            .list("notes/projects")
            .unwrap()
            .iter()
            .any(|entry| entry.is_dir && entry.name == "kitchen")
    );
    // The tab opens the new folder, though it has no note to show.
    assert_eq!(app.folder(), "notes/projects/kitchen");
    assert_eq!(app.message, "created notes/projects/kitchen");
    assert!(texts(&app).is_empty());

    // Another start of the interface finds the empty folder on disk.
    let mut fresh = load(&storage);
    fresh.set_tab(Tab::Notes);
    assert!(
        texts(&fresh).contains(&"projects/  (0)"),
        "{:?}",
        texts(&fresh)
    );

    // The same folder again is an error, and changes nothing.
    let before = storage.clone();
    fresh.ask(Prompt::NewFolder);
    *fresh.input_mut().unwrap() = Input::new("projects".to_string());
    assert!(fresh.submit_at(&mut storage, at(10, 31)).is_err());
    assert_eq!(storage, before);
}

#[test]
fn opening_the_template_picker_without_templates_shows_a_message() {
    let storage = MemoryStorage::new();
    let mut app = load(&storage);
    app.open_template_picker(&storage).unwrap();
    assert!(matches!(app.mode(), Mode::Normal));
    assert_eq!(app.message, "no templates in notes/templates/");
}

#[test]
fn creates_a_template_through_the_new_template_prompt() {
    let mut storage = MemoryStorage::new();
    let mut app = load(&storage);
    app.ask(Prompt::NewTemplate);
    *app.input_mut().unwrap() = Input::new("work/meeting".to_string());
    let path = app.submit_at(&mut storage, at(10, 30)).unwrap();
    assert_eq!(path.as_deref(), Some("notes/templates/work/meeting.md"));
    assert_eq!(
        storage
            .read("notes/templates/work/meeting.md")
            .unwrap()
            .as_deref(),
        Some("---\nid: \"{{id}}\"\ntitle: {{yaml title}}\n---\n\n# {{title}}\n")
    );
}

#[test]
fn the_new_template_prompt_opens_a_template_that_exists() {
    let mut storage = MemoryStorage::with_files(&[("notes/templates/meeting.md", "# {{title}}\n")]);
    let mut app = load(&storage);
    app.ask(Prompt::NewTemplate);
    *app.input_mut().unwrap() = Input::new("meeting".to_string());
    let path = app.submit_at(&mut storage, at(10, 30)).unwrap();
    assert_eq!(path.as_deref(), Some("notes/templates/meeting.md"));
    assert_eq!(app.message, "opened notes/templates/meeting.md");
    assert_eq!(
        storage
            .read("notes/templates/meeting.md")
            .unwrap()
            .as_deref(),
        Some("# {{title}}\n")
    );
}
