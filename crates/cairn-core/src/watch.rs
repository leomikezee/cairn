//! The part of the vault that a changed file belongs to.
//!
//! A front end that stays open watches the vault folder, so that it shows
//! a change that another program made, such as a sync tool or an editor.
//! The watcher of the operating system reports many paths that Cairn does
//! not read. This module decides which paths matter and what they change,
//! so that every front end reloads for the same files.
//!
//! This module only looks at paths. It does not watch and does not read a
//! file.

use std::path::{Component, Path, PathBuf};

use crate::note::{NOTE_DIRS, NOTE_EXTENSION};
use crate::pomodoro::TIMER_FILE;
use crate::settings::SETTINGS_FILE;
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, file_name};

/// The end of the name of a todo file and of the pomodoro log.
pub const LIST_EXTENSION: &str = ".txt";
/// The character before the extension of a file name. A name without it
/// is the name of a folder.
const EXTENSION_MARK: char = '.';

/// The part of the vault that a changed file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A todo file, or the log of the pomodoro sessions.
    Lists,
    /// A note, or a folder of notes.
    Notes,
    /// The settings file of the vault.
    Settings,
    /// The file of the timer that runs.
    Timer,
}

/// Returns the part of the vault that a vault path belongs to. Returns
/// `None` for a file that Cairn does not read. A hidden file and a file in
/// a hidden folder are such files, for example a file of `.git` or the
/// temporary file of a write. A file with another extension is one too,
/// for example the backup file of an editor.
pub fn classify(path: &str) -> Option<Change> {
    let mut parts = path.split(SEPARATOR);
    if parts.clone().any(|part| part.starts_with(HIDDEN_PREFIX)) {
        return None;
    }
    let name = file_name(path);
    if name.is_empty() {
        None
    } else if path == SETTINGS_FILE {
        Some(Change::Settings)
    } else if path == TIMER_FILE {
        Some(Change::Timer)
    } else if name.ends_with(NOTE_EXTENSION) {
        Some(Change::Notes)
    } else if name.ends_with(LIST_EXTENSION) {
        Some(Change::Lists)
    } else if !name.contains(EXTENSION_MARK)
        && parts.next().is_some_and(|first| NOTE_DIRS.contains(&first))
        && parts.next().is_some()
    {
        // A folder made or removed below `notes/` or `journal/`. A front
        // end shows a folder without notes too.
        Some(Change::Notes)
    } else {
        None
    }
}

/// Returns the part of the vault that a path of the file system belongs
/// to, as [`classify`] does for a vault path. `roots` holds the names of
/// the vault folder. The operating system can report a path through
/// another name of the folder, for example after a symbolic link, so a
/// front end passes the folder and its canonical name.
///
/// A hidden name of a folder above the vault does not hide the vault. A
/// path outside every root counts by its file name alone.
pub fn classify_path(roots: &[PathBuf], path: &Path) -> Option<Change> {
    let relative = roots
        .iter()
        .find_map(|root| path.strip_prefix(root).ok())
        .or_else(|| path.file_name().map(Path::new))?;
    let mut vault_path = String::new();
    for component in relative.components() {
        if let Component::Normal(name) = component {
            if !vault_path.is_empty() {
                vault_path.push(SEPARATOR);
            }
            vault_path.push_str(&name.to_string_lossy());
        }
    }
    classify(&vault_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(path: &str) -> Option<Change> {
        classify_path(&[PathBuf::from("/home/you/vault")], Path::new(path))
    }

    #[test]
    fn a_vault_path_belongs_to_one_part_of_the_vault_or_to_nothing() {
        assert_eq!(classify("todo.txt"), Some(Change::Lists));
        assert_eq!(classify("pomodoro.txt"), Some(Change::Lists));
        assert_eq!(classify("notes/a.md"), Some(Change::Notes));
        assert_eq!(classify("notes/projects"), Some(Change::Notes));
        assert_eq!(classify("cairn.toml"), Some(Change::Settings));
        assert_eq!(classify("pomodoro.state"), Some(Change::Timer));
        for path in ["", "notes", ".git/index", "notes/.hidden.md", "photo.png"] {
            assert_eq!(classify(path), None, "{path}");
        }
    }

    #[test]
    fn a_path_belongs_to_the_lists_to_the_notes_or_to_nothing() {
        assert_eq!(kind("/home/you/vault/todo.txt"), Some(Change::Lists));
        assert_eq!(kind("/home/you/vault/inbox.txt"), Some(Change::Lists));
        assert_eq!(
            kind("/home/you/vault/notes/202611271030-tiles.md"),
            Some(Change::Notes)
        );
        assert_eq!(
            kind("/home/you/vault/journal/2026-11-27.md"),
            Some(Change::Notes)
        );
        // A folder below the folders of notes, such as a new empty folder.
        assert_eq!(
            kind("/home/you/vault/notes/projects/kitchen"),
            Some(Change::Notes)
        );
        assert_eq!(kind("/home/you/vault/journal/old"), Some(Change::Notes));
        assert_eq!(kind("/home/you/vault/cairn.toml"), Some(Change::Settings));
        // Only the settings file in the vault root is the settings file.
        assert_eq!(kind("/home/you/vault/notes/cairn.toml"), None);
        assert_eq!(kind("/home/you/vault/pomodoro.state"), Some(Change::Timer));
        // A front end does not reload for these files.
        for path in [
            "/home/you/vault/.git/index",
            "/home/you/vault/.git/notes.txt",
            "/home/you/vault/.todo.txt.swp",
            "/home/you/vault/.cairn-x1y2.tmp",
            "/home/you/vault/notes/.hidden.md",
            "/home/you/vault/notes/.hidden/a.md",
            "/home/you/vault/attachments/photo.png",
            // A folder outside the folders of notes, and the folder of
            // notes itself, which the vault always has.
            "/home/you/vault/attachments",
            "/home/you/vault/notes",
            "/home/you/vault/notes/.obsidian",
            "/home/you/vault/todo.txt~",
            // The vault folder itself.
            "/home/you/vault",
        ] {
            assert_eq!(kind(path), None, "{path}");
        }
        // A hidden folder above the vault does not hide the vault.
        let roots = [PathBuf::from("/tmp/.hidden/vault")];
        assert_eq!(
            classify_path(&roots, Path::new("/tmp/.hidden/vault/todo.txt")),
            Some(Change::Lists)
        );
        // A path outside every known name of the vault counts by its name.
        assert_eq!(
            classify_path(&roots, Path::new("/other/.name/todo.txt")),
            Some(Change::Lists)
        );
    }
}
