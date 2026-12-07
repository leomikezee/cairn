//! The config file and the choice of the vault folder.
//!
//! The config file is `cairn/config.toml` in the config directory of the
//! platform. On Linux, that directory is `~/.config`.
//!
//! The config file holds only the settings of this device: the vault
//! folder, the full-screen interface, the editor, and the command at the end
//! of a timer. The settings that every device shares are in the settings
//! file of the vault, which `cairn_core::settings` reads.
//!
//! `docs/command-reference.md` shows both files with every setting and its
//! default.

use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table};

use cairn_core::settings::SETTINGS_FILE;
use cairn_core::storage::SEPARATOR;
use cairn_core::{DirStorage, Settings};

use crate::app::{CliError, CliResult, fail};
use crate::editor::{LINE_PLACEHOLDER, VI_LINE_PREFIX, line_arg_words};
use crate::tui::theme::{Theme, ThemeSettings};

/// The folder of Cairn in the config directory of the platform.
const CONFIG_DIR: &str = "cairn";
/// The name of the config file.
const CONFIG_FILE: &str = "config.toml";
/// The name of the setting of the config file for the vault folder.
const VAULT_SETTING: &str = "vault";
/// The environment variable that names the vault folder.
pub const VAULT_VARIABLE: &str = "CAIRN_VAULT";
/// The environment variable with the token of `cairn serve`. It overrides
/// `token` in the config file, so a service can keep the token out of a
/// file that other people can read, such as the Nix store. A command line
/// is visible to every user, so the token has no option.
pub const TOKEN_VARIABLE: &str = "CAIRN_TOKEN";
/// The name of the setting of the `[pomo]` table with the command that
/// `cairn pomo wait` runs, for error messages. It is the name of the field
/// [`Pomo::on_finish`].
pub const ON_FINISH_SETTING: &str = "on_finish";

/// Returns a text without the spaces around it. Returns `None` if nothing
/// is left, because an empty setting means that the setting is off.
fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The settings of the pomodoro timer on this device. The lengths of the
/// phases are in the settings file of the vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pomo {
    /// The command that `cairn pomo wait` runs at the end of a timer, for
    /// example `notify-send Cairn`. The message is its last argument. The
    /// default is an empty text, which runs no command.
    pub on_finish: String,
}

/// The address of `cairn serve` when the config file sets none. Only this
/// computer can reach it.
pub const DEFAULT_LISTEN: &str = "127.0.0.1:4127";
/// The name of the setting of `[serve]` with the address, for error
/// messages. It is the name of the field [`Serve::listen`].
pub const LISTEN_SETTING: &str = "listen";

/// The settings of `cairn serve`. A setting that the config file leaves out
/// takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Serve {
    /// The address and the port to listen on. The default is
    /// [`DEFAULT_LISTEN`], which only this computer can reach.
    pub listen: String,
    /// The secret that a browser must give. An address that other
    /// computers can reach needs it. The default is an empty text, which is
    /// no token.
    pub token: String,
    /// The look of a browser that has not chosen one: `cairn` or
    /// `material`. The default is `cairn`.
    pub theme: cairn_serve::Theme,
    /// The colors of a browser that has not chosen them: `auto`, which
    /// follows the system, `light`, or `dark`. The default is `auto`.
    pub mode: cairn_serve::Mode,
}

impl Default for Serve {
    fn default() -> Serve {
        Serve {
            listen: DEFAULT_LISTEN.to_string(),
            token: String::new(),
            theme: cairn_serve::Theme::default(),
            mode: cairn_serve::Mode::default(),
        }
    }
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

/// The config file. A setting that Cairn does not know is an error in
/// every table, so that a misspelled name does not go unnoticed.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The default vault folder.
    pub vault: Option<PathBuf>,
    /// The settings of the full-screen interface.
    #[serde(default)]
    pub tui: Tui,
    /// The settings of the pomodoro timer on this device.
    #[serde(default)]
    pub pomo: Pomo,
    /// The settings of the editor.
    #[serde(default)]
    pub editor: Editor,
    /// The settings of `cairn serve`.
    #[serde(default)]
    pub serve: Serve,
}

