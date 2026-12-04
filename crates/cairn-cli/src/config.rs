//! The config file and the choice of the vault folder.
//!
//! The config file is `cairn/config.toml` in the config directory of the
//! platform. On Linux, that directory is `~/.config`.
//!
//! `docs/command-reference.md` shows the file with every setting and its
//! default.
//!
//! `[tags]` names the keys of the tags that have a meaning. Each setting is
//! a list, so a person can add keys in another language.
//!
//! Each view of the tasks has the same two settings. No context and no tag
//! hides a task on its own. A context or a tag hides a task only when one
//! of these settings names it.

use std::fs;
use std::io::Write;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table};

use cairn_core::note::{NOTES_DIR, NOTE_DIRS, TEMPLATES_SUBDIR};
use cairn_core::pomodoro::Lengths;
use cairn_core::task::{
    CONTEXT_PREFIX, DEFAULT_DEFER_KEY, DEFAULT_DUE_KEY, DEFAULT_NOTE_KEY, DEFAULT_PRIORITY_KEY,
    DEFAULT_RECURRENCE_KEY, TAG_SEPARATOR,
};
use cairn_core::{Hide, ListKind, Rules, TagKeys};

use crate::app::{fail, CliError, CliResult};
use crate::tui::theme::{Theme, ThemeSettings};

/// The folder of Cairn in the config directory of the platform.
const CONFIG_DIR: &str = "cairn";
/// The name of the config file.
const CONFIG_FILE: &str = "config.toml";
/// The name of the setting of the config file for the vault folder.
const VAULT_SETTING: &str = "vault";
/// The environment variable that names the vault folder.
pub const VAULT_VARIABLE: &str = "CAIRN_VAULT";

/// Returns the folder for the state of this device, such as the pomodoro
/// timer that runs. The folder is outside the vault, so the state does not
/// sync. On Linux, the folder is `~/.local/state/cairn`. Returns `None` if
/// the platform has no folder for state or for local data.
pub fn state_dir() -> Option<PathBuf> {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|dir| dir.join(CONFIG_DIR))
}

/// The contexts and the tags that hide a task from one view when the config
/// file does not set them.
struct Defaults {
    contexts: &'static [&'static str],
    tags: &'static [&'static str],
}

/// `cairn task next` shows what you can do now. The view therefore hides a
/// task that waits for another person, a task with no commitment, and a
/// task with a defer date in the future.
const NEXT_DEFAULTS: Defaults = Defaults {
    contexts: &["waiting", "someday"],
    tags: &["t"],
};
/// `cairn task list` is the full view, so it hides nothing.
const LIST_DEFAULTS: Defaults = Defaults {
    contexts: &[],
    tags: &[],
};
/// `cairn task agenda` shows dates that you must meet. A due date on a task
/// with no commitment is not one. A waiting task and a deferred task still
/// have a due date to meet, so the agenda shows them.
const AGENDA_DEFAULTS: Defaults = Defaults {
    contexts: &["someday"],
    tags: &[],
};

/// The two settings of one view. A field that the config file does not set
/// is `None` and takes the default of the view.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The contexts that hide a task from the view, with or without the
    /// `@`.
    pub hide_contexts: Option<Vec<String>>,
    /// The keys of the tags that hide a task from the view, with or without
    /// the `:`. A tag with a date as its value hides the task until that
    /// date. A tag with any other value hides the task always.
    pub hide_tags: Option<Vec<String>>,
}

impl View {
    /// Returns the rules of the view for `cairn-core`.
    fn hide(&self, defaults: &Defaults) -> Hide {
        Hide {
            contexts: names(&self.hide_contexts, defaults.contexts)
                .iter()
                .map(|name| name.trim_start_matches(CONTEXT_PREFIX).to_string())
                .filter(|name| !name.is_empty())
                .collect(),
            tags: names(&self.hide_tags, defaults.tags)
                .iter()
                .map(|key| key.trim_end_matches(TAG_SEPARATOR).to_string())
                .filter(|key| !key.is_empty())
                .collect(),
        }
    }

    /// Returns the view with the default in every field that is not set.
    fn with_defaults(&self, defaults: &Defaults) -> View {
        View {
            hide_contexts: Some(names(&self.hide_contexts, defaults.contexts)),
            hide_tags: Some(names(&self.hide_tags, defaults.tags)),
        }
    }
}

