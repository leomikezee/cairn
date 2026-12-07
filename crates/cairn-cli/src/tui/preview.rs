//! The preview of a note from another program.
//!
//! A person can name a program in the config file, such as `bat`. The
//! interface runs the program on the file of the selected note and shows
//! what the program prints. The program must print and stop. A program that
//! waits for keys does not work in a pane.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use ansi_to_tui::IntoText;
use lru::LruCache;
use ratatui::text::Line;

use crate::app::{CliResult, command_line};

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
/// The most bytes of one output of the preview program that the interface
/// keeps. A note preview is far smaller, so the limit only stops a program
/// that prints without end from filling the memory.
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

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
    let has_path = words.iter().any(|word| word.contains(PATH_PLACEHOLDER));
    let mut arguments: Vec<String> = words
        .iter()
        .map(|word| {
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

/// Reads what a program writes to one of its outputs, up to
/// [`MAX_OUTPUT`] bytes. The reading runs beside the wait for the program,
/// so that a program with a long output does not stop at a full pipe. The
/// bytes after the limit are read and dropped for the same reason.
///
/// The bytes come through a channel and not through `join`. A program can
/// start another program that keeps the output open after the first one
/// ends, and the caller must not wait for that for ever.
fn read_all<R: Read + Send + 'static>(source: Option<R>) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut source) = source {
            // A read error leaves the bytes that came before it.
            let _ = source.by_ref().take(MAX_OUTPUT).read_to_end(&mut bytes);
            let _ = io::copy(&mut source, &mut io::sink());
        }
        // The caller may have stopped waiting, so the send can fail.
        let _ = sender.send(bytes);
    });
    receiver
}

/// Returns the bytes of [`read_all`], or `None` if the output is still open
/// at `deadline`.
fn collect(output: &Receiver<Vec<u8>>, deadline: Instant) -> Option<Vec<u8>> {
    output
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()
}

/// Lets a program run in its own process group, so that a stop at the time
/// limit also stops the programs that it started.
fn own_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

/// Stops a program and every program in its process group, and collects
/// it, so that no process stays behind.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        // `own_group` made the group id the process id of the program. A
        // negative id sends the signal to the whole group.
        if let Ok(group) = i32::try_from(child.id()) {
            // SAFETY: `kill` only sends a signal. It reads no memory of
            // this process.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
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
    let mut child = own_group(&mut Command::new(program))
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
                // Stop the program and the programs that it started. The
                // threads that read its output end with them.
                stop(&mut child);
                return Err(format!(
                    "{program} did not end after {} seconds. The program must print and stop.",
                    limit.as_secs()
                ));
            }
            Ok(None) => thread::sleep(WAIT_STEP),
            Err(error) => return Err(format!("cannot wait for {program}: {error}")),
        }
    };
    // The program ended, but a program that it started can still hold the
    // output open. Wait for the output only until the time limit.
    let deadline = started + limit;
    let Some(stdout) = collect(&stdout, deadline) else {
        stop(&mut child);
        return Err(format!(
            "the output of {program} stayed open after {} seconds. The program must print and stop.",
            limit.as_secs()
        ));
    };
    let stderr = collect(&stderr, deadline).unwrap_or_default();
    if !status.success() {
        let reason = String::from_utf8_lossy(&stderr);
        let reason = reason.lines().next().unwrap_or_default();
        return Err(format!("{program} failed ({status}): {reason}"));
    }
    lines_of(&stdout)
}

/// The most previews that the cache keeps. Each one is a note at one width.
const CACHE_ENTRIES: usize = 64;
/// The most bytes of text that the cache keeps, over all its previews. The
/// newest preview stays even if it alone is larger.
const CACHE_BYTES: usize = 8 * 1024 * 1024;

/// What one preview was made from: the note, its text, and the width of
/// the pane. The text is kept as a hash, so that the cache does not hold a
/// second copy of every note. Two texts with the same 64-bit hash are so
/// unlikely that the cost of a wrong preview does not matter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: String,
    text: u64,
    width: u16,
}

impl Key {
    fn new(path: &str, text: &str, width: u16) -> Key {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        Key {
            path: path.to_string(),
            text: hasher.finish(),
            width,
        }
    }

    /// Returns true if the other key is the same note with the same text,
    /// at any width.
    fn same_note(&self, other: &Key) -> bool {
        self.path == other.path && self.text == other.text
    }
}

/// The lines of one preview, with their size in bytes for the limit of the
/// cache.
struct Entry {
    lines: Vec<Line<'static>>,
    bytes: usize,
}

impl Entry {
    fn new(key: &Key, lines: Vec<Line<'static>>) -> Entry {
        let text: usize = lines
            .iter()
            .flat_map(|line| &line.spans)
            .map(|span| span.content.len())
            .sum();
        Entry {
            bytes: text + key.path.len(),
            lines,
        }
    }
}

/// A run of the program in another thread.
struct Job {
    key: Key,
    result: Receiver<Vec<Line<'static>>>,
}

