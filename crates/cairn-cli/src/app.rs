//! The parts that the commands and the full-screen interface share: the
//! context of one run, the error type, and the names of lists and tasks.

use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cairn_core::pomodoro::Lengths;
use cairn_core::vault::{DONE_NAME, INBOX_NAME, TODO_NAME};
use cairn_core::{CheckedRef, Date, DirStorage, Entry, ListKind, Rules, TaskRef};

use crate::cli::Command;
use crate::tui::theme::Theme;

/// Everything that a command needs from outside `cairn-core`. Tests supply
/// a fixed date and a buffer for the output.
pub struct Ctx<'a> {
    pub storage: DirStorage,
    pub today: Date,
    pub hour: u32,
    pub minute: u32,
    /// The editor command, from `$VISUAL` or `$EDITOR`.
    pub editor: Option<String>,
    /// The arguments that open a file at a line in the editor, from the
    /// `[editor]` table of the config file.
    pub line_arg: String,
    /// The path of the config file (`config.toml`). `None` if the platform
    /// has no config directory.
    pub config_path: Option<PathBuf>,
    /// True if `NO_COLOR` is set in the environment.
    pub no_color: bool,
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
    /// True if the calendar of the full-screen interface shows 干支, from
    /// the `[calendar]` table of the config file.
    pub ganzhi: bool,
    /// The colors and the styles of the full-screen interface, from the
    /// `[tui]` table of the config file and the environment.
    pub theme: Theme,
    /// The command that prints the preview of a note in the full-screen
    /// interface, from the `[tui]` table of the config file.
    pub preview_command: Option<String>,
    pub out: &'a mut dyn Write,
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

/// The text between the words of a task, a title, or a query.
const WORD_SEPARATOR: &str = " ";

/// Joins the words of a command line into one text.
pub fn join_words(words: &[String]) -> String {
    words.join(WORD_SEPARATOR)
}

pub fn fail<T>(message: impl Into<String>) -> CliResult<T> {
    Err(CliError::Message(message.into()))
}

/// Splits a command from a setting or from an environment variable into
/// the program and its arguments. `name` is the name of the setting, for
/// the error message.
///
/// The words follow the quoting rules of a shell, so a quoted argument can
/// contain spaces, as in `notify-send "Cairn timer"`. Cairn runs the
/// program directly and not in a shell, so a pipe or a variable has no
/// meaning. Returns an error for a command without a word, and for a quote
/// that does not end.
pub fn command_line(name: &str, command: &str) -> CliResult<(String, Vec<String>)> {
    let mut words = shlex::split(command).unwrap_or_default().into_iter();
    match words.next() {
        Some(program) => Ok((program, words.collect())),
        None => fail(format!(
            "{name} is not a command: {command:?}. A command is a program and its arguments, \
             and each quote needs its end."
        )),
    }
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

/// Returns the list for a new task: `inbox` or `todo`. The archive takes
/// only completed tasks, and `cairn task move` completes a task that it
/// moves there. The command-line grammar calls this function for the
/// `--list` option of the commands that add tasks.
pub fn parse_open_list(name: &str) -> CliResult<ListKind> {
    match name.parse::<ListKind>()? {
        ListKind::Done => fail(format!(
            "a new task goes to {INBOX_NAME} or {TODO_NAME}, not to {DONE_NAME}. \
             `cairn task move TASK {DONE_NAME}` completes a task."
        )),
        kind => Ok(kind),
    }
}

/// Returns the date for a text that a person typed, in the form
/// `YYYY-MM-DD`. The command-line grammar calls this function for an
/// argument that is a day.
pub fn parse_date(text: &str) -> CliResult<Date> {
    match Date::parse(text) {
        Some(date) => Ok(date),
        None => fail(format!(
            "{text:?} is not a date. Write YYYY-MM-DD, such as 2026-11-27."
        )),
    }
}

/// Returns the reference of a task in the form `LIST:LINE`, such as
/// `todo:3`. [`TaskRef`] has the form.
pub fn task_ref(kind: &ListKind, index: usize) -> String {
    let list = *kind;
    TaskRef { list, index }.to_string()
}

/// Returns the reference of a task as a command prints it, with the code of
/// its line: `todo:3:k7q`. A later command that gets this reference acts
/// only if the line did not change. The full-screen interface shows
/// [`task_ref`] instead, because it keeps its own rows current.
pub fn listed_ref(entry: &Entry<'_>) -> String {
    CheckedRef::of(*entry.list, entry.index, entry.task).to_string()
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
    use crate::cli::Cli;

    /// The time of the tests in seconds after 1970-01-01 00:00 UTC. Only the
    /// differences between times matter in the tests.
    pub const NOW: i64 = 1_795_775_400;
    /// The folder in the test vault for the state of the device. A name
    /// that starts with a dot is not part of the vault.
    const STATE_DIR: &str = ".cairn-state";

    /// Runs one `cairn` command in the vault `dir` on 2026-11-27 at 10:30,
    /// with no editor. Returns the output without the codes in its
    /// references, see [`without_codes`].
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
            if let Ok(reference) = word.parse::<CheckedRef>() {
                if reference.code.is_some() {
                    let end = offset + word.len();
                    return format!("{}{}{}", &line[..offset], reference.task, &line[end..]);
                }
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
        let mut out = Vec::new();
        let config = crate::config::Config::default();
        let mut ctx = Ctx {
            storage: DirStorage::new(dir),
            today: Date::new(2026, 11, 27).unwrap(),
            hour: 10,
            minute: 30,
            editor: None,
            line_arg: config.line_arg(),
            config_path: None,
            no_color: false,
            rules: Rules::standard(),
            now,
            state_dir: dir.join(STATE_DIR),
            lengths: Lengths::default(),
            on_finish: None,
            mouse: false,
            ganzhi: false,
            theme: Theme::default(),
            preview_command: None,
            out: &mut out,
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
    fn a_command_splits_into_a_program_and_arguments() {
        let words = |command| command_line("on_finish", command).unwrap();
        assert_eq!(words("bat"), ("bat".to_string(), Vec::new()));
        assert_eq!(
            words("code --wait"),
            ("code".to_string(), vec!["--wait".to_string()])
        );
        // A quoted argument keeps its spaces, and so does a quoted program.
        assert_eq!(
            words("notify-send 'Cairn timer' \"is over\""),
            (
                "notify-send".to_string(),
                vec!["Cairn timer".to_string(), "is over".to_string()]
            )
        );
        assert_eq!(
            words("'/opt/my editor/bin/edit' -w"),
            (
                "/opt/my editor/bin/edit".to_string(),
                vec!["-w".to_string()]
            )
        );
        // No word and a quote without its end are errors that name the
        // setting.
        for command in ["", "   ", "notify-send 'Cairn"] {
            let error = command_line("on_finish", command).unwrap_err();
            assert!(error.to_string().starts_with("on_finish is not"), "{error}");
        }
    }

    #[test]
    fn prints_the_skill() {
        let vault = tempfile::tempdir().unwrap();
        let output = testing::cairn(vault.path(), &["skill"]).unwrap();
        assert!(output.starts_with("---\nname: cairn\n"), "{output}");
        assert!(output.contains("cairn task add"), "{output}");
        assert!(output.contains("cairn note add"), "{output}");
    }
}