/// Returns the names that a field sets, trimmed. Returns the defaults if the
/// field is not set.
fn names(field: &Option<Vec<String>>, defaults: &[&str]) -> Vec<String> {
    match field {
        Some(names) => names.iter().map(|name| name.trim().to_string()).collect(),
        None => defaults.iter().map(|name| name.to_string()).collect(),
    }
}

/// Returns a text without the spaces around it. Returns `None` if nothing
/// is left, because an empty setting means that the setting is off.
fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The keys of the tags that Cairn gives a meaning to. Each setting is a
/// list, so a person can add keys in another language, such as `截止` for
/// the due date. A setting that the config file leaves out takes the usual
/// key of todo.txt tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tags {
    /// The tags that hold the due date. The default is `due`.
    pub due: Vec<String>,
    /// The tags that hold the interval of a repeating task. The default is
    /// `rec`.
    pub rec: Vec<String>,
    /// The tags that hold the priority of a completed task. The default is
    /// `pri`.
    pub pri: Vec<String>,
    /// The tags that hold the id of the note of a task. The default is
    /// `note`.
    pub note: Vec<String>,
    /// The tags that hold a defer date. A repeating task moves these dates
    /// with its due date. The default is `t`. To hide a deferred task from
    /// a view, name the tag in `hide_tags` of that view too.
    pub defer: Vec<String>,
}

impl Default for Tags {
    fn default() -> Tags {
        let key = |default: &str| vec![default.to_string()];
        Tags {
            due: key(DEFAULT_DUE_KEY),
            rec: key(DEFAULT_RECURRENCE_KEY),
            pri: key(DEFAULT_PRIORITY_KEY),
            note: key(DEFAULT_NOTE_KEY),
            defer: key(DEFAULT_DEFER_KEY),
        }
    }
}

impl Tags {
    /// Returns the keys for `cairn-core`, without the `:`.
    fn keys(&self) -> TagKeys {
        let keys = |setting: &[String]| -> Vec<String> {
            setting
                .iter()
                .map(|key| key.trim().trim_end_matches(TAG_SEPARATOR).to_string())
                .filter(|key| !key.is_empty())
                .collect()
        };
        TagKeys {
            due: keys(&self.due),
            recurrence: keys(&self.rec),
            priority: keys(&self.pri),
            note: keys(&self.note),
            defer: keys(&self.defer),
        }
    }
}

/// The settings of the pomodoro timer. A setting that the config file
/// leaves out takes the value of the pomodoro technique.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pomo {
    /// The length of a work session in minutes. The default is 25. A
    /// length of 0 is not valid, so the type of each length refuses it when
    /// Cairn reads the file.
    pub work: NonZeroU32,
    /// The length of a short break in minutes. The default is 5.
    pub short_break: NonZeroU32,
    /// The length of a long break in minutes. The default is 15.
    pub long_break: NonZeroU32,
    /// A long break follows this number of work sessions. The default is 4.
    /// With 0, every break is short.
    pub long_break_every: u32,
    /// The command that `cairn pomo wait` runs at the end of a timer, for
    /// example `notify-send Cairn`. The message is its last argument. The
    /// default is an empty text, which runs no command.
    pub on_finish: String,
}

impl Default for Pomo {
    fn default() -> Pomo {
        let lengths = Lengths::default();
        // No default length is 0, so the other value is never used.
        let minutes = |length| NonZeroU32::new(length).unwrap_or(NonZeroU32::MIN);
        Pomo {
            work: minutes(lengths.work),
            short_break: minutes(lengths.short_break),
            long_break: minutes(lengths.long_break),
            long_break_every: lengths.long_break_every,
            on_finish: String::new(),
        }
    }
}

impl Pomo {
    /// Returns the length of each phase for `cairn-core`.
    fn lengths(&self) -> Lengths {
        Lengths {
            work: self.work.get(),
            short_break: self.short_break.get(),
            long_break: self.long_break.get(),
            long_break_every: self.long_break_every,
        }
    }
}

/// The settings of the calendar in the full-screen interface. A setting
/// that the config file leaves out takes its default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Calendar {
    /// True if the Agenda tab shows the 干支 calendar in place of the
    /// Gregorian month and year. The default is false.
    pub ganzhi: bool,
}

