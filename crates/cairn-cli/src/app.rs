//! The parts that the commands and the full-screen interface share: the
//! context of one run, the error type, and the names of lists and tasks.

use std::io::Write;
use std::path::PathBuf;

pub use cairn_core::Clock;
use cairn_core::date::LocalTime;
use cairn_core::vault::DONE_NAME;
use cairn_core::{CheckedRef, Date, DirStorage, Entry, Error, ListKind, Settings, TaskRef};

use crate::cli::VaultCommand;
use crate::config::Config;
use crate::tui::theme::Theme;

/// Everything that a command needs from outside `cairn-core`. Tests supply
/// a fixed date and a buffer for the output.
pub struct Ctx<'a> {
    pub storage: DirStorage,
    /// The date and the time of the run. One command reads the clock once.
    /// The full-screen interface stays open, so it reads the clock again
    /// and again.
    pub clock: Clock,
    /// The editor command, from `$VISUAL` or `$EDITOR`.
    pub editor: Option<String>,
    /// The config file of this device.
    pub config: Config,
    /// The path of the config file, `config.toml`. The value is `None` if
    /// the platform has no config directory.
    pub config_path: Option<PathBuf>,
    /// The settings file of the vault, `cairn.toml`.
    pub settings: Settings,
    /// True if `NO_COLOR` is set in the environment.
    pub no_color: bool,
    pub out: &'a mut dyn Write,
}

impl Ctx<'_> {
    /// Returns the colors and the styles of the full-screen interface, from
    /// the config file and the environment.
    pub fn theme(&self) -> Theme {
        self.config.theme(self.no_color)
    }
}

