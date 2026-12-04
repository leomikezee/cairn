//! The `cairn task` commands.

use cairn_core::{
    Entry, Filter, ListKind, Position, Section, Show, TaskRef, TodoFile, Vault, Word,
};

use crate::app::{fail, join_words, print_entries, read_answer, task_ref, CliResult, Ctx};
use crate::cli::TaskCommand;

/// The label for an overdue task in the agenda.
const OVERDUE_LABEL: &str = "overdue";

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
        TaskCommand::List {
            lists,
            all,
            done,
            query,
        } => {
            let mut filter = Filter::from_query(&join_words(&query));
            filter.lists = lists;
            filter.show = if all {
                Show::All
            } else if done {
                Show::Completed
            } else {
                Show::Open
            };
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
        TaskCommand::Inbox => return process_inbox(vault, ctx),
        TaskCommand::Done { mut tasks } => {
            // Complete the later lines first. A repeating task adds a line
            // after itself, and that new line would shift the lines below.
            tasks.sort_by_key(|task| std::cmp::Reverse(task.index));
            for TaskRef { list, index } in tasks {
                let next = vault.complete(&list, index, ctx.today)?;
                let done = task_line(&vault, &list, index);
                report.extend(done.map(|line| format!("done  {line}")));
                let next = next.and_then(|next| task_line(&vault, &list, next));
                report.extend(next.map(|line| format!("next  {line}")));
            }
        }
        TaskCommand::Reopen { task } => {
            vault.uncomplete(&task.list, task.index)?;
            report.extend(task_line(&vault, &task.list, task.index));
        }
        TaskCommand::Move { task, list, top } => {
            let placed = vault.move_to(&task.list, task.index, &list, position(top))?;
            report.extend(task_line(&vault, &list, placed));
        }
        TaskCommand::Tag { task, words } => {
            vault.edit(&task.list, task.index, |task| {
                words.iter().try_for_each(|word| task.apply_word(word))
            })?;
            report.extend(task_line(&vault, &task.list, task.index));
        }
        TaskCommand::Untag { task, words } => {
            vault.edit(&task.list, task.index, |task| {
                words.iter().try_for_each(|word| task.strip_word(word))
            })?;
            report.extend(task_line(&vault, &task.list, task.index));
        }
        TaskCommand::Reorder { task, line } => {
            // The grammar refuses the line 0, so the subtraction is safe.
            let to = line.get() - 1;
            vault.reorder(&task.list, task.index, to)?;
            report.extend(task_line(&vault, &task.list, to));
        }
        TaskCommand::Edit { task, text } => {
            vault.replace(&task.list, task.index, &join_words(&text))?;
            report.extend(task_line(&vault, &task.list, task.index));
        }
        TaskCommand::Rm { task } => {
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
                writeln!(
                    ctx.out,
                    "{date}  {mark:<7}  {}  {}",
                    task_ref(entry.list, entry.index),
                    entry.task
                )?;
            }
        }
        TaskCommand::Review => review(&vault, ctx)?,
        TaskCommand::Import { file, list } => {
            let text = std::fs::read_to_string(&file)?;
            let mut count = 0;
            for task in TodoFile::parse(&text).tasks() {
                if !task.is_blank() {
                    vault.add(&list, &task.to_string(), None, Position::Bottom)?;
                    count += 1;
                }
            }
            report.push(format!("imported {count} tasks into {list}"));
        }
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
    Some(format!("{}  {task}", task_ref(kind, index)))
}

/// The answers that `cairn task inbox` accepts for a capture.
#[derive(Debug, Clone, PartialEq, Eq)]
enum InboxAnswer {
    /// Move the capture to the todo list.
    Todo,
    /// Add these words, such as `+kitchen @phone`, and move the capture to
    /// the todo list.
    Words(Vec<String>),
    Delete,
    Keep,
    Quit,
}

