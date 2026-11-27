//! The config file and the choice of the vault folder.
//!
//! The config file is `cairn/config.toml` in the config directory of the
//! platform. On Linux, that directory is `~/.config`.
//!
//! ```toml
//! vault = "/home/you/vault"
//!
//! [tags]
//! due = ["due"]
//! rec = ["rec"]
//! pri = ["pri"]
//! note = ["note"]
//!
//! [tui]
//! mouse = true
//!
//! [pomo]
//! work = 25
//! short_break = 5
//! long_break = 15
//! long_break_every = 4
//! on_finish = ""
//!
//! [next]
//! hide_contexts = ["waiting", "someday"]
//! hide_tags = ["t"]
//!
//! [list]
//! hide_contexts = []
//! hide_tags = []
//!
//! [agenda]
//! hide_contexts = ["someday"]
//! hide_tags = []
//! ```
//!
//! `[tags]` names the keys of the tags that have a meaning. Each setting is
//! a list, so a person can add keys in another language.
//!
//! Each view of the tasks has the same two settings. No context and no tag
//! hides a task on its own. These settings are the only place that makes
//! one do so.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use serde::{Deserialize, Serialize};

use cairn_core::note::NOTE_DIRS;
use cairn_core::pomodoro::Lengths;
use cairn_core::task::{
    CONTEXT_PREFIX, DEFAULT_DUE_KEY, DEFAULT_NOTE_KEY, DEFAULT_PRIORITY_KEY,
    DEFAULT_RECURRENCE_KEY, TAG_SEPARATOR,
};
use cairn_core::{Hide, ListKind, Rules, TagKeys};

use crate::app::{fail, CliError, CliResult};

/// The folder of Cairn in the config directory of the platform.
const CONFIG_DIR: &str = "cairn";
/// The name of the config file.
const CONFIG_FILE: &str = "config.toml";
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

/// `cairn task next` shows what you can do now. A task that waits for
/// another person, a task with no commitment, and a task with a defer date
/// in the future are not that.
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

/// The keys of the tags that Cairn gives a meaning to. Each setting is a
/// list, so a person can add keys in another language, such as `截止` for
/// the due date. A field that the config file does not set is `None` and
/// takes the usual key of todo.txt tools.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tags {
    /// The tags that hold the due date. The default is `due`.
    pub due: Option<Vec<String>>,
    /// The tags that hold the interval of a repeating task. The default is
    /// `rec`.
    pub rec: Option<Vec<String>>,
    /// The tags that hold the priority of a completed task. The default is
    /// `pri`.
    pub pri: Option<Vec<String>>,
    /// The tags that hold the id of the note of a task. The default is
    /// `note`.
    pub note: Option<Vec<String>>,
}

impl Tags {
    /// Returns the keys for `cairn-core`, without the `:`.
    fn keys(&self) -> TagKeys {
        let keys = |field: &Option<Vec<String>>, default: &str| -> Vec<String> {
            names(field, &[default])
                .iter()
                .map(|key| key.trim_end_matches(TAG_SEPARATOR).to_string())
                .filter(|key| !key.is_empty())
                .collect()
        };
        TagKeys {
            due: keys(&self.due, DEFAULT_DUE_KEY),
            recurrence: keys(&self.rec, DEFAULT_RECURRENCE_KEY),
            priority: keys(&self.pri, DEFAULT_PRIORITY_KEY),
            note: keys(&self.note, DEFAULT_NOTE_KEY),
        }
    }

    /// Returns the tags with the default in every field that is not set.
    fn with_defaults(&self) -> Tags {
        Tags {
            due: Some(names(&self.due, &[DEFAULT_DUE_KEY])),
            rec: Some(names(&self.rec, &[DEFAULT_RECURRENCE_KEY])),
            pri: Some(names(&self.pri, &[DEFAULT_PRIORITY_KEY])),
            note: Some(names(&self.note, &[DEFAULT_NOTE_KEY])),
        }
    }
}

/// The settings of the pomodoro timer. A field that the config file does
/// not set is `None` and takes the value of the pomodoro technique.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pomo {
    /// The length of a work session in minutes. The default is 25.
    pub work: Option<u32>,
    /// The length of a short break in minutes. The default is 5.
    pub short_break: Option<u32>,
    /// The length of a long break in minutes. The default is 15.
    pub long_break: Option<u32>,
    /// A long break follows this number of work sessions. The default is 4.
    /// With 0, every break is short.
    pub long_break_every: Option<u32>,
    /// The command that `cairn pomo wait` runs at the end of a timer, for
    /// example `notify-send Cairn`. The message is its last argument. The
    /// default is an empty text, which runs no command.
    pub on_finish: Option<String>,
}

impl Pomo {
    /// Returns the length of each phase for `cairn-core`.
    fn lengths(&self) -> Lengths {
        let default = Lengths::default();
        Lengths {
            work: self.work.unwrap_or(default.work),
            short_break: self.short_break.unwrap_or(default.short_break),
            long_break: self.long_break.unwrap_or(default.long_break),
            long_break_every: self.long_break_every.unwrap_or(default.long_break_every),
        }
    }

