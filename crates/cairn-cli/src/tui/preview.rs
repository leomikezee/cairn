//! The preview of a note from another program.
//!
//! A person can name a program in the config file, such as `bat`. The
//! interface runs the program on the file of the selected note and shows
//! what the program prints. The program must print and stop. A program that
//! waits for keys does not work in a pane.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ansi_to_tui::IntoText;
use ratatui::text::Line;

use crate::app::{command_line, CliResult};

/// The text in the command that stands for the path of the note.
const PATH_PLACEHOLDER: &str = "{path}";
/// The text in the command that stands for the number of columns of the
/// preview.
const WIDTH_PLACEHOLDER: &str = "{width}";
/// The environment variable that tells a program the number of columns.
/// Many programs wrap their lines to this width.
const COLUMNS_VARIABLE: &str = "COLUMNS";
/// The longest time that one run of the preview program can take. The
/// interface waits for the program, so a longer run would feel like a stop
/// of the interface.
const RUN_LIMIT: Duration = Duration::from_secs(3);
/// The time between two looks at a program that still runs.
const WAIT_STEP: Duration = Duration::from_millis(5);

/// The program and the arguments of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub program: String,
    pub arguments: Vec<String>,
}

/// Returns the program and the arguments for a command from the config
/// file. [`command_line`] splits the command into its words.
///
/// - `{path}` in a word becomes the path of the note. If no word has it,
///   the path is the last argument.
/// - `{width}` in a word becomes the number of columns of the preview.
///
/// Returns an error for a command without a word, and for a quote that
/// does not end.
pub fn invocation(command: &str, path: &str, width: u16) -> CliResult<Invocation> {
    // The interface shows the error after the name of the setting.
    let (program, words) = command_line("the value", command)?;
    let mut has_path = false;
    let mut arguments: Vec<String> = words
        .iter()
        .map(|word| {
            has_path |= word.contains(PATH_PLACEHOLDER);
            word.replace(PATH_PLACEHOLDER, path)
                .replace(WIDTH_PLACEHOLDER, &width.to_string())
        })
        .collect();
    if !has_path {
        arguments.push(path.to_string());
    }
    Ok(Invocation { program, arguments })
}

/// Returns the lines of some text that a program printed for a terminal.
/// The colors and the styles of the text come from its escape sequences.
pub fn lines_of(output: &[u8]) -> Result<Vec<Line<'static>>, String> {
    output
        .into_text()
        .map(|text| text.lines)
        .map_err(|error| format!("the output is not text for a terminal: {error}"))
}

/// Reads everything that a program writes to one of its outputs. The
/// reading runs beside the wait for the program, so that a program with a
/// long output does not stop at a full pipe.
fn read_all<R: Read + Send + 'static>(source: Option<R>) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut source) = source {
            // A read error leaves the bytes that came before it.
            let _ = source.read_to_end(&mut bytes);
        }
        bytes
    })
}

/// Runs the command on a file and returns the lines that it prints.
///
/// The interface waits for the program, so the program has a time limit.
/// After `limit`, the function stops the program and returns an error. A
/// program that never ends, such as one that waits for a key, therefore
/// cannot stop the interface for ever.
fn run(
    command: &str,
    file: &Path,
    width: u16,
    limit: Duration,
) -> Result<Vec<Line<'static>>, String> {
    let path = file.to_string_lossy();
    let invocation = invocation(command, &path, width).map_err(|error| error.to_string())?;
    let program = &invocation.program;
    let mut child = Command::new(program)
        .args(&invocation.arguments)
        .env(COLUMNS_VARIABLE, width.to_string())
        // The program gets no keys, so a program that asks for input stops
        // at once and does not hang the interface.
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= limit => {
                // Stop the program and collect it, so that no process stays
                // behind. The threads that read its output end with it.
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program} did not end after {} seconds. The program must print and stop.",
                    limit.as_secs()
                ));
            }
            Ok(None) => thread::sleep(WAIT_STEP),
            Err(error) => return Err(format!("cannot wait for {program}: {error}")),
        }
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    if !status.success() {
        let reason = String::from_utf8_lossy(&stderr);
        let reason = reason.lines().next().unwrap_or_default();
        return Err(format!("{program} failed ({status}): {reason}"));
    }
    lines_of(&stdout)
}

/// The note and the width of the last run, with the lines that the program
/// printed.
struct Cached {
    path: String,
    text: String,
    width: u16,
    lines: Vec<Line<'static>>,
}

/// Runs the preview command and keeps the result of the last run. The
/// interface draws the screen many times for one note, and the program runs
/// only when the note, its text, or the width of the preview changes.
pub struct Previewer {
    /// The command from the config file. `None` for the built-in preview.
    command: Option<String>,
    cached: Option<Cached>,
    /// The longest time that one run of the program can take.
    limit: Duration,
}

impl Previewer {
    pub fn new(command: Option<String>) -> Previewer {
        Previewer {
            limit: RUN_LIMIT,
            command,
            cached: None,
        }
    }

    /// Returns the lines of the preview of a note from the program.
    /// Returns `None` if the config file names no program. Then the
    /// interface shows its built-in preview.
    ///
    /// `root` is the vault folder, `path` is the path of the note in the
    /// vault, and `text` is the text of the note. If the program fails, the
    /// lines are the reason and then the plain text of the note.
    pub fn lines(
        &mut self,
        root: &Path,
        path: &str,
        text: &str,
        width: u16,
    ) -> Option<Vec<Line<'static>>> {
        let command = self.command.as_deref()?;
        let fresh = self.cached.as_ref().is_some_and(|cached| {
            cached.path == path && cached.text == text && cached.width == width
        });
        if !fresh {
            let result = run(command, &root.join(path), width, self.limit);
            let lines = result.unwrap_or_else(|reason| {
                let mut lines = vec![
                    Line::from(format!("preview_command: {reason}")),
                    Line::default(),
                ];
                lines.extend(text.lines().map(|line| Line::from(line.to_string())));
                lines
            });
            self.cached = Some(Cached {
                path: path.to_string(),
                text: text.to_string(),
                width,
                lines,
            });
        }
        self.cached.as_ref().map(|cached| cached.lines.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Modifier};