/// Runs the preview command and keeps its recent results.
///
/// The program runs in another thread, so that a slow program does not
/// stop the keys or the drawing. One run goes at a time. While it runs,
/// [`Previewer::lines`] returns what it has, and [`Previewer::poll`] says
/// when the run ended, so that the interface draws again and asks for the
/// preview of the note that is selected then. A note that a person passed
/// over meanwhile never gets a run.
///
/// The cache keeps the previews of the last notes, so that a person who
/// goes back to a note sees it at once. It has a limit of entries and of
/// bytes, so that it does not grow without end.
pub struct Previewer {
    /// The command from the config file. `None` for the built-in preview.
    command: Option<String>,
    cache: LruCache<Key, Entry>,
    /// The bytes of all the entries of the cache.
    bytes: usize,
    /// The most bytes that the cache keeps.
    budget: usize,
    /// The run that has not ended yet.
    job: Option<Job>,
    /// The longest time that one run of the program can take.
    limit: Duration,
}

impl Previewer {
    pub fn new(command: Option<String>) -> Previewer {
        Previewer::with_cache(command, CACHE_ENTRIES, CACHE_BYTES)
    }

    /// Returns a previewer with a cache of at most `entries` previews and
    /// `budget` bytes. The tests use small limits.
    fn with_cache(command: Option<String>, entries: usize, budget: usize) -> Previewer {
        let entries = NonZeroUsize::new(entries).unwrap_or(NonZeroUsize::MIN);
        Previewer {
            command,
            cache: LruCache::new(entries),
            bytes: 0,
            budget,
            job: None,
            limit: RUN_LIMIT,
        }
    }

    /// Sets the preview command after the config file changes. If the
    /// command changed, empties the cache and forgets the run that has not
    /// ended.
    pub fn set_command(&mut self, command: Option<String>) {
        if self.command != command {
            self.command = command;
            self.cache.clear();
            self.bytes = 0;
            self.job = None;
        }
    }