/// The settings of the full-screen interface. A setting that the config
/// file leaves out takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tui {
    /// True if the interface reads the mouse. The default is true. While
    /// the interface reads the mouse, the terminal selects text only with
    /// the Shift key held down.
    pub mouse: bool,
    /// True if the interface uses colors. The default is true. The
    /// `NO_COLOR` environment variable also turns the colors off.
    pub color: bool,
    /// The command that prints the preview of a note, such as
    /// `bat --color=always --style=plain --paging=never`. The interface
    /// runs it on the file of the selected note and shows what it prints.
    /// An empty value is the built-in preview, which shows the text of the
    /// note as it is in the file.
    pub preview_command: String,
    /// The colors of the interface: a preset, and the colors that the
    /// person changes. [`ThemeSettings`] names each setting and reads its
    /// value. A color is the name of one of the 16 colors of the terminal,
    /// a number from 0 to 255, or a color as `#rrggbb`.
    pub theme: ThemeSettings,
}

impl Default for Tui {
    fn default() -> Tui {
        Tui {
            mouse: true,
            color: true,
            preview_command: String::new(),
            theme: ThemeSettings::default(),
        }
    }
}

/// The text in a word of `line_arg` that becomes the line number.
pub const LINE_PLACEHOLDER: &str = "{line}";
/// The text in a word of `line_arg` that becomes the path of the file.
pub const FILE_PLACEHOLDER: &str = "{file}";
/// The character before a line number in the arguments of vi, vim, nano,
/// and emacs, as in `vim +3 todo.txt`.
const VI_LINE_PREFIX: char = '+';
/// The characters that start and end a placeholder.
const PLACEHOLDER_MARKS: [char; 2] = ['{', '}'];

/// The settings of the editor in `$VISUAL` or `$EDITOR`. A setting that the
/// config file leaves out takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    /// The arguments that open a file at a line. `{line}` is the line
    /// number and `{file}` is the path of the file. Without `{file}`, the
    /// path follows the arguments. The default is `+{line}`, which vi, vim,
    /// nano, emacs, micro, and kakoune read. Helix reads `{file}:{line}`,
    /// and VS Code reads `-g {file}:{line}`. An empty value opens the file
    /// at its start.
    pub line_arg: String,
}

impl Default for Editor {
    fn default() -> Editor {
        Editor {
            line_arg: format!("{VI_LINE_PREFIX}{LINE_PLACEHOLDER}"),
        }
    }
}

impl Editor {
    /// Returns an error if `line_arg` has a quote without its end, or a
    /// placeholder that Cairn does not know.
    fn check(&self) -> CliResult<()> {
        let invalid = || {
            fail(format!(
                "the config file is not valid: line_arg {:?} is not a list of arguments \
                 with {LINE_PLACEHOLDER} and {FILE_PLACEHOLDER}",
                self.line_arg
            ))
        };
        let Some(words) = shlex::split(&self.line_arg) else {
            return invalid();
        };
        for word in words {
            let rest = word
                .replace(LINE_PLACEHOLDER, "")
                .replace(FILE_PLACEHOLDER, "");
            if rest.contains(PLACEHOLDER_MARKS) {
                return invalid();
            }
        }
        Ok(())
    }
}

/// The config file. A setting that Cairn does not know is an error in
/// every table, so that a misspelled name does not go unnoticed.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The default vault folder.
    pub vault: Option<PathBuf>,
    /// The settings of the calendar.
    #[serde(default)]
    pub calendar: Calendar,
    /// The settings of the full-screen interface.
    #[serde(default)]
    pub tui: Tui,
    /// The settings of the pomodoro timer.
    #[serde(default)]
    pub pomo: Pomo,
    /// The settings of the editor.
    #[serde(default)]
    pub editor: Editor,
    /// The keys of the tags that have a meaning.
    #[serde(default)]
    pub tags: Tags,
    /// What `cairn task next` hides.
    #[serde(default)]
    pub next: View,
    /// What `cairn task list` hides.
    #[serde(default)]
    pub list: View,
    /// What `cairn task agenda` hides.
    #[serde(default)]
    pub agenda: View,
}

impl Config {
    /// Returns the rules that `cairn-core` applies to each view.
    pub fn rules(&self) -> Rules {
        Rules {
            next: self.next.hide(&NEXT_DEFAULTS),
            list: self.list.hide(&LIST_DEFAULTS),
            agenda: self.agenda.hide(&AGENDA_DEFAULTS),
            tags: self.tags.keys(),
        }
    }

    /// Returns true if the full-screen interface reads the mouse.
    pub fn mouse(&self) -> bool {
        self.tui.mouse
    }

    /// Returns true if the calendar shows the 干支 calendar.
    pub fn ganzhi(&self) -> bool {
        self.calendar.ganzhi
    }

