//! The `cairn task` commands.

use cairn_core::{
    CheckedRef, Entry, Error, Filter, ListKind, Position, Section, Show, Task, Vault,
};

use crate::app::{fail, join_words, listed_ref, print_entries, CliResult, Ctx};
use crate::cli::TaskCommand;
use crate::note::open_in_editor_at;

/// The label for an overdue task in the agenda.
const OVERDUE_LABEL: &str = "overdue";
/// The label for the next task of a repeating task after a move to done.
const NEXT_LABEL: &str = "next";
/// The lists that `cairn task list` shows without the `--list` option.
const DEFAULT_LISTS: [ListKind; 2] = [ListKind::Inbox, ListKind::Todo];

pub fn run(command: TaskCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut vault = Vault::load(&ctx.storage)?.with_rules(ctx.rules.clone());
    // The lines about a change. The command prints them after the save, so
    // that it reports only what is in the files.
    let mut report: Vec<String> = Vec::new();
    match command {
        TaskCommand::Add { list, top, text } => {
            let index = vault.add(&list, &join_words(&text), Some(ctx.today), position(top))?;
            report.extend(task_line(&vault, &list, index));
        }
        TaskCommand::List { lists, query } => {
            let mut filter = Filter::from_query(&join_words(&query));
            // A list shows every task of its file, open or completed. The
            // archive holds the completed tasks, so it shows only on
            // request.
            filter.lists = if lists.is_empty() {
                DEFAULT_LISTS.to_vec()
            } else {
                lists
            };
            filter.show = Show::All;
            print_entries(ctx.out, &vault.listed(&filter, ctx.today))?;
        }
        TaskCommand::Next { query } => {
            let filter = Filter::from_query(&join_words(&query));
            let entries: Vec<Entry<'_>> = vault
                .next_actions(ctx.today)
                .into_iter()
                .filter(|entry| filter.matches(entry, &vault.rules().tags))
                .collect();
            print_entries(ctx.out, &entries)?;
        }
        TaskCommand::Move { task, list, top } => {
            let task = vault.check(&task)?;
            // A move to done completes the task, and a move out of done
            // reopens it.
            let moved = vault.move_to(&task.list, task.index, &list, position(top), ctx.today)?;
            report.extend(task_line(&vault, &list, moved.index));
            // The next task of a repeating task is on the line that the
            // completed task left.
            let next = moved
                .next
                .and_then(|next| task_line(&vault, &task.list, next));
            report.extend(next.map(|line| format!("{NEXT_LABEL}  {line}")));
        }
        TaskCommand::Edit { task } => {
            let task = vault.check(&task)?;
            // The editor changes the file, so this command writes nothing.
            // It only checks that the line is a task, as the other commands
            // do.
            let line = vault.list(&task.list).file().get(task.index);
            if line.is_none_or(Task::is_blank) {
                return Err(Error::NoTask(task).into());
            }
            // The line number in the file starts at 1.
            return open_in_editor_at(ctx, task.list.file_name(), task.index + 1);
        }
        TaskCommand::Rm { task } => {
            let task = vault.check(&task)?;
            let removed = vault.remove(&task.list, task.index)?;
            report.push(format!("removed  {removed}"));
        }
        TaskCommand::Archive => {
            let count = vault.archive();
            report.push(format!("archived {count} completed tasks"));
        }
        TaskCommand::Agenda { days } => {
            let Some(until) = ctx.today.add_days(i64::from(days)) else {
                return fail("the number of days is too large");
            };
            for (date, entry) in vault.agenda(ctx.today, until) {
                let mark = if date < ctx.today { OVERDUE_LABEL } else { "" };
                // The column of the mark is as wide as the label, so the
                // references start in one column.
                let width = OVERDUE_LABEL.len();
                writeln!(
                    ctx.out,
                    "{date}  {mark:<width$}  {}  {}",
                    listed_ref(&entry),
                    entry.task
                )?;
            }
        }
        TaskCommand::Review => review(&vault, ctx)?,
        TaskCommand::Projects => {
            for summary in vault.project_summaries(ctx.today) {
                writeln!(ctx.out, "{summary}")?;
            }
        }
    }
    vault.save(&mut ctx.storage)?;
    for line in report {
        writeln!(ctx.out, "{line}")?;
    }
    Ok(())
}