    /// Returns the command to run at the end of a timer. Returns `None` if
    /// the setting is empty.
    fn finish_command(&self) -> Option<String> {
        self.on_finish
            .as_deref()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(str::to_string)
    }

    /// Returns the settings with the default in every field that is not
    /// set.
    fn with_defaults(&self) -> Pomo {
        let lengths = self.lengths();
        Pomo {
            work: Some(lengths.work),
            short_break: Some(lengths.short_break),
            long_break: Some(lengths.long_break),
            long_break_every: Some(lengths.long_break_every),
            on_finish: Some(self.on_finish.clone().unwrap_or_default()),
        }
    }
}

/// The settings of the full-screen interface. A field that the config file
/// does not set is `None` and takes its default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tui {
    /// True if the interface reads the mouse. The default is true. While
    /// the interface reads the mouse, the terminal selects text only with
    /// the Shift key held down.
    pub mouse: Option<bool>,
}

impl Tui {
    /// The value of `mouse` when the config file does not set it.
    const DEFAULT_MOUSE: bool = true;

    /// Returns the settings with the default in every field that is not
    /// set.
    fn with_defaults(&self) -> Tui {
        Tui {
            mouse: Some(self.mouse.unwrap_or(Tui::DEFAULT_MOUSE)),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// The default vault folder.
    pub vault: Option<PathBuf>,
    /// The settings of the full-screen interface.
    #[serde(default)]
    pub tui: Tui,
    /// The settings of the pomodoro timer.
    #[serde(default)]
    pub pomo: Pomo,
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
        self.tui.mouse.unwrap_or(Tui::DEFAULT_MOUSE)
    }

    /// Returns the length of each pomodoro phase.
    pub fn lengths(&self) -> Lengths {
        self.pomo.lengths()
    }

    /// Returns the command that `cairn pomo wait` runs at the end of a
    /// timer.
    pub fn on_finish(&self) -> Option<String> {
        self.pomo.finish_command()
    }

    /// Returns the config with the default in every setting that is not
    /// set. `cairn init` writes this config, so the file shows every setting
    /// that a person can change.
    pub fn with_defaults(self) -> Config {
        Config {
            pomo: self.pomo.with_defaults(),
            tui: self.tui.with_defaults(),
            next: self.next.with_defaults(&NEXT_DEFAULTS),
            list: self.list.with_defaults(&LIST_DEFAULTS),
            agenda: self.agenda.with_defaults(&AGENDA_DEFAULTS),
            tags: self.tags.with_defaults(),
            vault: self.vault,
        }
    }

    pub fn parse(text: &str) -> CliResult<Config> {
        toml::from_str(text)
            .map_err(|error| CliError::Message(format!("the config file is not valid: {error}")))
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

fn load(path: &Path) -> CliResult<Config> {
    match fs::read_to_string(path) {
        Ok(text) => Config::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(error.into()),
    }
}

/// Reads the config file. Returns the default config if the file does not
/// exist or the platform has no config directory.
pub fn load_config() -> CliResult<Config> {
    match config_path() {
        Some(path) => load(&path),
        None => Ok(Config::default()),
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
/// lists, `notes/`, and `journal/`. Keeps every file that already exists.
/// Returns the names of the files and the folders that this call created.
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
    Ok(created)
}

/// Creates the vault in a folder and writes the config file. The config
/// file gets the path of the folder and every setting with its value. A
/// setting that the file already has keeps its value.
pub fn init(path: Option<PathBuf>, out: &mut dyn Write) -> CliResult<()> {
    let folder = match path {
        Some(path) => path,
        None => std::env::current_dir()?,
    };
    let created = create_vault(&folder)?;
    let folder = folder.canonicalize()?;

    let Some(config_file) = config_path() else {
        return fail(format!(
            "this platform has no config directory. Set {VAULT_VARIABLE}."
        ));
    };
    let mut config = load(&config_file)?.with_defaults();
    config.vault = Some(folder.clone());
    if let Some(parent) = config_file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&config_file, config.to_text()?)?;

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
            "[tags]",
            "due = [\"due\"]",
            "rec = [\"rec\"]",
            "pri = [\"pri\"]",
            "note = [\"note\"]",
            "[tui]",
            "mouse = true",
            "[pomo]",
            "work = 25",
            "long_break_every = 4",
            "on_finish = \"\"",
            "[next]",
            "[list]",
            "[agenda]",
            "hide_contexts",
            "hide_tags",
        ] {
            assert!(text.contains(part), "{part} is missing from:\n{text}");
        }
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
    fn the_mouse_is_on_unless_the_config_turns_it_off() {
        assert!(Config::parse("").unwrap().mouse());
        assert!(Config::parse("[tui]\n").unwrap().mouse());
        assert!(Config::parse("[tui]\nmouse = true\n").unwrap().mouse());
        assert!(!Config::parse("[tui]\nmouse = false\n").unwrap().mouse());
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
            ]
        );
        for name in ["inbox.txt", "done.txt"] {
            assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), "");
        }
        assert!(folder.join("notes").is_dir());
        assert!(folder.join("journal").is_dir());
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