impl InboxAnswer {
    /// Returns the answer for the text that a person typed. An empty text
    /// keeps the capture. A text in which every word is a `+project` or an
    /// `@context` adds those words.
    fn parse(text: &str) -> Option<InboxAnswer> {
        match text {
            "t" => Some(InboxAnswer::Todo),
            "d" => Some(InboxAnswer::Delete),
            "k" | "" => Some(InboxAnswer::Keep),
            "q" => Some(InboxAnswer::Quit),
            words if words.split_whitespace().all(is_project_or_context) => Some(
                InboxAnswer::Words(words.split_whitespace().map(str::to_string).collect()),
            ),
            _ => None,
        }
    }
}

/// Returns true if a word is a `+project` or an `@context`. A `+` or an `@`
/// alone is neither.
fn is_project_or_context(word: &str) -> bool {
    Word::parse(word).is_project_or_context()
}

/// Shows each capture in the inbox and asks where it goes. The answer `t`
/// and an answer of words move the capture to the end of the todo list.
/// Saves after each answer, so an interrupted session keeps the work that
/// is done.
fn process_inbox(mut vault: Vault, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let inbox = ListKind::Inbox;
    let mut index = 0;
    loop {
        let text = match vault.list(&inbox).file().get(index) {
            Some(task) if task.is_blank() => {
                index += 1;
                continue;
            }
            Some(task) => task.to_string(),
            None => break,
        };
        writeln!(ctx.out, "{text}")?;
        write!(
            ctx.out,
            "[t]odo  [d]elete  s[k]ip  [q]uit, or +project @context > "
        )?;
        ctx.out.flush()?;
        let Some(answer) = read_answer(ctx.input)? else {
            break;
        };
        let Some(answer) = InboxAnswer::parse(&answer) else {
            writeln!(
                ctx.out,
                "{answer:?} is not t, d, k, q, or words such as +kitchen @waiting"
            )?;
            continue;
        };
        match answer {
            InboxAnswer::Todo => to_todo(&mut vault, index)?,
            InboxAnswer::Words(words) => {
                vault.edit(&inbox, index, |task| {
                    words.iter().try_for_each(|word| task.apply_word(word))
                })?;
                to_todo(&mut vault, index)?;
            }
            InboxAnswer::Delete => {
                vault.remove(&inbox, index)?;
            }
            InboxAnswer::Keep => index += 1,
            InboxAnswer::Quit => break,
        }
        vault.save(&mut ctx.storage)?;
    }
    vault.save(&mut ctx.storage)?;
    let left = vault.open_in(&inbox).len();
    writeln!(ctx.out, "{left} left in the inbox")?;
    Ok(())
}

