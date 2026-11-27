//! The `cairn task` commands.

use cairn_core::task::{CONTEXT_PREFIX, PROJECT_PREFIX, TAG_SEPARATOR};
use cairn_core::{Entry, Filter, ListKind, Position, Show, Task, TodoFile, Vault};

use crate::app::{
    fail, join_words, list_name, parse_list, parse_task_ref, print_entries, read_answer, task_ref,
    CliResult, Ctx,
};
use crate::cli::TaskCommand;

/// The label for an overdue task in the agenda.
const OVERDUE_LABEL: &str = "overdue";
/// The number of days after today that the review looks at.
const REVIEW_DAYS: i64 = 7;

pub fn run(command: TaskCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    let mut vault = Vault::load(&ctx.storage)?.with_rules(ctx.rules.clone());
    match command {
        TaskCommand::Add { list, top, text } => {
            let kind = parse_list(&list)?;
            let position = position(top);
            vault.add(&kind, &join_words(&text), Some(ctx.today), position)?;
            print_line(ctx, &vault, &kind, placed_index(&vault, &kind, position))?;
        }
        TaskCommand::List {
            lists,
            all,
            done,
            query,
        } => {
            let mut filter = Filter::from_query(&join_words(&query));
            for name in &lists {
                filter.lists.push(parse_list(name)?);
            }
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
        TaskCommand::Done { tasks } => {
            let mut refs = parse_refs(&tasks)?;
            // Complete the later lines first. A repeating task adds a line
            // after itself, and that new line would shift the lines below.
            refs.sort_by_key(|(_, index)| std::cmp::Reverse(*index));
            for (kind, index) in &refs {
                let before = line_count(&vault, kind);
                vault.complete(kind, *index, ctx.today)?;
                write!(ctx.out, "done  ")?;
                print_line(ctx, &vault, kind, *index)?;
                if line_count(&vault, kind) > before {
                    write!(ctx.out, "next  ")?;
                    print_line(ctx, &vault, kind, *index + 1)?;
                }
            }
        }
        TaskCommand::Reopen { task } => {
            let (kind, index) = parse_task_ref(&task)?;
            vault.uncomplete(&kind, index)?;
            print_line(ctx, &vault, &kind, index)?;
        }
        TaskCommand::Move { task, list, top } => {
            let (from, index) = parse_task_ref(&task)?;
            let to = parse_list(&list)?;
            let position = position(top);
            vault.move_to(&from, index, &to, position)?;
            print_line(ctx, &vault, &to, placed_index(&vault, &to, position))?;
        }
        TaskCommand::Tag { task, words } => {
            let (kind, index) = parse_task_ref(&task)?;
            vault.edit(&kind, index, |task| {
                words.iter().try_for_each(|word| add_word(task, word))
            })?;
            print_line(ctx, &vault, &kind, index)?;
        }
        TaskCommand::Untag { task, words } => {
            let (kind, index) = parse_task_ref(&task)?;
            vault.edit(&kind, index, |task| {
                words.iter().try_for_each(|word| remove_word(task, word))
            })?;
            print_line(ctx, &vault, &kind, index)?;
        }
        TaskCommand::Reorder { task, line } => {
            let (kind, index) = parse_task_ref(&task)?;
            if line == 0 {
                return fail("line numbers start at 1");
            }
            vault.reorder(&kind, index, line - 1)?;
            print_line(ctx, &vault, &kind, line - 1)?;
        }
        TaskCommand::Edit { task, text } => {
            let (kind, index) = parse_task_ref(&task)?;
            let replacement = Task::new(&join_words(&text))?;
            if replacement.is_blank() {
                return fail("a task needs some text");
            }
            vault.edit(&kind, index, |task| {
                *task = replacement;
                Ok(())
            })?;
            print_line(ctx, &vault, &kind, index)?;
        }
        TaskCommand::Rm { task } => {
            let (kind, index) = parse_task_ref(&task)?;
            let removed = vault.remove(&kind, index)?;
            writeln!(ctx.out, "removed  {removed}")?;
        }
        TaskCommand::Archive => {
            let count = vault.archive();
            writeln!(ctx.out, "archived {count} completed tasks")?;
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
            let kind = parse_list(&list)?;
            let text = std::fs::read_to_string(&file)?;
            let mut count = 0;
            for task in TodoFile::parse(&text).tasks() {
                if !task.is_blank() {
                    vault.add(&kind, &task.to_string(), None, Position::Bottom)?;
                    count += 1;
                }
            }
            writeln!(ctx.out, "imported {count} tasks into {}", list_name(&kind))?;
        }
        TaskCommand::Projects => {
            let next = vault.next_actions(ctx.today);
            for name in vault.projects() {
                let open = open_in_project(&vault, name).len();
                let ready = next
                    .iter()
                    .filter(|entry| entry.task.has_project(name))
                    .count();
                writeln!(ctx.out, "{name}  {open} open, {ready} next")?;
            }
        }
    }
    vault.save(&mut ctx.storage)?;
    Ok(())
}

fn position(top: bool) -> Position {
    if top {
        Position::Top
    } else {
        Position::Bottom
    }
}

/// Returns the index of a task that was put at a position of a list.
fn placed_index(vault: &Vault, kind: &ListKind, position: Position) -> usize {
    match position {
        Position::Top => 0,
        Position::Bottom => line_count(vault, kind).saturating_sub(1),
    }
}

fn parse_refs(tasks: &[String]) -> CliResult<Vec<(ListKind, usize)>> {
    tasks.iter().map(|task| parse_task_ref(task)).collect()
}

fn line_count(vault: &Vault, kind: &ListKind) -> usize {
    vault.list(kind).file().len()
}

/// Returns the open tasks of a list.
fn open_tasks<'a>(vault: &'a Vault, kind: &ListKind) -> Vec<Entry<'a>> {
    vault
        .entries_in(kind)
        .into_iter()
        .filter(|entry| !entry.task.is_completed())
        .collect()
}