impl Config {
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

    /// Returns the command that `cairn pomo wait` runs at the end of a
    /// timer.
    pub fn on_finish(&self) -> Option<String> {
        non_empty(&self.pomo.on_finish)
    }

    /// Returns the arguments that open a file at a line in the editor.
    pub fn line_arg(&self) -> String {
        self.editor.line_arg.trim().to_string()
    }

    /// Returns the address that `cairn serve` listens on.
    pub fn listen(&self) -> CliResult<SocketAddr> {
        let text = self.serve.listen.trim();
        text.parse().map_err(|_| {
            CliError::Message(format!(
                "{LISTEN_SETTING} in [serve] is not an address and a port: {text:?}. \
                 Write it as {DEFAULT_LISTEN}."
            ))
        })
    }

    /// Returns the token of `cairn serve`. Returns `None` if neither the
    /// environment nor the config file sets a token.
    ///
    /// `from_environment` is the value of [`TOKEN_VARIABLE`]. A value that is
    /// not empty wins over the config file.
    pub fn token(&self, from_environment: Option<&str>) -> Option<String> {
        from_environment
            .and_then(non_empty)
            .or_else(|| non_empty(&self.serve.token))
    }

    pub fn parse(text: &str) -> CliResult<Config> {
        let moved = moved_settings(text);
        if !moved.is_empty() {
            return fail(format!(
                "the config file is not valid: {} belong in {SETTINGS_FILE} in the vault folder \
                 now, so that every device shares them. Move them there.",
                moved.join(", ")
            ));
        }
        let config: Config = toml::from_str(text)
            .map_err(|error| CliError::Message(format!("the config file is not valid: {error}")))?;
        line_arg_words(&config.editor.line_arg)?;
        config.listen()?;
        Ok(config)
    }

    pub fn to_text(&self) -> CliResult<String> {
        toml::to_string(self)
            .map_err(|error| CliError::Message(format!("cannot write the config file: {error}")))
    }
}

/// Returns the settings in the text of a config file that belong in the
/// settings file of the vault, such as `[next]` or `work in [pomo]`. The
/// names come from the two types of settings, so this list cannot go out of
/// date. Returns an empty list for a text that is not TOML, because the
/// parser of the config file then reports the error.
fn moved_settings(text: &str) -> Vec<String> {
    let table = |value: Option<toml::Value>| value.and_then(|value| value.as_table().cloned());
    let (Ok(found), Some(vault), Some(device)) = (
        text.parse::<toml::Table>(),
        table(toml::Value::try_from(Settings::default().with_defaults()).ok()),
        table(toml::Value::try_from(Config::default()).ok()),
    ) else {
        return Vec::new();
    };
    let mut moved = Vec::new();
    for (name, value) in &vault {
        let Some(here) = found.get(name) else {
            continue;
        };
        match (device.get(name), value.as_table(), here.as_table()) {
            // The whole table moved.
            (None, _, _) => moved.push(format!("[{name}]")),
            // The table is in both files, and some of its settings moved.
            (Some(_), Some(settings), Some(here)) => {
                for setting in settings.keys().filter(|key| here.contains_key(*key)) {
                    moved.push(format!("{setting} in [{name}]"));
                }
            }
            _ => {}
        }
    }
    moved.sort();
    moved
}

/// Returns the path of the config file. Returns `None` if the platform has
/// no config directory.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Reads a config file from `path`. Returns the default config if the file
/// does not exist.
pub fn load(path: &Path) -> CliResult<Config> {
    Config::parse(&read_or_empty(path)?)
}