/// Reads the system clock in the local time zone. Returns `None` if the
/// clock has a date that Cairn does not support. `cairn-core` does not read
/// the clock, so the commands, the full-screen interface, and the server of
/// `cairn serve` all read it with this function.
pub fn read_clock() -> Option<Clock> {
    let now = jiff::ZonedDateTime::now();
    let today = Date::new(i32::from(now.year()), now.month() as u32, now.day() as u32)?;
    Some(Clock {
        local: LocalTime::new(today, now.hour() as u32, now.minute() as u32)?,
        // The seconds come from the same reading as the date. A clock
        // before 1970 gives a negative number. The timer then only shows a
        // wrong time, and no command fails.
        now: now.timestamp().as_second(),
    })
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

/// Runs a command that works on a vault.
pub fn run(command: VaultCommand, ctx: &mut Ctx<'_>) -> CliResult<()> {
    match command {
        VaultCommand::Task(command) => crate::task::run(command, ctx),
        VaultCommand::Note(command) => crate::note::run(command, ctx),
        VaultCommand::Pomo(command) => crate::pomo::run(command, ctx),
        VaultCommand::Tui => crate::tui::run(ctx),
        VaultCommand::Serve { listen } => crate::serve::run(ctx, listen),
    }
}

/// Returns the list for a new task: `inbox` or `todo`. The archive takes
/// only completed tasks, as `Vault::add` of `cairn-core` says with
/// [`Error::NewTaskInArchive`]. The command-line grammar calls this
/// function for the `--list` option of the commands that add tasks. The
/// command therefore refuses the archive before it reads the vault, and
/// says how to complete a task.
pub fn parse_open_list(name: &str) -> CliResult<ListKind> {
    match name.parse::<ListKind>()? {
        ListKind::Done => fail(format!(
            "{} `cairn task move TASK {DONE_NAME}` completes a task.",
            Error::NewTaskInArchive
        )),
        kind => Ok(kind),
    }
}

/// Returns the date for a text that a person typed, in the form
/// `YYYY-MM-DD`. The command-line grammar calls this function for an
/// argument that is a day.
pub fn parse_date(text: &str) -> CliResult<Date> {
    Ok(text.parse::<Date>()?)
}

/// Returns the reference of a task in the form `LIST:LINE`, such as
/// `todo:3`. [`TaskRef`] has the form.
pub fn task_ref(list: ListKind, index: usize) -> String {
    TaskRef::new(list, index).to_string()
}

/// Returns the reference of a task as a command prints it, with the code of
/// its line: `todo:3:k7q`. A later command that gets this reference acts
/// only if the line did not change. The full-screen interface shows
/// [`task_ref`] instead, because it keeps its own rows current.
pub fn listed_ref(entry: &Entry<'_>) -> String {
    CheckedRef::of(entry.list, entry.index, entry.task).to_string()
}

/// Returns the line of a task as a command prints it: its reference, as
/// [`listed_ref`] gives it, and its text.
pub fn entry_line(entry: &Entry<'_>) -> String {
    format!("{}  {}", listed_ref(entry), entry.task)
}

/// Prints one task on each line, with its reference in an aligned column.
pub fn print_entries(out: &mut dyn Write, entries: &[Entry<'_>]) -> CliResult<()> {
    let refs: Vec<String> = entries.iter().map(listed_ref).collect();
    let width = refs.iter().map(|r| r.len()).max().unwrap_or(0);
    for (reference, entry) in refs.iter().zip(entries) {
        writeln!(out, "{reference:<width$}  {}", entry.task)?;
    }
    Ok(())
}

#[cfg(test)]
pub mod testing {
    use std::path::Path;

    use clap::Parser;

    use super::*;
    use crate::cli::{Cli, Command};

    /// The time of the tests in seconds after 1970-01-01 00:00 UTC. Only the
    /// differences between times matter in the tests.
    pub const NOW: i64 = 1_795_775_400;

    /// Runs one `cairn` command in the vault `dir` on 2026-11-27 at 10:30,
    /// with no editor. Returns the output without the codes in its
    /// references. [`without_codes`] removes the codes.
    pub fn cairn(dir: &Path, args: &[&str]) -> CliResult<String> {
        cairn_at(dir, args, NOW)
    }

    /// Runs one `cairn` command as [`cairn`] does, at the time `now` in
    /// seconds. The date and the time of day stay 2026-11-27 at 10:30.
    pub fn cairn_at(dir: &Path, args: &[&str], now: i64) -> CliResult<String> {
        run_at(dir, args, now).map(|output| without_codes(&output))
    }

    /// Runs one `cairn` command as [`cairn`] does, and returns the output
    /// as it is, with the codes in the references.
    pub fn cairn_exact(dir: &Path, args: &[&str]) -> CliResult<String> {
        run_at(dir, args, NOW)
    }

    /// Returns the output of a command without the code in the reference of
    /// each line: `todo:3:k7q  Call Bob` becomes `todo:3  Call Bob`. Most
    /// tests are about the text of the tasks. The tests of the codes use
    /// [`cairn_exact`].
    pub fn without_codes(output: &str) -> String {
        output
            .split_inclusive('\n')
            .map(line_without_code)
            .collect()
    }

    /// Removes the code from the first reference with a code in a line.
    fn line_without_code(line: &str) -> String {
        let mut offset = 0;
        for word in line.split(' ') {
            if let Ok(reference) = word.parse::<CheckedRef>()
                && reference.code.is_some()
            {
                let end = offset + word.len();
                return format!("{}{}{}", &line[..offset], reference.task, &line[end..]);
            }
            offset += word.len() + 1;
        }
        line.to_string()
    }

    fn run_at(dir: &Path, args: &[&str], now: i64) -> CliResult<String> {
        let mut argv = vec!["cairn"];
        argv.extend_from_slice(args);
        let cli =
            Cli::try_parse_from(argv).map_err(|error| CliError::Message(error.to_string()))?;
        let Command::Vault(command) = cli.command else {
            panic!("the tests run only the commands that work on a vault");
        };
        let mut out = Vec::new();
        let mut ctx = Ctx {
            storage: DirStorage::new(dir),
            clock: Clock {
                local: LocalTime::new(Date::new(2026, 11, 27).unwrap(), 10, 30).unwrap(),
                now,
            },
            editor: None,
            config: Config::default(),
            config_path: None,
            settings: Settings::default(),
            no_color: false,
            out: &mut out,
        };
        run(command, &mut ctx)?;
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
    fn the_archive_takes_no_new_task() {
        assert_eq!(parse_open_list("inbox").unwrap(), ListKind::Inbox);
        assert_eq!(parse_open_list("todo").unwrap(), ListKind::Todo);
        assert!(parse_open_list("done").is_err());
        // A project is a word in a task, not a list.
        let error = parse_open_list("kitchen").unwrap_err();
        assert!(error.to_string().contains("+kitchen"), "{error}");
    }

    #[test]
    fn the_grammar_refuses_a_bad_list_a_bad_task_and_line_zero() {
        let vault = tempfile::tempdir().unwrap();
        let dir = vault.path();
        std::fs::write(dir.join("todo.txt"), "one\ntwo\n").unwrap();
        for arguments in [
            vec!["task", "list", "-l", "kitchen"],
            vec!["task", "move", "todo:1", "kitchen"],
            vec!["task", "move", "todo", "done"],
            vec!["task", "move", "todo:0", "done"],
            vec!["task", "rm", "kitchen:1"],
            vec!["task", "edit", "todo:0"],
            vec!["pomo", "start", "todo:x"],
        ] {
            assert!(testing::cairn(dir, &arguments).is_err(), "{arguments:?}");
        }
        assert_eq!(testing::file(dir, "todo.txt"), "one\ntwo\n");
        // The same commands work with a list and a task that exist.
        assert_eq!(
            testing::cairn(dir, &["task", "list", "-l", "todo"]).unwrap(),
            "todo:1  one\ntodo:2  two\n"
        );
    }

    #[test]
    fn prints_the_skill() {
        let mut out = Vec::new();
        print_skill(&mut out).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert!(output.starts_with("---\nname: cairn\n"), "{output}");
        assert!(output.contains("cairn task add"), "{output}");
        assert!(output.contains("cairn note add"), "{output}");
    }
}