fn position(top: bool) -> Position {
    if top {
        Position::Top
    } else {
        Position::Bottom
    }
}

/// Returns the reference and the text of one line. Returns `None` if the
/// list has no such line.
fn task_line(vault: &Vault, kind: &ListKind, index: usize) -> Option<String> {
    let task = vault.list(kind).file().get(index)?;
    Some(format!("{}  {task}", CheckedRef::of(*kind, index, task)))
}

/// Prints the lists that a weekly review goes through.
fn review(vault: &Vault, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let Some(review) = vault.review(ctx.today) else {
        return fail("the date is out of range");
    };
    for section in &review.sections {
        print_section(ctx, section)?;
    }
    writeln!(
        ctx.out,
        "Projects with no next action: {}",
        review.stalled_projects.len()
    )?;
    for name in &review.stalled_projects {
        writeln!(ctx.out, "  {name}")?;
    }
    print_section(ctx, &review.done)?;
    Ok(())
}

/// Prints the title of a section of the review with its count, and its
/// tasks below it.
fn print_section(ctx: &mut Ctx<'_>, section: &Section<'_>) -> CliResult<()> {
    writeln!(
        ctx.out,
        "{}: {}",
        section.kind.title(),
        section.entries.len()
    )?;
    for entry in &section.entries {
        writeln!(ctx.out, "  {}  {}", listed_ref(entry), entry.task)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::app::testing::{cairn, cairn_exact, file};

    #[test]
    fn a_reference_with_a_code_refuses_a_line_that_changed() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("todo.txt"), "Call Bob\n").unwrap();
        // A listing prints the code of each line in its reference.
        assert_eq!(
            cairn_exact(dir, &["task", "list"]).unwrap(),
            "todo:1:a5a  Call Bob\n"
        );

        // Another program changes the line after the listing. The command
        // with the code from the listing changes nothing.
        std::fs::write(dir.join("todo.txt"), "Call Ann\n").unwrap();
        let error = cairn(dir, &["task", "move", "todo:1:a5a", "done"]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "todo:1 changed after it was listed. Nothing is saved. List the tasks again."
        );
        assert!(cairn(dir, &["task", "rm", "todo:1:a5a"]).is_err());
        assert!(cairn(dir, &["pomo", "start", "todo:1:a5a"]).is_err());
        assert_eq!(file(dir, "todo.txt"), "Call Ann\n");

        // A reference without a code acts on the line as it is now.
        assert_eq!(
            cairn(dir, &["task", "move", "todo:1", "done"]).unwrap(),
            "done:1  x 2026-11-27 Call Ann\n"
        );
    }

    #[test]
    fn adds_to_the_inbox_and_lists() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert_eq!(
            cairn(dir, &["task", "add", "Call", "Bob", "@phone"]).unwrap(),
            "inbox:1  2026-11-27 Call Bob @phone\n"
        );
        cairn(dir, &["task", "add", "--top", "(A) Buy milk"]).unwrap();
        cairn(
            dir,
            &["task", "add", "-l", "todo", "Water plants @home +garden"],
        )
        .unwrap();
        assert_eq!(
            file(dir, "inbox.txt"),
            "(A) 2026-11-27 Buy milk\n2026-11-27 Call Bob @phone\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list"]).unwrap(),
            "inbox:1  (A) 2026-11-27 Buy milk\n\
             inbox:2  2026-11-27 Call Bob @phone\n\
             todo:1   2026-11-27 Water plants @home +garden\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "@phone"]).unwrap(),
            "inbox:2  2026-11-27 Call Bob @phone\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "-l", "todo", "+garden"]).unwrap(),
            "todo:1  2026-11-27 Water plants @home +garden\n"
        );
    }

    #[test]
    fn list_shows_the_inbox_and_the_todo_list_and_the_archive_on_request() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "Call Bob\nx 2026-11-26 Paid the bill\n",
        )
        .unwrap();
        std::fs::write(dir.join("done.txt"), "x 2026-11-20 Old task\n").unwrap();
        // A list shows its completed tasks too.
        assert_eq!(
            cairn(dir, &["task", "list"]).unwrap(),
            "todo:1  Call Bob\ntodo:2  x 2026-11-26 Paid the bill\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "-l", "done"]).unwrap(),
            "done:1  x 2026-11-20 Old task\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "-l", "todo", "-l", "done", "old"]).unwrap(),
            "done:1  x 2026-11-20 Old task\n"
        );
    }

    #[test]
    fn a_project_is_a_word_and_not_a_list() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let error = cairn(dir, &["task", "add", "-l", "kitchen", "Buy tiles"]).unwrap_err();
        assert!(error.to_string().contains("+kitchen"), "{error}");
        assert_eq!(file(dir, "todo.txt"), "");

        std::fs::write(
            dir.join("todo.txt"),
            "Buy tiles +kitchen\n\
             Quote from Ann +kitchen @waiting\n\
             Read the book +learn-rust t:2026-12-15\n\
             x 2026-11-20 Old task +finished\n",
        )
        .unwrap();
        assert_eq!(
            cairn(dir, &["task", "projects"]).unwrap(),
            "kitchen  2 open, 1 next\nlearn-rust  1 open, 0 next\n"
        );
    }

    #[test]
    fn a_move_to_done_completes_and_a_move_out_of_done_reopens() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "Call Bob\nWater plants due:2026-11-27 rec:1w\nBuy milk\n",
        )
        .unwrap();
        // The next task of a repeating task takes the line of the task.
        assert_eq!(
            cairn(dir, &["task", "move", "todo:2", "done"]).unwrap(),
            "done:1  x 2026-11-27 Water plants due:2026-11-27 rec:1w\n\
             next  todo:2  Water plants due:2026-12-04 rec:1w\n"
        );
        assert_eq!(
            cairn(dir, &["task", "move", "todo:1", "done"]).unwrap(),
            "done:2  x 2026-11-27 Call Bob\n"
        );
        assert_eq!(
            file(dir, "todo.txt"),
            "Water plants due:2026-12-04 rec:1w\nBuy milk\n"
        );
        assert_eq!(
            cairn(dir, &["task", "move", "done:2", "todo", "--top"]).unwrap(),
            "todo:1  Call Bob\n"
        );
        assert_eq!(
            file(dir, "todo.txt"),
            "Call Bob\nWater plants due:2026-12-04 rec:1w\nBuy milk\n"
        );
        assert_eq!(
            file(dir, "done.txt"),
            "x 2026-11-27 Water plants due:2026-11-27 rec:1w\n"
        );

        // Archive moves a task that a person completed on its line.
        std::fs::write(dir.join("todo.txt"), "x 2026-11-26 By hand\nBuy milk\n").unwrap();
        assert_eq!(
            cairn(dir, &["task", "archive"]).unwrap(),
            "archived 1 completed tasks\n"
        );
        assert_eq!(file(dir, "todo.txt"), "Buy milk\n");
        assert_eq!(
            file(dir, "done.txt"),
            "x 2026-11-27 Water plants due:2026-11-27 rec:1w\nx 2026-11-26 By hand\n"
        );
    }

    #[test]
    fn next_hides_waiting_someday_and_deferred_tasks() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("inbox.txt"), "An idea\n").unwrap();
        std::fs::write(
            dir.join("todo.txt"),
            "Call Bob @phone\n\
             Renew passport t:2026-12-15\n\
             Measure wall +kitchen @home\n\
             Quote from Ann +kitchen @waiting\n\
             Learn to sail @someday\n",
        )
        .unwrap();
        assert_eq!(
            cairn(dir, &["task", "next"]).unwrap(),
            "todo:1  Call Bob @phone\ntodo:3  Measure wall +kitchen @home\n"
        );
        assert_eq!(
            cairn(dir, &["task", "next", "+kitchen"]).unwrap(),
            "todo:3  Measure wall +kitchen @home\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "@waiting"]).unwrap(),
            "todo:4  Quote from Ann +kitchen @waiting\n"
        );
    }

    #[test]
    fn moves_and_removes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("todo.txt"), "one\ntwo\nthree\n").unwrap();

        assert_eq!(
            cairn(dir, &["task", "move", "todo:1", "inbox"]).unwrap(),
            "inbox:1  one\n"
        );
        assert_eq!(
            cairn(dir, &["task", "rm", "todo:2"]).unwrap(),
            "removed  three\n"
        );
        assert!(cairn(dir, &["task", "rm", "todo:9"]).is_err());
        assert_eq!(file(dir, "todo.txt"), "two\n");
        assert_eq!(file(dir, "inbox.txt"), "one\n");
    }

    #[test]
    fn edit_opens_only_a_line_that_is_a_task() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("todo.txt"), "one\n\nthree\n").unwrap();

        // A blank line and a line past the end are not tasks.
        for task in ["todo:2", "todo:4", "inbox:1"] {
            let error = cairn(dir, &["task", "edit", task]).unwrap_err();
            assert_eq!(error.to_string(), format!("no task at {task}"));
        }
        // The tests have no editor, so the command prints the hint. It
        // writes nothing, because the editor changes the file.
        assert_eq!(
            cairn(dir, &["task", "edit", "todo:3"]).unwrap(),
            "Set $EDITOR to open files from cairn.\n"
        );
        assert_eq!(file(dir, "todo.txt"), "one\n\nthree\n");
    }

    #[test]
    fn agenda_marks_overdue_tasks() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "Later due:2026-12-20\n\
             Soon due:2026-11-30\n\
             Late due:2026-11-20\n\
             Sail due:2026-11-29 @someday\n\
             Quote due:2026-12-25 @waiting t:2026-12-20\n",
        )
        .unwrap();
        // With the default config, the agenda hides the task with
        // `@someday`. It shows the waiting and deferred task, in the run
        // with 30 days.
        //
        // The second column is 7 characters wide and is empty for a task
        // that is not overdue.
        let expected = format!(
            "2026-11-20  overdue  todo:3  Late due:2026-11-20\n2026-11-30  {:7}  todo:2  Soon due:2026-11-30\n",
            ""
        );
        assert_eq!(cairn(dir, &["task", "agenda"]).unwrap(), expected);
        let all = cairn(dir, &["task", "agenda", "--days", "30"]).unwrap();
        assert_eq!(all.lines().count(), 4, "{all}");
        assert!(all.contains("Quote due:2026-12-25"), "{all}");
        assert!(!all.contains("Sail"), "{all}");

        // `list` hides nothing with the default config.
        let listed = cairn(dir, &["task", "list"]).unwrap();
        assert_eq!(listed.lines().count(), 5, "{listed}");
    }

    #[test]
    fn review_shows_each_hidden_context() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("inbox.txt"), "An idea\n").unwrap();
        std::fs::write(
            dir.join("todo.txt"),
            "Late due:2026-11-20\n\
             x 2026-11-26 Finished\n\
             Quote from Ann +kitchen @waiting\n\
             Buy paint +garden\n\
             Learn to sail @someday\n\
             Renew passport +travel t:2026-12-15\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("done.txt"),
            "x 2026-11-24 Archived\nx 2026-10-01 Long ago\n",
        )
        .unwrap();
        assert_eq!(
            cairn(dir, &["task", "review"]).unwrap(),
            "Inbox: 1\n  inbox:1  An idea\n\
             Completed, not archived: 1\n  todo:2  x 2026-11-26 Finished\n\
             Overdue: 1\n  todo:1  Late due:2026-11-20\n\
             Due in the next 7 days: 0\n\
             @waiting: 1\n  todo:3  Quote from Ann +kitchen @waiting\n\
             @someday: 1\n  todo:5  Learn to sail @someday\n\
             t: 1\n  todo:6  Renew passport +travel t:2026-12-15\n\
             Projects with no next action: 2\n  kitchen\n  travel\n\
             Done in the last 7 days: 2\n\
             \x20 todo:2  x 2026-11-26 Finished\n\
             \x20 done:1  x 2026-11-24 Archived\n"
        );
    }

    #[test]
    fn a_new_task_does_not_go_to_the_archive() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();

        // The grammar refuses the list, so its error has the reason after
        // the name of the option.
        let error = cairn(dir, &["task", "add", "-l", "done", "Buy milk"]).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains(
                "a new task goes to inbox or todo, not to done. \
                 `cairn task move TASK done` completes a task."
            ),
            "{message}"
        );
        assert!(!dir.join("done.txt").exists());
        // The todo list still takes the task.
        cairn(dir, &["task", "add", "-l", "todo", "Buy milk"]).unwrap();
        assert_eq!(file(dir, "todo.txt"), "2026-11-27 Buy milk\n");
    }
}
