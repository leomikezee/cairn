//! `cairn init`: creates a vault, and writes the config file of this device
//! and the settings file of the vault with every setting.
//!
//! The command edits a file that exists and does not write a new file from
//! the parsed settings, so the comments, the order, and the values of the
//! file stay.

use std::fs;
use std::io::Write;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table};

use cairn_core::settings::SETTINGS_FILE;
use cairn_core::storage::SEPARATOR;
use cairn_core::{DirStorage, Settings};

use crate::app::{CliError, CliResult, fail};
use crate::config::{Config, VAULT_SETTING, VAULT_VARIABLE, config_path, read_or_empty};

/// Creates the vault in a folder and writes the config file. The config
/// file gets the path of the folder and every setting with its value, and
/// so does the settings file of the vault. A setting that a file already
/// has keeps its value and its comments. Without `path`, the folder is the
/// current folder.
pub fn run(path: Option<PathBuf>, out: &mut dyn Write) -> CliResult<()> {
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

/// Creates the files and the folders of a vault in `folder`: the three todo
/// lists, `notes/`, `journal/`, and `notes/templates/`. Keeps every file
/// that already exists. Returns the names of the files and the folders that
/// this call created.
fn create_vault(folder: &Path) -> CliResult<Vec<String>> {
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
/// have. `name` names the file in an error message.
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

#[cfg(test)]
mod tests {
    use std::path::MAIN_SEPARATOR;

    use super::*;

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
}