/// Returns the text of a file, or an empty text if the file does not exist.
fn read_or_empty(path: &Path) -> CliResult<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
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
    let created = cairn_core::vault::create_vault(&mut DirStorage::new(folder))?;
    // Show each path with the separator of this platform.
    Ok(created
        .into_iter()
        .map(|path| path.replace(SEPARATOR, MAIN_SEPARATOR_STR))
        .collect())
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

/// Returns `text` with each setting of `complete` that `text` does not
/// have. The function edits `text` and does not write a new file from the
/// parsed settings, so the comments, the order, and the values in `text`
/// stay. `name` names the file in an error message.
fn completed(text: &str, complete: &str, name: &str) -> CliResult<DocumentMut> {
    let invalid = |error| CliError::Message(format!("{name} is not valid: {error}"));
    let complete: DocumentMut = complete.parse().map_err(invalid)?;
    let mut document: DocumentMut = text.parse().map_err(invalid)?;
    add_missing(document.as_table_mut(), complete.as_table());
    Ok(document)
}

/// Returns the text of the config file for the vault in `folder`. `text` is
/// the config file as it is now, or an empty text if there is none. The
/// result has the path of the folder and every setting with its value.
fn config_text(text: &str, folder: &Path) -> CliResult<String> {
    let folder_text = utf8(folder)?;
    let complete = Config::parse(text)?.to_text()?;
    let mut document = completed(text, &complete, "the config file")?;
    document[VAULT_SETTING] = toml_edit::value(folder_text);
    Ok(document.to_string())
}

/// Returns a path as text. The config file holds text, so a path that is
/// not valid UTF-8 is an error.
fn utf8(path: &Path) -> CliResult<&str> {
    path.to_str().ok_or_else(|| {
        CliError::Message(format!(
            "the path {} is not valid UTF-8, so the config file cannot hold it",
            path.display()
        ))
    })
}

/// Returns the text of the settings file of a vault. `text` is the file as
/// it is now, or an empty text if there is none. The result has every
/// setting with its value.
fn settings_text(text: &str) -> CliResult<String> {
    let complete = Settings::parse(text)?.with_defaults().to_text()?;
    Ok(completed(text, &complete, SETTINGS_FILE)?.to_string())
}

