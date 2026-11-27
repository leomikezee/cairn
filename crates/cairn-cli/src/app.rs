//! The parts that the task commands and the note commands share: the
//! context of one run, the error type, and the names of lists and tasks.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cairn_core::pomodoro::Lengths;
use cairn_core::{Date, DirStorage, Entry, ListKind, Rules};

use crate::cli::Command;
use crate::tui::theme::Theme;

/// Everything that a command needs from outside `cairn-core`. Tests supply
/// a fixed date, a buffer for the output, and a string for the input.
pub struct Ctx<'a> {
    pub storage: DirStorage,
    pub today: Date,
    pub hour: u32,
    pub minute: u32,
    /// The editor command, from `$VISUAL` or `$EDITOR`.
    pub editor: Option<String>,
    /// The contexts and the tags that hide a task from each view. The
    /// values come from the `[next]`, `[list]`, and `[agenda]` tables of the
    /// config file.
    pub rules: Rules,
    /// The current time in seconds after 1970-01-01 00:00 UTC. The pomodoro
    /// timer measures with it.
    pub now: i64,
    /// The folder for the state of this device, outside the vault. It holds
    /// the pomodoro timer that runs.
    pub state_dir: PathBuf,
    /// The length of each pomodoro phase, from the `[pomo]` table of the
    /// config file.
    pub lengths: Lengths,
    /// The command that `cairn pomo wait` runs at the end of a timer, from
    /// the `[pomo]` table of the config file.
    pub on_finish: Option<String>,
    /// True if the full-screen interface reads the mouse, from the `[tui]`
    /// table of the config file.
    pub mouse: bool,
    /// The colours and the styles of the full-screen interface, from the
    /// `[tui]` table of the config file and the environment.
    pub theme: Theme,
    /// The command that prints the preview of a note in the full-screen
    /// interface, from the `[tui]` table of the config file.
    pub preview_command: Option<String>,
    pub out: &'a mut dyn Write,
    pub input: &'a mut dyn BufRead,
}

/// One reading of the system clock, in the local time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub today: Date,
    pub hour: u32,
    pub minute: u32,
    /// The time in seconds after 1970-01-01 00:00 UTC.
    pub now: i64,
}

impl Clock {
    /// Reads the system clock. Returns `None` if the clock has a date that
    /// Cairn does not support.
    pub fn read() -> Option<Clock> {
        let local = jiff::ZonedDateTime::now();
        let today = Date::new(
            i32::from(local.year()),
            local.month() as u32,
            local.day() as u32,
        )?;
        // A clock before 1970 gives 0. The timer then only shows a wrong
        // time, and no command fails.
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        Some(Clock {
            today,
            hour: local.hour() as u32,
            minute: local.minute() as u32,
            now: i64::try_from(seconds).unwrap_or(i64::MAX),
        })
    }
}

impl Ctx<'_> {
    /// Sets the date and the time of the context from a reading of the
    /// clock. One command reads the clock once. The full-screen interface
    /// stays open, so it reads the clock again and again.
    pub fn set_clock(&mut self, clock: Clock) {
        self.today = clock.today;
        self.hour = clock.hour;
        self.minute = clock.minute;
        self.now = clock.now;
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Core(#[from] cairn_core::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Message(String),
}

pub type CliResult<T> = Result<T, CliError>;

/// The names that a person types for the three todo lists.
pub const LIST_INBOX: &str = "inbox";
pub const LIST_TODO: &str = "todo";
pub const LIST_DONE: &str = "done";
/// The character between the list and the line in a task reference.
const REF_SEPARATOR: char = ':';
/// The text between the words of a task, a title, or a query.
const WORD_SEPARATOR: &str = " ";

/// Joins the words of a command line into one text.
pub fn join_words(words: &[String]) -> String {
    words.join(WORD_SEPARATOR)
}

pub fn fail<T>(message: impl Into<String>) -> CliResult<T> {
    Err(CliError::Message(message.into()))
}

/// The text of the skill, from `skills/cairn/SKILL.md`. The build copies the
/// file into the command, so `cairn skill` always prints the skill for this
/// version of the commands.
const SKILL: &str = include_str!("../../../skills/cairn/SKILL.md");

/// Prints the skill. This command does not need a vault.
pub fn print_skill(out: &mut dyn Write) -> CliResult<()> {
    out.write_all(SKILL.as_bytes())?;
    Ok(())
}

pub fn run(command: Command, ctx: &mut Ctx<'_>) -> CliResult<()> {
    match command {
        Command::Init { .. } => fail("`cairn init` does not run inside a vault context"),
        Command::Skill => print_skill(ctx.out),
        Command::Task(command) => crate::task::run(command, ctx),
        Command::Note(command) => crate::note::run(command, ctx),
        Command::Pomo(command) => crate::pomo::run(command, ctx),
        Command::Tui => crate::tui::run(ctx),
    }
}

/// Returns the list for a name that a person typed: `inbox`, `todo`, or
/// `done`.
pub fn parse_list(name: &str) -> CliResult<ListKind> {
    match name {
        LIST_INBOX => Ok(ListKind::Inbox),
        LIST_TODO => Ok(ListKind::Todo),
        LIST_DONE => Ok(ListKind::Done),
        other => fail(format!(
            "{other:?} is not a list. The lists are {LIST_INBOX}, {LIST_TODO}, and {LIST_DONE}. \
             For a project, add the word +{other} to the task."
        )),
    }
}

/// Returns the name that [`parse_list`] accepts for a list.
pub fn list_name(kind: &ListKind) -> &'static str {
    match kind {
        ListKind::Inbox => LIST_INBOX,
        ListKind::Todo => LIST_TODO,
        ListKind::Done => LIST_DONE,
    }
}