/// Moves a capture from the inbox to the end of the todo list.
fn to_todo(vault: &mut Vault, index: usize) -> CliResult<()> {
    vault.move_to(&ListKind::Inbox, index, &ListKind::Todo, Position::Bottom)?;
    Ok(())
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
        writeln!(
            ctx.out,
            "  {}  {}",
            task_ref(entry.list, entry.index),
            entry.task
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::app::testing::{cairn, file};

    #[test]
    fn adds_to_the_inbox_and_lists() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        assert_eq!(
            cairn(dir, &["task", "add", "Call", "Bob", "@phone"], "").unwrap(),
            "inbox:1  2026-11-27 Call Bob @phone\n"
        );
        cairn(dir, &["task", "add", "--top", "(A) Buy milk"], "").unwrap();
        cairn(
            dir,
            &["task", "add", "-l", "todo", "Water plants @home +garden"],
            "",
        )
        .unwrap();
        assert_eq!(
            file(dir, "inbox.txt"),
            "(A) 2026-11-27 Buy milk\n2026-11-27 Call Bob @phone\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list"], "").unwrap(),
            "inbox:1  (A) 2026-11-27 Buy milk\n\
             inbox:2  2026-11-27 Call Bob @phone\n\
             todo:1   2026-11-27 Water plants @home +garden\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "@phone"], "").unwrap(),
            "inbox:2  2026-11-27 Call Bob @phone\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "-l", "todo", "+garden"], "").unwrap(),
            "todo:1  2026-11-27 Water plants @home +garden\n"
        );
    }

    #[test]
    fn a_project_is_a_word_and_not_a_list() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let error = cairn(dir, &["task", "add", "-l", "kitchen", "Buy tiles"], "").unwrap_err();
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
            cairn(dir, &["task", "projects"], "").unwrap(),
            "kitchen  2 open, 1 next\nlearn-rust  1 open, 0 next\n"
        );
    }

    #[test]
    fn completes_repeating_tasks_and_archives() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "Call Bob\nWater plants due:2026-11-27 rec:1w\nBuy milk\n",
        )
        .unwrap();
        assert_eq!(
            cairn(dir, &["task", "done", "todo:1", "todo:2"], "").unwrap(),
            "done  todo:2  x 2026-11-27 Water plants due:2026-11-27 rec:1w\n\
             next  todo:3  Water plants due:2026-12-04 rec:1w\n\
             done  todo:1  x 2026-11-27 Call Bob\n"
        );
        assert_eq!(
            cairn(dir, &["task", "archive"], "").unwrap(),
            "archived 2 completed tasks\n"
        );
        assert_eq!(
            file(dir, "todo.txt"),
            "Water plants due:2026-12-04 rec:1w\nBuy milk\n"
        );
        assert_eq!(
            file(dir, "done.txt"),
            "x 2026-11-27 Call Bob\nx 2026-11-27 Water plants due:2026-11-27 rec:1w\n"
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
            cairn(dir, &["task", "next"], "").unwrap(),
            "todo:1  Call Bob @phone\ntodo:3  Measure wall +kitchen @home\n"
        );
        assert_eq!(
            cairn(dir, &["task", "next", "+kitchen"], "").unwrap(),
            "todo:3  Measure wall +kitchen @home\n"
        );
        assert_eq!(
            cairn(dir, &["task", "list", "@waiting"], "").unwrap(),
            "todo:4  Quote from Ann +kitchen @waiting\n"
        );
    }

    #[test]
    fn tags_and_untags_a_task_in_place() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("todo.txt"),
            "Order tiles\nQuote from Ann @waiting due:2026-12-01\n",
        )
        .unwrap();
        assert_eq!(
            cairn(
                dir,
                &[
                    "task",
                    "tag",
                    "todo:1",
                    "+kitchen",
                    "@waiting",
                    "due:2026-12-05"
                ],
                ""
            )
            .unwrap(),
            "todo:1  Order tiles +kitchen @waiting due:2026-12-05\n"
        );
        // A word that the task has is not added again. A tag gets its new
        // value.
        assert_eq!(
            cairn(
                dir,
                &["task", "tag", "todo:1", "+kitchen", "due:2026-12-09"],
                ""
            )
            .unwrap(),
            "todo:1  Order tiles +kitchen @waiting due:2026-12-09\n"
        );
        assert_eq!(
            cairn(dir, &["task", "untag", "todo:2", "@waiting", "due"], "").unwrap(),
            "todo:2  Quote from Ann\n"
        );
        // A plain word is not a tag, and a failed command changes nothing.
        assert!(cairn(dir, &["task", "tag", "todo:2", "@home", "urgent"], "").is_err());
        assert!(cairn(dir, &["task", "tag", "todo:9", "@home"], "").is_err());
        assert_eq!(
            file(dir, "todo.txt"),
            "Order tiles +kitchen @waiting due:2026-12-09\nQuote from Ann\n"
        );
    }

    #[test]
    fn moves_reorders_edits_and_removes() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("todo.txt"), "one\ntwo\nthree\n").unwrap();

        assert_eq!(
            cairn(dir, &["task", "reorder", "todo:3", "1"], "").unwrap(),
            "todo:1  three\n"
        );
        assert_eq!(
            cairn(dir, &["task", "move", "todo:2", "inbox"], "").unwrap(),
            "inbox:1  one\n"
        );
        assert_eq!(
            cairn(dir, &["task", "edit", "todo:2", "(B)", "two", "again"], "").unwrap(),
            "todo:2  (B) two again\n"
        );
        assert_eq!(
            cairn(dir, &["task", "rm", "todo:1"], "").unwrap(),
            "removed  three\n"
        );
        assert!(cairn(dir, &["task", "rm", "todo:9"], "").is_err());
        assert_eq!(file(dir, "todo.txt"), "(B) two again\n");
        assert_eq!(file(dir, "inbox.txt"), "one\n");
    }

    #[test]
    fn processes_the_inbox_from_answers() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(
            dir.join("inbox.txt"),
            "to todo\nto project\nto waiting\nto delete\nto keep\nnever reached\n",
        )
        .unwrap();
        // The answers: todo, a project, an answer that is not valid, two
        // words at one time, delete, skip, quit.
        let answers = "t\n+kitchen\nlater\n@waiting +kitchen\nd\nk\nq\n";
        let output = cairn(dir, &["task", "inbox"], answers).unwrap();
        assert!(output.ends_with("2 left in the inbox\n"), "{output}");
        assert!(output.contains("\"later\" is not t, d, k, q"), "{output}");

        assert_eq!(file(dir, "inbox.txt"), "to keep\nnever reached\n");
        assert_eq!(
            file(dir, "todo.txt"),
            "to todo\nto project +kitchen\nto waiting @waiting +kitchen\n"
        );
    }

    #[test]
    fn the_inbox_keeps_finished_work_when_the_input_ends() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("inbox.txt"), "first\nsecond\n").unwrap();
        cairn(dir, &["task", "inbox"], "t\n").unwrap();
        assert_eq!(file(dir, "todo.txt"), "first\n");
        assert_eq!(file(dir, "inbox.txt"), "second\n");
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
        assert_eq!(cairn(dir, &["task", "agenda"], "").unwrap(), expected);
        let all = cairn(dir, &["task", "agenda", "--days", "30"], "").unwrap();
        assert_eq!(all.lines().count(), 4, "{all}");
        assert!(all.contains("Quote due:2026-12-25"), "{all}");
        assert!(!all.contains("Sail"), "{all}");

        // `list` hides nothing with the default config.
        let listed = cairn(dir, &["task", "list"], "").unwrap();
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
            cairn(dir, &["task", "review"], "").unwrap(),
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
    fn imports_a_todo_file() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("old.txt");
        std::fs::write(&path, "(A) 2025-01-01 Old task\n\nx 2025-02-02 Old done\n").unwrap();
        assert_eq!(
            cairn(dir, &["task", "import", path.to_str().unwrap()], "").unwrap(),
            "imported 2 tasks into inbox\n"
        );
        assert_eq!(
            file(dir, "inbox.txt"),
            "(A) 2025-01-01 Old task\nx 2025-02-02 Old done\n"
        );
    }

    #[test]
    fn a_new_task_does_not_go_to_the_archive() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("old.txt");
        std::fs::write(&path, "Old task\n").unwrap();
        let path = path.to_str().unwrap();

        // The grammar refuses the list, so its error has the reason after
        // the name of the option.
        let error = cairn(dir, &["task", "add", "-l", "done", "Buy milk"], "").unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains(
                "a new task goes to inbox or todo, not to done. \
                 `cairn task archive` moves the completed tasks to done."
            ),
            "{message}"
        );
        assert!(cairn(dir, &["task", "import", path, "-l", "done"], "").is_err());
        assert!(!dir.join("done.txt").exists());
        // The todo list still takes both.
        cairn(dir, &["task", "add", "-l", "todo", "Buy milk"], "").unwrap();
        cairn(dir, &["task", "import", path, "-l", "todo"], "").unwrap();
        assert_eq!(file(dir, "todo.txt"), "2026-11-27 Buy milk\nOld task\n");
    }
}