    /// Returns the command that prints the preview of a note in the
    /// full-screen interface. Returns `None` for the built-in preview.
    pub fn preview_command(&self) -> Option<String> {
        non_empty(&self.tui.preview_command)
    }

    /// Returns the colors and the styles of the full-screen interface.
    /// `no_color` is true if the environment asks for no colors.
    pub fn theme(&self, no_color: bool) -> Theme {
        Theme::new(self.tui.color && !no_color, self.tui.theme.palette())
    }

    /// Returns the length of each pomodoro phase.
    pub fn lengths(&self) -> Lengths {
        self.pomo.lengths()
    }

    /// Returns the command that `cairn pomo wait` runs at the end of a
    /// timer.
    pub fn on_finish(&self) -> Option<String> {
        non_empty(&self.pomo.on_finish)
    }

    /// Returns the arguments that open a file at a line in the editor.
    pub fn line_arg(&self) -> String {
        self.editor.line_arg.trim().to_string()
    }

    /// Returns the config with the default in every setting that is not
    /// set. `cairn init` writes this config, so the file shows every setting
    /// that a person can change. Only the views can have a setting that is
    /// not set, because each view has its own defaults.
    pub fn with_defaults(self) -> Config {
        Config {
            next: self.next.with_defaults(&NEXT_DEFAULTS),
            list: self.list.with_defaults(&LIST_DEFAULTS),
            agenda: self.agenda.with_defaults(&AGENDA_DEFAULTS),
            ..self
        }
    }

    pub fn parse(text: &str) -> CliResult<Config> {
        let config: Config = toml::from_str(text)
            .map_err(|error| CliError::Message(format!("the config file is not valid: {error}")))?;
        config.editor.check()?;
        Ok(config)
    }

    pub fn to_text(&self) -> CliResult<String> {
        toml::to_string(self)
            .map_err(|error| CliError::Message(format!("cannot write the config file: {error}")))
    }
}

/// Returns the path of the config file. Returns `None` if the platform has
/// no config directory.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Reads a config file from `path`. Returns the default config if the file
/// does not exist.
pub fn load(path: &Path) -> CliResult<Config> {
    match fs::read_to_string(path) {
        Ok(text) => Config::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(error.into()),
    }
}

/// Returns the vault folder. The `--vault` option and the `CAIRN_VAULT`
/// variable come first, and the config file comes second.
pub fn resolve_vault(option: Option<PathBuf>, config: &Config) -> CliResult<PathBuf> {
    let Some(vault) = option.or_else(|| config.vault.clone()) else {
        return fail(format!(
            "no vault is set. Run `cairn init <folder>`, or set {VAULT_VARIABLE}."
        ));
    };
    if !vault.is_dir() {
        return fail(format!(
            "the vault folder {} does not exist. Run `cairn init {}`.",
            vault.display(),
            vault.display()
        ));
    }
    Ok(vault)
}

/// Creates the files and the folders of a vault in `folder`: the three todo
/// lists, `notes/`, `journal/`, and `notes/templates/`. Keeps every file
/// that already exists. Returns the names of the files and the folders that
/// this call created.
pub fn create_vault(folder: &Path) -> CliResult<Vec<String>> {
    fs::create_dir_all(folder)?;
    let mut created = Vec::new();
    for kind in ListKind::ALL {
        let name = kind.file_name();
        let path = folder.join(name);
        if !path.exists() {
            fs::write(&path, "")?;
            created.push(name.to_string());
        }
    }
    for name in NOTE_DIRS {
        let path = folder.join(name);
        if !path.exists() {
            fs::create_dir_all(&path)?;
            created.push(format!("{name}{MAIN_SEPARATOR}"));
        }
    }
    let templates = folder.join(NOTES_DIR).join(TEMPLATES_SUBDIR);
    if !templates.exists() {
        fs::create_dir_all(&templates)?;
        created.push(format!(
            "{NOTES_DIR}{MAIN_SEPARATOR}{TEMPLATES_SUBDIR}{MAIN_SEPARATOR}"
        ));
    }
    Ok(created)
}

/// Copies into `target` each setting of `defaults` that `target` does not
/// have. A setting that `target` has keeps its value, its comments, and its
/// place.
fn add_missing(target: &mut Table, defaults: &Table) {
    for (key, item) in defaults.iter() {
        if !target.contains_key(key) {
            target.insert(key, item.clone());
            continue;
        }
        let existing = target.get_mut(key).and_then(Item::as_table_mut);
        if let (Some(existing), Some(table)) = (existing, item.as_table()) {
            add_missing(existing, table);
        }
    }
}