/// Parses a task reference in the form `LIST:LINE`, such as `todo:3`. The
/// line number starts at 1 and counts blank lines. Returns the list and the
/// index of the line.
pub fn parse_task_ref(text: &str) -> CliResult<(ListKind, usize)> {
    let Some((list, line)) = text.rsplit_once(REF_SEPARATOR) else {
        return fail(format!(
            "{text:?} is not a task. Write LIST:LINE, such as todo:3."
        ));
    };
    let line: usize = match line.parse() {
        Ok(line) if line >= 1 => line,
        _ => {
            return fail(format!(
                "{text:?} is not a task. The part after the colon must be a line number."
            ))
        }
    };
    Ok((parse_list(list)?, line - 1))
}

/// Returns the reference that [`parse_task_ref`] accepts for a task.
pub fn task_ref(kind: &ListKind, index: usize) -> String {
    format!("{}{REF_SEPARATOR}{}", list_name(kind), index + 1)
}

/// Prints one task on each line, with its reference in an aligned column.
pub fn print_entries(out: &mut dyn Write, entries: &[Entry<'_>]) -> CliResult<()> {
    let refs: Vec<String> = entries
        .iter()
        .map(|entry| task_ref(entry.list, entry.index))
        .collect();
    let width = refs.iter().map(|r| r.len()).max().unwrap_or(0);
    for (reference, entry) in refs.iter().zip(entries) {
        writeln!(out, "{reference:<width$}  {}", entry.task)?;
    }
    Ok(())
}

/// Reads one line of input. Returns `None` at the end of the input.
pub fn read_answer(input: &mut dyn BufRead) -> CliResult<Option<String>> {
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        Ok(None)
    } else {
        Ok(Some(line.trim().to_string()))
    }
}

#[cfg(test)]
pub mod testing {
    use std::path::Path;

    use clap::Parser;

    use super::*;
    use crate::cli::Cli;

    /// The time of the tests in seconds after 1970-01-01 00:00 UTC. Only the
    /// differences between times matter in the tests.
    pub const NOW: i64 = 1_795_775_400;
    /// The folder in the test vault for the state of the device. A name
    /// that starts with a dot is not part of the vault.
    const STATE_DIR: &str = ".cairn-state";

    /// Runs one `cairn` command in the vault `dir` on 2026-11-27 at 10:30,
    /// with no editor. Returns the output.
    pub fn cairn(dir: &Path, args: &[&str], input: &str) -> CliResult<String> {
        cairn_at(dir, args, input, NOW)
    }

    /// Runs one `cairn` command as [`cairn`] does, at the time `now` in
    /// seconds. The date and the time of day stay 2026-11-27 at 10:30.
    pub fn cairn_at(dir: &Path, args: &[&str], input: &str, now: i64) -> CliResult<String> {
        let mut argv = vec!["cairn"];
        argv.extend_from_slice(args);
        let cli =
            Cli::try_parse_from(argv).map_err(|error| CliError::Message(error.to_string()))?;
        let mut out = Vec::new();
        let mut input = input.as_bytes();
        let mut ctx = Ctx {
            storage: DirStorage::new(dir),
            today: Date::new(2026, 11, 27).unwrap(),
            hour: 10,
            minute: 30,
            editor: None,
            rules: crate::config::Config::default().rules(),
            now,
            state_dir: dir.join(STATE_DIR),
            lengths: Lengths::default(),
            on_finish: None,
            mouse: false,
            theme: Theme::default(),
            preview_command: None,
            out: &mut out,
            input: &mut input,
        };
        run(cli.command, &mut ctx)?;
        Ok(String::from_utf8(out).unwrap())
    }

    /// Returns the text of a file in the vault. Returns an empty string if
    /// the file does not exist.
    pub fn file(dir: &Path, path: &str) -> String {
        std::fs::read_to_string(dir.join(path)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_names_round_trip() {
        for name in ["inbox", "todo", "done"] {
            assert_eq!(list_name(&parse_list(name).unwrap()), name);
        }
        // A project is a word in a task, not a list.
        let error = parse_list("kitchen").unwrap_err();
        assert!(error.to_string().contains("+kitchen"), "{error}");
    }

    #[test]
    fn prints_the_skill() {
        let vault = tempfile::tempdir().unwrap();
        let output = testing::cairn(vault.path(), &["skill"], "").unwrap();
        assert!(output.starts_with("---\nname: cairn\n"), "{output}");
        assert!(output.contains("cairn task add"), "{output}");
        assert!(output.contains("cairn note new"), "{output}");
    }

    #[test]
    fn task_refs_round_trip() {
        assert_eq!(parse_task_ref("todo:3").unwrap(), (ListKind::Todo, 2));
        assert_eq!(parse_task_ref("inbox:1").unwrap(), (ListKind::Inbox, 0));
        assert_eq!(task_ref(&ListKind::Todo, 2), "todo:3");
        assert!(parse_task_ref("kitchen:1").is_err());
        for bad in ["todo", "todo:", "todo:0", "todo:x", ":3", "todo:-1"] {
            assert!(parse_task_ref(bad).is_err(), "{bad:?}");
        }
    }
}