/// Creates the vault in a folder and writes the config file. The config
/// file gets the path of the folder and every setting with its value, and
/// so does the settings file of the vault. A setting that a file already
/// has keeps its value and its comments.
pub fn init(path: Option<PathBuf>, out: &mut dyn Write) -> CliResult<()> {
    let folder = match path {
        Some(path) => path,
        None => std::env::current_dir()?,
    };
    // Do every check before the first change, so that a typo in a settings
    // file or a folder name that the config file cannot hold does not leave
    // a vault behind without a config file that names it.
    let Some(config_file) = config_path() else {
        return fail(format!(
            "this platform has no config directory. Set {VAULT_VARIABLE}."
        ));
    };
    let text = read_or_empty(&config_file)?;
    Config::parse(&text)?;
    utf8(&folder)?;
    let settings_file = folder.join(SETTINGS_FILE);
    let settings_exists = settings_file.exists();
    let settings_before = read_or_empty(&settings_file)?;
    let settings_after = settings_text(&settings_before)?;

    let mut created = create_vault(&folder)?;
    let folder = folder.canonicalize()?;
    let text = config_text(&text, &folder)?;
    if let Some(parent) = config_file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&config_file, text)?;
    // A file that has every setting stays as it is, so that a sync tool
    // sees no change.
    if settings_after != settings_before {
        fs::write(&settings_file, settings_after)?;
    }
    if !settings_exists {
        created.push(SETTINGS_FILE.to_string());
    }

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
    use std::path::MAIN_SEPARATOR;

    #[test]
    fn the_config_text_round_trips() {
        let config = Config {
            vault: Some(PathBuf::from("/home/you/vault")),
            ..Config::default()
        };
        let text = config.to_text().unwrap();
        assert!(text.starts_with("vault = \"/home/you/vault\"\n"), "{text}");
        // The written file shows every setting of this device.
        for part in [
            "[tui]",
            "mouse = true",
            "color = true",
            "preview_command = \"\"",
            "[pomo]",
            "on_finish = \"\"",
            "[editor]",
            "line_arg = \"+{line}\"",
            "[serve]",
            "listen = \"127.0.0.1:4127\"",
            "token = \"\"",
            "theme = \"cairn\"",
            "mode = \"auto\"",
        ] {
            assert!(text.contains(part), "{part} is missing from:\n{text}");
        }
        // The settings that every device shares are not in this file.
        for part in ["[calendar]", "[next]", "work = "] {
            assert!(!text.contains(part), "{part} is in:\n{text}");
        }
        // Without a preset, the colors are the colors of the terminal. The
        // file names no preset and no color, so that a preset that a person
        // adds later changes every color.
        assert!(!text.contains("preset"), "{text}");
        assert!(!text.contains("project = "), "{text}");
        assert_eq!(Config::parse(&text).unwrap(), config);
    }

    #[test]
    fn a_setting_of_the_vault_in_the_config_file_says_where_it_goes() {
        let text = "vault = \"/v\"\n\
                    [calendar]\nganzhi = true\n\
                    [pomo]\nwork = 50\non_finish = \"notify-send\"\n\
                    [next]\nhide_contexts = []\n";
        let error = Config::parse(text).unwrap_err().to_string();
        assert_eq!(
            error,
            "the config file is not valid: [calendar], [next], work in [pomo] belong in \
             cairn.toml in the vault folder now, so that every device shares them. Move them \
             there."
        );
        // The settings of this device in the same tables are valid.
        assert!(Config::parse("[pomo]\non_finish = \"notify-send\"\n").is_ok());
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
        // error shows the line with the value.
        let error = Config::parse("[tui.theme]\nnote = \"bluish\"\n").unwrap_err();
        let message = error.to_string();
        assert!(message.contains("note = \"bluish\""), "{message}");
        // A setting that is not a color of the theme is an error too.
        assert!(Config::parse("[tui.theme]\nnotes = \"blue\"\n").is_err());

        // The written file has each color that the table sets. The other
        // colors come from the preset.
        let text = Config::parse("[tui.theme]\nproject = \"lightgreen\"\n")
            .unwrap()
            .to_text()
            .unwrap();
        assert!(text.contains("project = \"LightGreen\""), "{text}");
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
        let mouse = |text: &str| Config::parse(text).unwrap().tui.mouse;
        assert!(mouse(""));
        assert!(mouse("[tui]\n"));
        assert!(mouse("[tui]\nmouse = true\n"));
        assert!(!mouse("[tui]\nmouse = false\n"));
    }

    #[test]
    fn the_command_at_the_end_of_a_timer_comes_from_the_config() {
        assert_eq!(Config::parse("").unwrap().on_finish(), None);
        let config = Config::parse("[pomo]\non_finish = \" notify-send Cairn \"\n").unwrap();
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
                      [tui]\n\
                      # No mouse over ssh.\n\
                      mouse = false\n";
        let after = config_text(before, Path::new("/new/vault")).unwrap();
        for part in [
            "# My settings.\nvault = \"/new/vault\"\n",
            "[tui]\n# No mouse over ssh.\nmouse = false\n",
            // The settings that the file did not have get their defaults.
            "color = true\n",
            "on_finish = \"\"\n",
        ] {
            assert!(after.contains(part), "{part:?} is not in:\n{after}");
        }
        assert!(!after.contains("/old/vault"), "{after}");
        // The new text is a valid config file with the same values.
        let config = Config::parse(&after).unwrap();
        assert_eq!(config.vault, Some(PathBuf::from("/new/vault")));
        assert!(!config.tui.mouse);
        // A second run changes nothing.
        assert_eq!(config_text(&after, Path::new("/new/vault")).unwrap(), after);
    }

    #[test]
    fn serve_reads_its_address_and_its_token() {
        let config = Config::default();
        assert_eq!(config.listen().unwrap().to_string(), DEFAULT_LISTEN);
        assert_eq!(config.token(None), None);

        let config =
            Config::parse("[serve]\nlisten = \" 0.0.0.0:8080 \"\ntoken = \" s3cret \"\n").unwrap();
        assert_eq!(config.listen().unwrap().to_string(), "0.0.0.0:8080");
        assert_eq!(config.token(None), Some("s3cret".to_string()));
        // The environment wins over the config file, unless it is blank.
        assert_eq!(config.token(Some("other")), Some("other".to_string()));
        assert_eq!(config.token(Some(" ")), Some("s3cret".to_string()));
        assert_eq!(
            Config::default().token(Some("from-a-file")),
            Some("from-a-file".to_string())
        );

        // An address without a port is an error that names the setting.
        let error = Config::parse("[serve]\nlisten = \"localhost\"\n").unwrap_err();
        assert!(
            error.to_string().starts_with("listen in [serve]"),
            "{error}"
        );
        // A blank token is no token.
        assert_eq!(
            Config::parse("[serve]\ntoken = \"  \"\n")
                .unwrap()
                .token(None),
            None
        );
    }

    #[test]
    fn serve_reads_the_theme_and_the_mode_of_the_web_app() {
        let config = Config::default();
        assert_eq!(config.serve.theme, cairn_serve::Theme::Cairn);
        assert_eq!(config.serve.mode, cairn_serve::Mode::Auto);
        let config = Config::parse("[serve]\ntheme = \"material\"\nmode = \"dark\"\n").unwrap();
        assert_eq!(config.serve.theme, cairn_serve::Theme::Material);
        assert_eq!(config.serve.mode, cairn_serve::Mode::Dark);
        // A theme that Cairn does not have is an error.
        let error = Config::parse("[serve]\ntheme = \"nord\"\n").unwrap_err();
        assert!(error.to_string().contains("nord"), "{error}");
    }

    #[test]
    fn init_writes_every_setting_when_no_config_file_exists() {
        let text = config_text("", Path::new("/home/you/vault")).unwrap();
        let expected = Config {
            vault: Some(PathBuf::from("/home/you/vault")),
            ..Config::default()
        };
        assert_eq!(Config::parse(&text).unwrap(), expected);
        assert!(text.starts_with("vault = \"/home/you/vault\"\n"), "{text}");
    }

    #[test]
    fn init_completes_the_settings_file_of_the_vault_and_keeps_its_comments() {
        let before = "[pomo]\n# Long sessions.\nwork = 50\n";
        let after = settings_text(before).unwrap();
        for part in [
            "[pomo]\n# Long sessions.\nwork = 50\n",
            "short_break = 5\n",
            "[next]\nhide_contexts = [\"waiting\", \"someday\"]\n",
            "[calendar]\nganzhi = false\n",
        ] {
            assert!(after.contains(part), "{part:?} is not in:\n{after}");
        }
        assert_eq!(Settings::parse(&after).unwrap().pomo.work, 50);
        // A second run changes nothing.
        assert_eq!(settings_text(&after).unwrap(), after);
        // A new vault gets every setting with its default.
        let new = settings_text("").unwrap();
        assert_eq!(
            Settings::parse(&new).unwrap(),
            Settings::default().with_defaults()
        );
        // A settings file that is not valid stops init.
        assert!(settings_text("[pomo]\nwork = 0\n").is_err());
    }

    #[test]
    fn the_tag_keys_are_not_a_setting() {
        // The format fixes the keys, so a `[tags]` table is an unknown
        // setting.
        assert!(Config::parse("[tags]\ndue = [\"截止\"]\n").is_err());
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
