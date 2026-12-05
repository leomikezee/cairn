//! The folders of the notes, for a front end that shows them, such as the
//! Notes tab of the full-screen interface. Cairn does not prescribe how a
//! person files notes, so a note can be in any folder below `notes/` and
//! `journal/`. This module builds the contents of one folder from the
//! paths of the notes.

use std::collections::BTreeMap;

use crate::note::{Note, NOTES_DIR};
use crate::storage::{SEPARATOR, VAULT_ROOT};

/// One thing in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A folder that has notes in it or below it.
    Folder {
        /// The name of the folder, without the folders above it.
        name: String,
        /// The path of the folder from the vault folder.
        path: String,
        /// The number of notes in the folder and below it.
        notes: usize,
    },
    /// A note, by its position in the note index.
    Note(usize),
}

/// Returns the contents of a folder: the folders in the order of their
/// names, and then the notes in the order of the note index. `folder` is a
/// path from the vault folder, and [`VAULT_ROOT`] is the vault folder
/// itself. A folder without notes below it does not appear, because the
/// note index holds only notes.
pub fn items(notes: &[Note], folder: &str) -> Vec<Item> {
    let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
    let mut files = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let Some(rest) = inside(&note.path, folder) else {
            continue;
        };
        match rest.split_once(SEPARATOR) {
            Some((name, _)) => *folders.entry(name).or_default() += 1,
            None => files.push(Item::Note(index)),
        }
    }
    let mut items: Vec<Item> = folders
        .into_iter()
        .map(|(name, notes)| Item::Folder {
            name: name.to_string(),
            path: join(folder, name),
            notes,
        })
        .collect();
    items.extend(files);
    items
}

/// The folder that the Notes tab opens in. It is the top of the folders of
/// that tab.
pub const HOME: &str = NOTES_DIR;

/// Returns the folder above a folder, for the Notes tab. Returns `None`
/// for a folder directly in the vault folder, such as `notes` and
/// `journal`. The tab does not show the vault folder, because the vault
/// folder has the todo files and no notes of its own.
pub fn parent(folder: &str) -> Option<&str> {
    folder.rsplit_once(SEPARATOR).map(|(above, _)| above)
}

/// Returns the part of a path after a folder. Returns `None` if the path
/// is not in the folder or below it.
fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    if folder == VAULT_ROOT {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix(SEPARATOR)
}

fn join(folder: &str, name: &str) -> String {
    if folder == VAULT_ROOT {
        name.to_string()
    } else {
        format!("{folder}{SEPARATOR}{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes() -> Vec<Note> {
        [
            "journal/2026-11-27.md",
            "notes/a.md",
            "notes/projects/kitchen/tiles.md",
            "notes/projects/plan.md",
            "notes/reading/book.md",
            "notes/z.md",
            "notes-old/x.md",
        ]
        .into_iter()
        .map(|path| Note::parse(path, "text\n"))
        .collect()
    }

    fn folder(name: &str, path: &str, notes: usize) -> Item {
        Item::Folder {
            name: name.to_string(),
            path: path.to_string(),
            notes,
        }
    }

    #[test]
    fn a_folder_has_its_folders_and_then_its_notes() {
        let notes = notes();
        assert_eq!(
            items(&notes, VAULT_ROOT),
            vec![
                folder("journal", "journal", 1),
                folder("notes", "notes", 5),
                folder("notes-old", "notes-old", 1),
            ]
        );
        // A folder with a name that starts with the name of another folder
        // is another folder.
        assert_eq!(
            items(&notes, "notes"),
            vec![
                folder("projects", "notes/projects", 2),
                folder("reading", "notes/reading", 1),
                Item::Note(1),
                Item::Note(5),
            ]
        );
        assert_eq!(
            items(&notes, "notes/projects"),
            vec![
                folder("kitchen", "notes/projects/kitchen", 1),
                Item::Note(3),
            ]
        );
        assert_eq!(items(&notes, "journal"), vec![Item::Note(0)]);
        assert!(items(&notes, "no-such-folder").is_empty());
    }

    #[test]
    fn a_folder_has_a_folder_above_it() {
        assert_eq!(parent("notes/projects/kitchen"), Some("notes/projects"));
        assert_eq!(parent("notes/projects"), Some("notes"));
        // The Notes tab does not go above a folder of the vault folder.
        assert_eq!(parent("notes"), None);
        assert_eq!(parent("journal"), None);
        assert_eq!(parent(VAULT_ROOT), None);
    }
}
