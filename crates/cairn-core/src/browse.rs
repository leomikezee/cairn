//! The folders of the notes, for a front end that shows them, such as the
//! Notes tab of the full-screen interface. Cairn does not prescribe how a
//! person files notes, so a note can be in any folder below `notes/` and
//! `journal/`. This module builds the contents of one folder from the
//! paths of the notes.

use std::collections::BTreeMap;

use crate::Result;
use crate::note::{NOTE_DIRS, NOTES_DIR, Note, TEMPLATES_DIR};
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, Storage, VAULT_ROOT};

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

/// True for a folder that holds notes: not hidden, and not
/// `notes/templates/`, as the note index reads them.
fn holds_notes(name: &str, path: &str) -> bool {
    !name.starts_with(HIDDEN_PREFIX) && path != TEMPLATES_DIR
}

/// Returns the folders that are directly in a folder on disk, as vault
/// paths, for [`items_with_folders`].
pub fn folders_in<S: Storage + ?Sized>(storage: &S, folder: &str) -> Result<Vec<String>> {
    Ok(storage
        .list(folder)?
        .into_iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| join(folder, &entry.name))
        .collect())
}

/// Returns every folder of notes on disk, `notes/` and `journal/` with all
/// the folders below them, as vault paths, for [`items_with_folders`]. A
/// front end that keeps the note index in memory keeps this list beside it.
pub fn note_folders<S: Storage + ?Sized>(storage: &S) -> Result<Vec<String>> {
    let mut found = Vec::new();
    // Only the folders of notes that exist: a vault can lack `journal/`.
    let mut pending: Vec<String> = folders_in(storage, VAULT_ROOT)?
        .into_iter()
        .filter(|path| NOTE_DIRS.contains(&path.as_str()))
        .collect();
    while let Some(folder) = pending.pop() {
        for path in folders_in(storage, &folder)? {
            let name = path.rsplit(SEPARATOR).next().unwrap_or_default();
            if holds_notes(name, &path) {
                pending.push(path);
            }
        }
        found.push(folder);
    }
    found.sort();
    Ok(found)
}

/// Returns the contents of a folder as [`items`] does, with the folders on
/// disk that have no note yet, such as a folder that a person just made.
/// `folders` holds vault paths of folders on disk, from [`folders_in`] or
/// [`note_folders`]; the ones directly in `folder` count. Hidden folders and
/// `notes/templates/` stay out, as they stay out of the note index.
pub fn items_with_folders(notes: &[Note], folder: &str, folders: &[String]) -> Vec<Item> {
    let mut found = items(notes, folder);
    let split = found
        .iter()
        .position(|item| matches!(item, Item::Note(_)))
        .unwrap_or(found.len());
    let mut shown: Vec<Item> = found.drain(..split).collect();
    for path in folders {
        let Some(name) = inside(path, folder).filter(|rest| !rest.contains(SEPARATOR)) else {
            continue;
        };
        let known = shown
            .iter()
            .any(|item| matches!(item, Item::Folder { path: other, .. } if other == path));
        if !name.is_empty() && holds_notes(name, path) && !known {
            shown.push(Item::Folder {
                name: name.to_string(),
                path: path.clone(),
                notes: 0,
            });
        }
    }
    shown.sort_by(|a, b| folder_name(a).cmp(folder_name(b)));
    shown.extend(found);
    shown
}

/// Returns the contents of a folder with its empty folders, reading the
/// folders from the storage. See [`items_with_folders`].
pub fn items_with_empty_folders<S: Storage + ?Sized>(
    storage: &S,
    notes: &[Note],
    folder: &str,
) -> Result<Vec<Item>> {
    Ok(items_with_folders(
        notes,
        folder,
        &folders_in(storage, folder)?,
    ))
}

/// Returns the name of a folder item, for the order of the folders.
fn folder_name(item: &Item) -> &str {
    match item {
        Item::Folder { name, .. } => name,
        Item::Note(_) => "",
    }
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
    fn a_folder_without_notes_shows_among_the_folders() {
        let notes = notes();
        let mut storage = crate::MemoryStorage::with_files(&[
            ("notes/a.md", "text\n"),
            ("notes/projects/plan.md", "text\n"),
            ("notes/templates/meeting.md", "# {{title}}\n"),
            ("notes/.obsidian/app.json", "{}\n"),
        ]);
        storage.create_dir("notes/ideas").unwrap();
        storage.create_dir("notes/zz").unwrap();
        assert_eq!(
            items_with_empty_folders(&storage, &notes, "notes").unwrap(),
            vec![
                folder("ideas", "notes/ideas", 0),
                folder("projects", "notes/projects", 2),
                folder("reading", "notes/reading", 1),
                folder("zz", "notes/zz", 0),
                Item::Note(1),
                Item::Note(5),
            ]
        );
        // A folder that does not exist has nothing in it.
        assert!(
            items_with_empty_folders(&storage, &notes, "no-such-folder")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_folders_of_notes_are_every_folder_below_notes_and_journal() {
        let mut storage = crate::MemoryStorage::with_files(&[
            ("todo.txt", "A task\n"),
            ("notes/a.md", "text\n"),
            ("notes/projects/kitchen/tiles.md", "text\n"),
            ("notes/templates/meeting.md", "# {{title}}\n"),
            ("notes/.obsidian/app.json", "{}\n"),
            ("journal/2026-11-27.md", "text\n"),
            ("other/x.md", "text\n"),
        ]);
        storage.create_dir("notes/ideas/later").unwrap();
        let folders = note_folders(&storage).unwrap();
        assert_eq!(
            folders,
            [
                "journal",
                "notes",
                "notes/ideas",
                "notes/ideas/later",
                "notes/projects",
                "notes/projects/kitchen",
            ]
        );
        // The list gives a folder its empty folders, and only the ones
        // directly in it.
        let notes = vec![Note::parse("notes/a.md", "text\n")];
        assert_eq!(
            items_with_folders(&notes, "notes", &folders),
            vec![
                folder("ideas", "notes/ideas", 0),
                folder("projects", "notes/projects", 0),
                Item::Note(0),
            ]
        );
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