/// Returns the text of the config file for the vault in `folder`. `text` is
/// the config file as it is now, or an empty text if there is none.
///
/// The result has the path of the folder and every setting with its value.
/// The function edits `text` and does not write a new file from the parsed
/// settings, so the comments, the order, and the values in `text` stay.
fn config_text(text: &str, folder: &Path) -> CliResult<String> {
    let Some(folder_text) = folder.to_str() else {
        return fail(format!(
            "the path {} is not valid UTF-8, so the config file cannot hold it",
            folder.display()
        ));
    };
    let complete = Config::parse(text)?.with_defaults().to_text()?;
    let invalid = |error| CliError::Message(format!("the config file is not valid: {error}"));
    let complete: DocumentMut = complete.parse().map_err(invalid)?;
    let mut document: DocumentMut = text.parse().map_err(invalid)?;
    add_missing(document.as_table_mut(), complete.as_table());
    document[VAULT_SETTING] = toml_edit::value(folder_text);
    Ok(document.to_string())
}

/// Creates the vault in a folder and writes the config file. The config
/// file gets the path of the folder and every setting with its value. A
/// setting that the file already has keeps its value and its comments.
pub fn init(path: Option<PathBuf>, out: &mut dyn Write) -> CliResult<()> {
    let folder = match path {
        Some(path) => path,
        None => std::env::current_dir()?,
    };
    // Do every check before the first change, so that a typo in the config
    // file or a folder name that the file cannot hold does not leave a
    // vault behind without a config file that names it.
    let Some(config_file) = config_path() else {
        return fail(format!(
            "this platform has no config directory. Set {VAULT_VARIABLE}."
        ));
    };
    let text = match fs::read_to_string(&config_file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    Config::parse(&text)?;
    if folder.to_str().is_none() {
        return fail(format!(
            "the path {} is not valid UTF-8, so the config file cannot hold it",
            folder.display()
        ));
    }

    let created = create_vault(&folder)?;
    let folder = folder.canonicalize()?;
    let text = config_text(&text, &folder)?;
    if let Some(parent) = config_file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&config_file, text)?;

    writeln!(out, "vault: {}", folder.display())?;
    for name in &created {
        writeln!(out, "created: {name}")?;
    }
    writeln!(out, "config: {}", config_file.display())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::{Palette, Preset};

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn the_config_text_round_trips() {
        let config = Config {
            vault: Some(PathBuf::from("/home/you/vault")),
            ..Config::default()
        }
        .with_defaults();
        let text = config.to_text().unwrap();
        assert!(text.starts_with("vault = \"/home/you/vault\"\n"), "{text}");
        // The written file shows every setting of every view.
        for part in [
            "[calendar]",
            "ganzhi = false",
            "[tags]",
            "due = [\"due\"]",
            "rec = [\"rec\"]",
            "pri = [\"pri\"]",
            "note = [\"note\"]",
            "defer = [\"t\"]",
            "[tui]",
            "mouse = true",
            "color = true",
            "preview_command = \"\"",
            "[pomo]",
            "work = 25",
            "long_break_every = 4",
            "on_finish = \"\"",
            "[editor]",
            "line_arg = \"+{line}\"",
            "[next]",
            "[list]",
            "[agenda]",
            "hide_contexts",
            "hide_tags",
        ] {
            assert!(text.contains(part), "{part} is missing from:\n{text}");
        }
        // Without a preset, the colors are the colors of the terminal. The
        // file names no preset and no color, so that a preset that a person
        // adds later changes every color.
        assert!(!text.contains("preset"), "{text}");
        assert!(!text.contains("project = "), "{text}");
        assert_eq!(Config::parse(&text).unwrap(), config);
    }

    #[test]
    fn a_config_without_settings_takes_the_defaults() {
        for text in ["", "vault = \"/v\"\n", "[next]\n"] {
            let rules = Config::parse(text).unwrap().rules();
            assert_eq!(
                rules.next.contexts,
                strings(&["waiting", "someday"]),
                "{text:?}"
            );
            assert_eq!(rules.next.tags, strings(&["t"]), "{text:?}");
            assert!(rules.list.contexts.is_empty(), "{text:?}");
            assert!(rules.list.tags.is_empty(), "{text:?}");
            assert_eq!(rules.agenda.contexts, strings(&["someday"]), "{text:?}");
            assert!(rules.agenda.tags.is_empty(), "{text:?}");
        }
        assert!(Config::parse("vault = 3").is_err());
    }

    #[test]
    fn the_preview_command_comes_from_the_config() {
        // Without the setting, and with an empty setting, the interface
        // uses its built-in preview.
        assert_eq!(Config::parse("").unwrap().preview_command(), None);
        let empty = Config::parse("[tui]\npreview_command = \"  \"\n").unwrap();
        assert_eq!(empty.preview_command(), None);
        let bat = Config::parse("[tui]\npreview_command = \" bat --color=always \"\n").unwrap();
        assert_eq!(
            bat.preview_command(),
            Some("bat --color=always".to_string())
        );
    }

    #[test]
    fn the_theme_comes_from_the_config_and_the_environment() {
        let default = Theme::default();
        let plain = Theme::new(false, Palette::default());
        let theme = |text: &str, no_color: bool| Config::parse(text).unwrap().theme(no_color);
        assert_eq!(theme("", false), default);
        assert_eq!(theme("[tui]\nmouse = false\n", false), default);
        // The setting and the environment each turn the colors off.
        assert_eq!(theme("[tui]\ncolor = false\n", false), plain);
        assert_eq!(theme("", true), plain);

        // Each color can change alone. A person can also give a setting
        // the color of another one. Light green is the default color of
        // the timer in a break.
        let custom = theme(
            "[tui.theme]\nproject = \"lightgreen\"\npriority_a = \"#ff0080\"\n",
            false,
        );
        let palette = Palette {
            project: ratatui::style::Color::LightGreen,
            priority_a: ratatui::style::Color::Rgb(255, 0, 128),
            ..Palette::default()
        };
        assert_eq!(custom, Theme::new(true, palette));

        // A value that is not a color is an error of the config file. The
        // error has the value and says what a color is.
        let error = Config::parse("[tui.theme]\nnote = \"bluish\"\n").unwrap_err();
        let message = error.to_string();
        assert!(message.contains("\"bluish\" is not a color"), "{message}");
        // A setting that is not a color of the theme is an error too.
        assert!(Config::parse("[tui.theme]\nnotes = \"blue\"\n").is_err());

        // The written file has each color that the table sets, as the text
        // that a person types. The other colors come from the preset.
        let text = Config::parse("[tui.theme]\nproject = \"LightGreen\"\n")
            .unwrap()
            .to_text()
            .unwrap();
        assert!(text.contains("project = \"lightgreen\""), "{text}");
        assert!(!text.contains("weekday"), "{text}");
    }

    #[test]
    fn the_preset_gives_the_colors_and_a_setting_changes_one() {
        let theme = |text: &str| Config::parse(text).unwrap().theme(false);
        for (name, preset) in [
            ("catppuccin-latte", Preset::CatppuccinLatte),
            ("catppuccin-frappe", Preset::CatppuccinFrappe),
            ("catppuccin-macchiato", Preset::CatppuccinMacchiato),
            ("catppuccin-mocha", Preset::CatppuccinMocha),
            ("solarized-dark", Preset::SolarizedDark),
            ("solarized-light", Preset::SolarizedLight),
            ("gruvbox-dark", Preset::GruvboxDark),
            ("gruvbox-light", Preset::GruvboxLight),
            ("nord", Preset::Nord),
            ("dracula", Preset::Dracula),
        ] {
            let text = format!("[tui.theme]\npreset = \"{name}\"\n");
            assert_eq!(theme(&text), Theme::new(true, preset.palette()), "{name}");
        }
        // A color of the table wins over the color of the preset.
        let custom = theme("[tui.theme]\npreset = \"nord\"\nproject = \"red\"\n");
        let palette = Palette {
            project: ratatui::style::Color::Red,
            ..Preset::Nord.palette()
        };
        assert_eq!(custom, Theme::new(true, palette));
        // Without colors, a preset changes nothing.
        let plain = Config::parse("[tui]\ncolor = false\n[tui.theme]\npreset = \"nord\"\n")
            .unwrap()
            .theme(false);
        assert_eq!(plain, Theme::new(false, Preset::Nord.palette()));
        // A preset that does not exist is an error, and it names the
        // presets.
        let error = Config::parse("[tui.theme]\npreset = \"solarized\"\n")
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("solarized-dark") && error.contains("dracula"),
            "{error}"
        );
    }

    #[test]
    fn the_mouse_is_on_unless_the_config_turns_it_off() {
        assert!(Config::parse("").unwrap().mouse());
        assert!(Config::parse("[tui]\n").unwrap().mouse());
        assert!(Config::parse("[tui]\nmouse = true\n").unwrap().mouse());
        assert!(!Config::parse("[tui]\nmouse = false\n").unwrap().mouse());
    }

    #[test]
    fn the_ganzhi_calendar_is_off_unless_the_config_turns_it_on() {
        assert!(!Config::parse("").unwrap().ganzhi());
        assert!(!Config::parse("[calendar]\n").unwrap().ganzhi());
        assert!(!Config::parse("[calendar]\nganzhi = false\n")
            .unwrap()
            .ganzhi());
        assert!(Config::parse("[calendar]\nganzhi = true\n")
            .unwrap()
            .ganzhi());
        // The calendar table has only the setting that Cairn knows.
        assert!(Config::parse("[calendar]\nlunar = true\n").is_err());
    }

    #[test]
    fn pomodoro_settings_come_from_the_config() {
        let default = Config::parse("").unwrap();
        assert_eq!(default.lengths(), Lengths::default());
        assert_eq!(default.on_finish(), None);

        let text = "[pomo]\n\
                    work = 50\n\
                    long_break_every = 0\n\
                    on_finish = \" notify-send Cairn \"\n";
        let config = Config::parse(text).unwrap();
        let lengths = config.lengths();
        assert_eq!(lengths.work, 50);
        assert_eq!(lengths.long_break_every, 0);
        // The setting that the file leaves out keeps its default.
        assert_eq!(lengths.short_break, 5);
        assert_eq!(lengths.long_break, 15);
        assert_eq!(config.on_finish(), Some("notify-send Cairn".to_string()));
    }

    #[test]
    fn the_line_argument_of_the_editor_comes_from_the_config() {
        assert_eq!(Config::parse("").unwrap().line_arg(), "+{line}");
        let helix = Config::parse("[editor]\nline_arg = \" {file}:{line} \"\n").unwrap();
        assert_eq!(helix.line_arg(), "{file}:{line}");
        let code = Config::parse("[editor]\nline_arg = \"-g '{file}:{line}'\"\n").unwrap();
        assert_eq!(code.line_arg(), "-g '{file}:{line}'");
        // An empty value opens the file at its start.
        assert_eq!(
            Config::parse("[editor]\nline_arg = \"\"\n")
                .unwrap()
                .line_arg(),
            ""
        );
        // A placeholder that Cairn does not know, and a quote without its
        // end, are errors of the config file.
        for value in ["+{row}", "{file}:{line", "'+{line}"] {
            let text = format!("[editor]\nline_arg = \"{value}\"\n");
            let error = Config::parse(&text).unwrap_err().to_string();
            assert!(
                error.starts_with("the config file is not valid: line_arg"),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn a_length_of_zero_minutes_is_not_valid() {
        for setting in ["work", "short_break", "long_break"] {
            let text = format!("[pomo]\n{setting} = 0\n");
            let error = Config::parse(&text).unwrap_err().to_string();
            assert!(error.starts_with("the config file is not valid"), "{error}");
        }
    }

    #[test]
    fn a_setting_that_cairn_does_not_know_is_not_valid() {
        for text in [
            "[pomodoro]\nwork = 50\n",
            "[pomo]\nlength = 50\n",
            "valt = \"/x\"\n",
        ] {
            let error = Config::parse(text).unwrap_err().to_string();
            assert!(error.starts_with("the config file is not valid"), "{error}");
        }
    }

    #[test]
    fn init_keeps_the_comments_and_the_values_of_the_config_file() {
        let before = "# My settings.\n\
                      vault = \"/old/vault\"\n\
                      \n\
                      [pomo]\n\
                      # Long sessions.\n\
                      work = 50\n\
                      \n\
                      [next]\n\
                      hide_contexts = [\"waiting\"] # No someday list.\n";
        let after = config_text(before, Path::new("/new/vault")).unwrap();
        for part in [
            "# My settings.\nvault = \"/new/vault\"\n",
            "[pomo]\n# Long sessions.\nwork = 50\n",
            "hide_contexts = [\"waiting\"] # No someday list.\n",
            // The settings that the file did not have get their defaults.
            "short_break = 5\n",
            "hide_tags = [\"t\"]\n",
            "[agenda]\n",
        ] {
            assert!(after.contains(part), "{part:?} is not in:\n{after}");
        }
        assert!(!after.contains("/old/vault"), "{after}");
        // The new text is a valid config file with the same values.
        let config = Config::parse(&after).unwrap();
        assert_eq!(config.vault, Some(PathBuf::from("/new/vault")));
        assert_eq!(config.lengths().work, 50);
        assert_eq!(config.rules().next.contexts, strings(&["waiting"]));
        // A second run changes nothing.
        assert_eq!(config_text(&after, Path::new("/new/vault")).unwrap(), after);
    }

    #[test]
    fn init_writes_every_setting_when_no_config_file_exists() {
        let text = config_text("", Path::new("/home/you/vault")).unwrap();
        let expected = Config {
            vault: Some(PathBuf::from("/home/you/vault")),
            ..Config::default()
        }
        .with_defaults();
        assert_eq!(Config::parse(&text).unwrap(), expected);
        assert!(text.starts_with("vault = \"/home/you/vault\"\n"), "{text}");
    }

    #[test]
    fn tag_keys_come_from_the_config() {
        let default = Config::parse("").unwrap().rules().tags;
        assert_eq!(default, TagKeys::default());

        let text = "[tags]\n\
                    due = [\"截止\", \"due:\"]\n\
                    rec = [\" 重复 \"]\n\
                    pri = []\n";
        let keys = Config::parse(text).unwrap().rules().tags;
        assert_eq!(keys.due, strings(&["截止", "due"]));
        assert_eq!(keys.recurrence, strings(&["重复"]));
        // An empty list turns the meaning off.
        assert!(keys.priority.is_empty());
        // The setting that the file leaves out keeps its default.
        assert_eq!(keys.note, strings(&["note"]));
        assert_eq!(keys.defer, strings(&["t"]));

        // The defer tags come from `[tags]`, and not from the tags that a
        // view hides.
        let text = "[tags]\n\
                    defer = [\"start:\", \"t\"]\n\
                    [next]\n\
                    hide_tags = []\n";
        let rules = Config::parse(text).unwrap().rules();
        assert_eq!(rules.tags.defer, strings(&["start", "t"]));
        assert!(rules.next.tags.is_empty());
    }

    #[test]
    fn each_setting_of_each_view_can_change_alone() {
        let text = "[next]\n\
                    hide_contexts = [\"@blocked\", \" later \", \"\"]\n\
                    [list]\n\
                    hide_tags = [\"start:\", \"hidden\"]\n\
                    [agenda]\n\
                    hide_contexts = []\n";
        let rules = Config::parse(text).unwrap().rules();
        // A name can have the `@` or the `:`, and spaces around it.
        assert_eq!(rules.next.contexts, strings(&["blocked", "later"]));
        // The setting that the file leaves out keeps its default.
        assert_eq!(rules.next.tags, strings(&["t"]));
        assert!(rules.list.contexts.is_empty());
        assert_eq!(rules.list.tags, strings(&["start", "hidden"]));
        // An empty list hides nothing.
        assert!(rules.agenda.contexts.is_empty());
        assert!(rules.agenda.tags.is_empty());
    }

    #[test]
    fn creates_the_lists_and_the_note_folders_once() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("vault");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("todo.txt"), "Keep me\n").unwrap();

        let created = create_vault(&folder).unwrap();
        assert_eq!(
            created,
            vec![
                "inbox.txt".to_string(),
                "done.txt".to_string(),
                format!("notes{MAIN_SEPARATOR}"),
                format!("journal{MAIN_SEPARATOR}"),
                format!("notes{MAIN_SEPARATOR}templates{MAIN_SEPARATOR}"),
            ]
        );
        for name in ["inbox.txt", "done.txt"] {
            assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), "");
        }
        assert!(folder.join("notes").is_dir());
        assert!(folder.join("journal").is_dir());
        assert!(folder.join("notes").join("templates").is_dir());
        // A file that exists keeps its contents.
        assert_eq!(
            std::fs::read_to_string(folder.join("todo.txt")).unwrap(),
            "Keep me\n"
        );
        // A second call creates nothing.
        assert!(create_vault(&folder).unwrap().is_empty());
    }

    #[test]
    fn the_vault_option_must_be_an_existing_folder() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            resolve_vault(Some(folder.path().to_path_buf()), &Config::default()).unwrap(),
            folder.path()
        );
        let missing = folder.path().join("missing");
        let error = resolve_vault(Some(missing), &Config::default()).unwrap_err();
        assert!(error.to_string().contains("does not exist"), "{error}");

        assert!(resolve_vault(None, &Config::default()).is_err());
        let configured = Config {
            vault: Some(folder.path().to_path_buf()),
            ..Config::default()
        };
        assert_eq!(resolve_vault(None, &configured).unwrap(), folder.path());
    }
}