    fn words(invocation: &Invocation) -> Vec<&str> {
        std::iter::once(invocation.program.as_str())
            .chain(invocation.arguments.iter().map(String::as_str))
            .collect()
    }

    #[test]
    fn the_path_of_the_note_is_the_last_argument_or_takes_its_place() {
        let plain = invocation("bat --color=always --style=plain", "/v/notes/a.md", 60).unwrap();
        assert_eq!(
            words(&plain),
            vec!["bat", "--color=always", "--style=plain", "/v/notes/a.md"]
        );
        // A command can say where the path and the width go.
        let placed = invocation("tool --file={path} -w {width} --plain", "/v/a b.md", 72).unwrap();
        assert_eq!(
            words(&placed),
            vec!["tool", "--file=/v/a b.md", "-w", "72", "--plain"]
        );
        // The width alone does not take the place of the path.
        let width = invocation("tool --width {width}", "/v/a.md", 40).unwrap();
        assert_eq!(words(&width), vec!["tool", "--width", "40", "/v/a.md"]);
        // A quoted word keeps its spaces.
        let quoted = invocation("tool --title 'My note' {path}", "/v/a.md", 40).unwrap();
        assert_eq!(
            words(&quoted),
            vec!["tool", "--title", "My note", "/v/a.md"]
        );
        assert!(invocation("   ", "/v/a.md", 40).is_err());
        assert!(invocation("tool 'no end", "/v/a.md", 40).is_err());
    }

    #[test]
    fn the_escape_sequences_of_a_program_become_styles() {
        let lines = lines_of(b"\x1b[31mred\x1b[0m plain\n\x1b[1mbold\x1b[0m\n").unwrap();
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines[0].to_string(), "red plain");
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Red));
        assert_eq!(lines[1].to_string(), "bold");
        assert!(lines[1].spans[0]
            .style
            .add_modifier
            .contains(Modifier::BOLD));
    }

    #[test]
    fn without_a_command_the_interface_uses_its_own_preview() {
        let mut previewer = Previewer::new(None);
        assert!(previewer
            .lines(Path::new("/vault"), "notes/a.md", "text", 40)
            .is_none());
    }

    #[test]
    fn a_command_that_cannot_run_shows_the_reason_and_the_text() {
        let mut previewer = Previewer::new(Some("cairn-no-such-program --flag".to_string()));
        let lines = previewer
            .lines(Path::new("/vault"), "notes/a.md", "one\ntwo", 40)
            .unwrap();
        let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
        assert!(text[0].starts_with("preview_command: cannot run cairn-no-such-program"));
        assert_eq!(text[1..], ["", "one", "two"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_program_runs_again_only_when_the_note_or_the_width_changes() {
        let vault = tempfile::tempdir().unwrap();
        std::fs::create_dir(vault.path().join("notes")).unwrap();
        let file = vault.path().join("notes/a.md");
        std::fs::write(&file, "first\n").unwrap();
        // `cat` prints the file, so the result shows which run it is from.
        let mut previewer = Previewer::new(Some("cat".to_string()));
        let shown = |previewer: &mut Previewer, text: &str, width: u16| -> String {
            let lines = previewer
                .lines(vault.path(), "notes/a.md", text, width)
                .unwrap();
            lines
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(shown(&mut previewer, "first\n", 40), "first");
        // The file changes, and the interface does not know it yet. The
        // result of the last run stays.
        std::fs::write(&file, "second\n").unwrap();
        assert_eq!(shown(&mut previewer, "first\n", 40), "first");
        // The text of the note changes after a reload, so the program runs
        // again.
        assert_eq!(shown(&mut previewer, "second\n", 40), "second");
        // Another width runs the program again too.
        std::fs::write(&file, "third\n").unwrap();
        assert_eq!(shown(&mut previewer, "second\n", 60), "third");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_end_is_stopped_after_the_limit() {
        // The shell gets the path of the note as an argument and ignores it.
        let mut previewer = Previewer::new(Some("sh -c 'sleep 30'".to_string()));
        previewer.limit = Duration::from_millis(100);
        let started = Instant::now();
        let lines = previewer
            .lines(Path::new("/vault"), "notes/a.md", "one\ntwo", 40)
            .unwrap();
        // The interface gets its answer soon after the limit, and not after
        // the 30 seconds of the program.
        assert!(started.elapsed() < Duration::from_secs(10));
        let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
        assert!(
            text[0].starts_with("preview_command: sh did not end"),
            "{}",
            text[0]
        );
        // The pane still shows the text of the note.
        assert_eq!(text[1..], ["", "one", "two"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_long_output_does_not_stop_the_program() {
        // The output is larger than a pipe holds. The program can end only
        // if the interface reads the output while it waits.
        let command = "sh -c 'head -c 300000 /dev/zero | tr \"\\0\" a'";
        let mut previewer = Previewer::new(Some(command.to_string()));
        let lines = previewer
            .lines(Path::new("/vault"), "notes/a.md", "text", 40)
            .unwrap();
        let length: usize = lines.iter().map(|line| line.to_string().len()).sum();
        assert_eq!(length, 300_000);
    }
}