/// Returns the open tasks in the todo list that have the word `+name`.
fn open_in_project<'a>(vault: &'a Vault, name: &str) -> Vec<Entry<'a>> {
    open_tasks(vault, &ListKind::Todo)
        .into_iter()
        .filter(|entry| entry.task.has_project(name))
        .collect()
}

/// Returns the open tasks in the todo list that have the context `@name`.
fn open_in_context<'a>(vault: &'a Vault, name: &str) -> Vec<Entry<'a>> {
    open_tasks(vault, &ListKind::Todo)
        .into_iter()
        .filter(|entry| entry.task.has_context(name))
        .collect()
}

/// Returns true if a word is a `+project` or an `@context`.
fn is_project_or_context(word: &str) -> bool {
    word.starts_with([PROJECT_PREFIX, CONTEXT_PREFIX])
}

/// Adds a word to a task. A `+project` or an `@context` goes at the end of
/// the task. A `key:value` word sets the tag `key`, and replaces its value
/// if the task already has the tag.
pub fn add_word(task: &mut Task, word: &str) -> cairn_core::Result<()> {
    if is_project_or_context(word) {
        return task.add_word(word);
    }
    match word.split_once(TAG_SEPARATOR) {
        Some((key, value)) => task.set_tag(key, Some(value)),
        None => Err(cairn_core::Error::Invalid(format!(
            "{word:?} is not a +project, an @context, or a key:value tag"
        ))),
    }
}

/// Removes a word from a task. For a tag, `word` is the key, with or
/// without a value.
pub fn remove_word(task: &mut Task, word: &str) -> cairn_core::Result<()> {
    if is_project_or_context(word) {
        task.remove_word(word);
        return Ok(());
    }
    let key = word.split_once(TAG_SEPARATOR).map_or(word, |(key, _)| key);
    task.set_tag(key, None)
}

/// Prints the reference and the text of one line.
fn print_line(ctx: &mut Ctx<'_>, vault: &Vault, kind: &ListKind, index: usize) -> CliResult<()> {
    if let Some(task) = vault.list(kind).file().get(index) {
        writeln!(ctx.out, "{}  {task}", task_ref(kind, index))?;
    }
    Ok(())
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
                    words.iter().try_for_each(|word| add_word(task, word))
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
    let left = open_tasks(&vault, &inbox).len();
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
    let inbox = open_tasks(vault, &ListKind::Inbox).len();
    writeln!(ctx.out, "Inbox: {inbox} to process")?;

    let Some(until) = ctx.today.add_days(REVIEW_DAYS) else {
        return fail("the date is out of range");
    };
    let agenda = vault.agenda(ctx.today, until);
    let overdue: Vec<Entry<'_>> = agenda
        .iter()
        .filter(|(date, _)| *date < ctx.today)
        .map(|(_, entry)| *entry)
        .collect();
    let due_soon: Vec<Entry<'_>> = agenda
        .iter()
        .filter(|(date, _)| *date >= ctx.today)
        .map(|(_, entry)| *entry)
        .collect();
    section(ctx, "Overdue", &overdue)?;
    section(
        ctx,
        &format!("Due in the next {REVIEW_DAYS} days"),
        &due_soon,
    )?;
    // `cairn task next` hides the tasks with these contexts and tags, so the
    // review is the place where they come back into view.
    let hidden = vault.rules().next.clone();
    for name in &hidden.contexts {
        section(
            ctx,
            &format!("{CONTEXT_PREFIX}{name}"),
            &open_in_context(vault, name),
        )?;
    }
    // The same holds for the tasks that a tag hides today.
    for key in &hidden.tags {
        let entries: Vec<Entry<'_>> = open_tasks(vault, &ListKind::Todo)
            .into_iter()
            .filter(|entry| entry.task.hidden_by_tag(key, ctx.today))
            .collect();
        section(ctx, &format!("{key}{TAG_SEPARATOR}"), &entries)?;
    }

    let next = vault.next_actions(ctx.today);
    let stalled: Vec<&str> = vault
        .projects()
        .into_iter()
        .filter(|name| !next.iter().any(|entry| entry.task.has_project(name)))
        .collect();
    writeln!(ctx.out, "Projects with no next action: {}", stalled.len())?;
    for name in stalled {
        writeln!(ctx.out, "  {name}")?;
    }

    let completed = Filter {
        show: Show::Completed,
        ..Filter::default()
    };
    let unarchived = vault
        .query(&completed)
        .iter()
        .filter(|entry| *entry.list != ListKind::Done)
        .count();
    writeln!(ctx.out, "Completed and not archived: {unarchived}")?;
    Ok(())
}

fn section(ctx: &mut Ctx<'_>, title: &str, entries: &[Entry<'_>]) -> CliResult<()> {
    writeln!(ctx.out, "{title}: {}", entries.len())?;
    for entry in entries {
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
        assert_eq!(
            cairn(dir, &["task", "review"], "").unwrap(),
            "Inbox: 1 to process\n\
             Overdue: 1\n  todo:1  Late due:2026-11-20\n\
             Due in the next 7 days: 0\n\
             @waiting: 1\n  todo:3  Quote from Ann +kitchen @waiting\n\
             @someday: 1\n  todo:5  Learn to sail @someday\n\
             t:: 1\n  todo:6  Renew passport +travel t:2026-12-15\n\
             Projects with no next action: 2\n  kitchen\n  travel\n\
             Completed and not archived: 1\n"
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
}
