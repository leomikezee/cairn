//! The config file and the choice of the vault folder.
//!
//! The config file is `cairn/config.toml` in the config directory of the
//! platform. On Linux, that directory is `~/.config`.
//!
//! The config file holds only the settings of this device: the vault
//! folder, the full-screen interface, the editor, the command at the end of
//! a timer, and `cairn serve`. The settings that every device shares are in
//! the settings file of the vault, which `cairn_core::settings` reads.
//!
//! `docs/command-reference.md` shows both files with every setting and its
//! default. `cairn init` in [`crate::init`] writes the file.

use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use cairn_core::settings::SETTINGS_FILE;

use crate::app::{CliError, CliResult, fail};
use crate::editor::{LINE_PLACEHOLDER, VI_LINE_PREFIX, line_arg_words};
use crate::tui::theme::{Theme, ThemeSettings};

/// The folder of Cairn in the config directory of the platform.
const CONFIG_DIR: &str = "cairn";
/// The name of the config file.
const CONFIG_FILE: &str = "config.toml";
/// The name of the setting of the config file for the vault folder.
pub const VAULT_SETTING: &str = "vault";
/// The environment variable that names the vault folder.
pub const VAULT_VARIABLE: &str = "CAIRN_VAULT";
/// The environment variable with the token of `cairn serve`. It overrides
/// `token` in the config file, so a service can keep the token out of a
/// file that other people can read, such as the Nix store. A command line
/// is visible to every user, so the token has no option.
pub const TOKEN_VARIABLE: &str = "CAIRN_TOKEN";
/// The name of the field [`Pomo::on_finish`], for error messages.
pub const ON_FINISH_SETTING: &str = "on_finish";
/// The words of `serde` in the error for a setting that a table does not
/// have.
const UNKNOWN_SETTING: &str = "unknown field";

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

/// The port of `cairn serve` when the config file sets no address.
const DEFAULT_PORT: u16 = 4127;

/// The settings of `cairn serve`. A setting that the config file leaves out
/// takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Serve {
    /// The address and the port to listen on, such as `127.0.0.1:4127` in
    /// the file. The default is [`DEFAULT_PORT`] on the address that only
    /// this computer can reach.
    pub listen: SocketAddr,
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
            listen: SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_PORT)),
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
        let config: Config = toml::from_str(text).map_err(|error| invalid(&error))?;
        line_arg_words(&config.editor.line_arg)?;
        Ok(config)
    }

    pub fn to_text(&self) -> CliResult<String> {
        toml::to_string(self)
            .map_err(|error| CliError::Message(format!("cannot write the config file: {error}")))
    }
}

/// Returns the error for a config file that the parser refuses. A setting
/// that this file does not have can be a setting of the vault, such as
/// `[next]` or `work` in `[pomo]`. The error for such a setting therefore
/// also says where the settings of the vault are.
fn invalid(error: &toml::de::Error) -> CliError {
    let mut message = format!("the config file is not valid: {error}");
    if message.contains(UNKNOWN_SETTING) {
        message = format!(
            "{}\nThe settings that every device shares are in {SETTINGS_FILE} in the vault \
             folder.",
            message.trim_end()
        );
    }
    CliError::Message(message)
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
pub fn read_or_empty(path: &Path) -> CliResult<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::Palette;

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
    fn an_unknown_setting_says_where_the_settings_of_the_vault_are() {
        let hint = "The settings that every device shares are in cairn.toml in the vault folder.";
        for text in ["[next]\nhide_contexts = []\n", "[pomo]\nwork = 50\n"] {
            let error = Config::parse(text).unwrap_err().to_string();
            assert!(error.ends_with(hint), "{error}");
        }
        // An error of another kind does not get the hint.
        let error = Config::parse("[tui]\nmouse = 1\n").unwrap_err().to_string();
        assert!(!error.contains(hint), "{error}");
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

        // The theme gets the colors of the `[tui.theme]` table. The tests of
        // the theme check the presets and the forms of a color.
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
    fn serve_reads_its_address_and_its_token() {
        let config = Config::default();
        assert_eq!(config.serve.listen.to_string(), "127.0.0.1:4127");
        assert_eq!(config.token(None), None);

        let config =
            Config::parse("[serve]\nlisten = \"0.0.0.0:8080\"\ntoken = \" s3cret \"\n").unwrap();
        assert_eq!(config.serve.listen.to_string(), "0.0.0.0:8080");
        assert_eq!(config.token(None), Some("s3cret".to_string()));
        // The environment wins over the config file, unless it is blank.
        assert_eq!(config.token(Some("other")), Some("other".to_string()));
        assert_eq!(config.token(Some(" ")), Some("s3cret".to_string()));
        assert_eq!(
            Config::default().token(Some("from-a-file")),
            Some("from-a-file".to_string())
        );

        // An address without a port is an error of the config file. The
        // error shows the line with the setting.
        let error = Config::parse("[serve]\nlisten = \"localhost\"\n").unwrap_err();
        let message = error.to_string();
        assert!(
            message.starts_with("the config file is not valid"),
            "{message}"
        );
        assert!(message.contains("listen = \"localhost\""), "{message}");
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
    fn the_tag_keys_are_not_a_setting() {
        // The format fixes the keys, so a `[tags]` table is an unknown
        // setting.
        assert!(Config::parse("[tags]\ndue = [\"截止\"]\n").is_err());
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