    /// Returns true while the program runs.
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Takes the result of the run, if the run ended. Returns true if it
    /// did, so that the interface draws the screen again.
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        match job.result.try_recv() {
            Err(TryRecvError::Empty) => false,
            // The thread ended without a result, which happens only if it
            // panicked. The next look at the note runs the program again.
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                true
            }
            Ok(lines) => {
                if let Some(job) = self.job.take() {
                    self.store(job.key, lines);
                }
                true
            }
        }
    }

    /// Puts a preview in the cache, and removes the oldest previews while
    /// the cache is over its limit of bytes.
    fn store(&mut self, key: Key, lines: Vec<Line<'static>>) {
        let entry = Entry::new(&key, lines);
        self.bytes += entry.bytes;
        // `push` returns the entry that the new one replaced, or the oldest
        // entry if the cache was full.
        if let Some((_, old)) = self.cache.push(key, entry) {
            self.bytes -= old.bytes;
        }
        while self.bytes > self.budget && self.cache.len() > 1 {
            match self.cache.pop_lru() {
                Some((_, old)) => self.bytes -= old.bytes,
                None => break,
            }
        }
    }

    /// Returns the lines of the preview of a note from the program.
    /// Returns `None` if the config file names no program, or while the
    /// program runs for a note that it has no preview of. Then the
    /// interface shows its built-in preview.
    ///
    /// While the program runs for a new width of the pane, the lines are
    /// the preview of the same note at the old width, so that the pane does
    /// not flicker while a person resizes the terminal.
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
        let command = self.command.clone()?;
        let key = Key::new(path, text, width);
        if let Some(entry) = self.cache.get(&key) {
            return Some(entry.lines.clone());
        }
        if self.job.is_none() {
            self.start(command, root.join(path), text.to_string(), key.clone());
        }
        self.cache
            .iter()
            .find(|(cached, _)| cached.same_note(&key))
            .map(|(_, entry)| entry.lines.clone())
    }

    /// Starts a run of the program in another thread.
    ///
    /// The interface does not wait for the thread when it quits. The
    /// thread stops the program after [`RUN_LIMIT`], so no run lasts long.
    fn start(&mut self, command: String, file: PathBuf, text: String, key: Key) {
        let (sender, result) = mpsc::channel();
        let (width, limit) = (key.width, self.limit);
        thread::spawn(move || {
            let lines = run(&command, &file, width, limit).unwrap_or_else(|reason| {
                let mut lines = vec![
                    Line::from(format!("preview_command: {reason}")),
                    Line::default(),
                ];
                lines.extend(text.lines().map(|line| Line::from(line.to_string())));
                lines
            });
            // The interface may have quit, and then nobody reads this.
            let _ = sender.send(lines);
        });
        self.job = Some(Job { key, result });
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
        assert!(
            lines[1].spans[0]
                .style
                .add_modifier
                .contains(Modifier::BOLD)
        );
    }

    /// Asks for the preview of a note, waits until the program ended, and
    /// asks again. The second answer comes from the cache.
    fn settled(
        previewer: &mut Previewer,
        root: &Path,
        path: &str,
        text: &str,
        width: u16,
    ) -> Option<Vec<Line<'static>>> {
        previewer.lines(root, path, text, width);
        let deadline = Instant::now() + Duration::from_secs(10);
        while previewer.busy() {
            assert!(Instant::now() < deadline, "the program did not end");
            thread::sleep(WAIT_STEP);
            previewer.poll();
        }
        previewer.lines(root, path, text, width)
    }

    fn joined(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn without_a_command_the_interface_uses_its_own_preview() {
        let mut previewer = Previewer::new(None);
        assert!(
            previewer
                .lines(Path::new("/vault"), "notes/a.md", "text", 40)
                .is_none()
        );
        assert!(!previewer.busy());
    }

    #[test]
    fn a_command_that_cannot_run_shows_the_reason_and_the_text() {
        let mut previewer = Previewer::new(Some("cairn-no-such-program --flag".to_string()));
        let lines = settled(
            &mut previewer,
            Path::new("/vault"),
            "notes/a.md",
            "one\ntwo",
            40,
        )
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
        let mut shown = |text: &str, width: u16| -> String {
            joined(&settled(&mut previewer, vault.path(), "notes/a.md", text, width).unwrap())
        };
        assert_eq!(shown("first\n", 40), "first");
        // The file changes, and the interface does not know it yet. The
        // result of the last run stays.
        std::fs::write(&file, "second\n").unwrap();
        assert_eq!(shown("first\n", 40), "first");
        // The text of the note changes after a reload, so the program runs
        // again.
        assert_eq!(shown("second\n", 40), "second");
        // Another width runs the program again too.
        std::fs::write(&file, "third\n").unwrap();
        assert_eq!(shown("second\n", 60), "third");
    }

    #[cfg(unix)]
    #[test]
    fn the_interface_does_not_wait_for_a_slow_program() {
        let vault = tempfile::tempdir().unwrap();
        std::fs::write(vault.path().join("a.md"), "slow\n").unwrap();
        // The shell gets the path of the note as `$0`.
        let command = "sh -c 'sleep 1; cat \"$0\"'";
        let mut previewer = Previewer::new(Some(command.to_string()));
        let root = vault.path();

        // The first look returns at once, without lines, so the interface
        // shows its built-in preview while the program runs.
        let started = Instant::now();
        assert!(previewer.lines(root, "a.md", "slow\n", 40).is_none());
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(previewer.busy());
        assert!(!previewer.poll());
        let lines = settled(&mut previewer, root, "a.md", "slow\n", 40).unwrap();
        assert_eq!(joined(&lines), "slow");

        // At a new width, the preview at the old width shows until the
        // program ends.
        let started = Instant::now();
        let lines = previewer.lines(root, "a.md", "slow\n", 60).unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(joined(&lines), "slow");
        assert!(previewer.busy());
    }

    #[cfg(unix)]
    #[test]
    fn the_cache_has_a_limit_of_entries_and_of_bytes() {
        let vault = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            std::fs::write(vault.path().join(name), "0123456789\n").unwrap();
        }
        let root = vault.path();
        let note = "0123456789\n";
        // Returns true if the preview of a note is in the cache: a look at
        // it then starts no run.
        let cached = |previewer: &mut Previewer, path: &str| {
            let hit = previewer.lines(root, path, note, 40).is_some() && !previewer.busy();
            settled(previewer, root, path, note, 40);
            hit
        };

        // Two entries: the third note pushes out the oldest one.
        let mut previewer = Previewer::with_cache(Some("cat".to_string()), 2, CACHE_BYTES);
        for path in ["a.md", "b.md", "c.md"] {
            settled(&mut previewer, root, path, note, 40);
        }
        assert!(cached(&mut previewer, "c.md"));
        assert!(cached(&mut previewer, "b.md"));
        assert!(!cached(&mut previewer, "a.md"));

        // Room for the bytes of one preview: each new note pushes out the
        // last one. The newest preview always stays.
        let mut previewer = Previewer::with_cache(Some("cat".to_string()), 64, 15);
        settled(&mut previewer, root, "a.md", note, 40);
        settled(&mut previewer, root, "b.md", note, 40);
        assert!(cached(&mut previewer, "b.md"));
        assert!(!cached(&mut previewer, "a.md"));
        assert!(previewer.bytes <= 15);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_end_is_stopped_after_the_limit() {
        // The shell gets the path of the note as an argument and ignores it.
        let mut previewer = Previewer::new(Some("sh -c 'sleep 30'".to_string()));
        previewer.limit = Duration::from_millis(100);
        let started = Instant::now();
        let lines = settled(
            &mut previewer,
            Path::new("/vault"),
            "notes/a.md",
            "one\ntwo",
            40,
        )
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
        let lines = settled(
            &mut previewer,
            Path::new("/vault"),
            "notes/a.md",
            "text",
            40,
        )
        .unwrap();
        let length: usize = lines.iter().map(|line| line.to_string().len()).sum();
        assert_eq!(length, 300_000);
    }
}
