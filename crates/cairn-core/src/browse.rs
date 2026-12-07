//! The folders of the notes, for a front end that shows them, such as the
//! Notes tab of the full-screen interface. Cairn does not prescribe how a
//! person files notes, so a note can be in any folder below `notes/` and
//! `journal/`. This module builds the contents of one folder from the
//! paths of the notes and from the folders on disk.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::Result;
use crate::note::{JOURNAL_DIR, NOTE_DIRS, NOTES_DIR, Note, TEMPLATES_DIR};
use crate::storage::{HIDDEN_PREFIX, SEPARATOR, Storage, VAULT_ROOT, file_name, join, strip_dir};

/// A folder in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folder {
    /// The name of the folder, without the folders above it.
    pub name: String,
    /// The path of the folder from the vault folder.
    pub path: String,
    /// The number of notes in the folder and below it.
    pub notes: usize,
}

/// One thing in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A folder that has notes in it or below it, or that is on disk.
    Folder(Folder),
    /// A note, by its position in the note index.
    Note(usize),
}

/// Returns the contents of a folder: the folders in the order of their
/// names, and then the notes in the order of the note index. `folder` is a
/// path from the vault folder, and [`VAULT_ROOT`] is the vault folder
/// itself.
///
/// `folders` holds the vault paths of folders on disk, from [`folders_in`]
/// or [`note_folders`]. The ones directly in `folder` show too, with no
/// notes, so that a folder that a person just made is there to open.
/// Hidden folders and `notes/templates/` stay out, as they stay out of the
/// note index. With no `folders`, only a folder with notes below it shows.
pub fn items(notes: &[Note], folder: &str, folders: &[String]) -> Vec<Item> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut files = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let Some(rest) = strip_dir(&note.path, folder) else {
            continue;
        };
        match rest.split_once(SEPARATOR) {
            Some((name, _)) => *counts.entry(name).or_default() += 1,
            None => files.push(Item::Note(index)),
        }
    }
    for path in folders {
        let name = strip_dir(path, folder).unwrap_or_default();
        if !name.is_empty() && !name.contains(SEPARATOR) && holds_notes(name, path) {
            counts.entry(name).or_default();
        }
    }
    let mut items: Vec<Item> = counts
        .into_iter()
        .map(|(name, notes)| {
            Item::Folder(Folder {
                name: name.to_string(),
                path: join(folder, name),
                notes,
            })
        })
        .collect();
    items.extend(files);
    items
}

/// Returns true for a folder that holds notes. Such a folder is not hidden
/// and is not `notes/templates/`, as the note index reads the folders.
fn holds_notes(name: &str, path: &str) -> bool {
    !name.starts_with(HIDDEN_PREFIX) && path != TEMPLATES_DIR
}

/// Returns the folders that are directly in a folder on disk, as vault
/// paths, for [`items`].
pub fn folders_in<S: Storage + ?Sized>(storage: &S, folder: &str) -> Result<Vec<String>> {
    Ok(storage
        .list(folder)?
        .into_iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| join(folder, &entry.name))
        .collect())
}

/// Returns every folder of notes on disk, `notes/` and `journal/` with all
/// the folders below them, as vault paths, for [`items`]. A front end that
/// keeps the note index in memory keeps this list beside it.
pub fn note_folders<S: Storage + ?Sized>(storage: &S) -> Result<Vec<String>> {
    let mut found = Vec::new();
    // Start from the folders of notes that exist, because a vault can lack
    // `journal/`.
    let mut pending: Vec<String> = folders_in(storage, VAULT_ROOT)?
        .into_iter()
        .filter(|path| NOTE_DIRS.contains(&path.as_str()))
        .collect();
    while let Some(folder) = pending.pop() {
        for path in folders_in(storage, &folder)? {
            if holds_notes(file_name(&path), &path) {
                pending.push(path);
            }
        }
        found.push(folder);
    }
    found.sort();
    Ok(found)
}

/// The folder that the Notes tab opens in. It is the top of the folders of
/// that tab.
pub const HOME: &str = NOTES_DIR;

/// Returns the folder above a folder, for the Notes tab. Returns `None`
/// for a folder directly in the vault folder, such as `notes` and
/// `journal`. The tab does not show the vault folder, because the vault
/// folder has the todo files and no notes of its own.
pub fn parent(folder: &str) -> Option<&str> {
    crate::storage::parent(folder)
}

/// Returns the folder below `notes/` that a new note or a new folder gets
/// when a front end shows `folder`. [`crate::note::NewNote`] and
/// [`crate::note::create_folder`] take the result. The result is an empty
/// text for `notes` itself, and `projects/kitchen` for
/// `notes/projects/kitchen`. Returns `None` for a folder that takes no new
/// note. Such a folder is `notes/templates`, a folder below it, and every
/// folder outside `notes`, such as `journal`.
pub fn below_notes(folder: &str) -> Option<&str> {
    if folder == NOTES_DIR {
        return Some("");
    }
    let templates = folder == TEMPLATES_DIR || strip_dir(folder, TEMPLATES_DIR).is_some();
    strip_dir(folder, NOTES_DIR).filter(|_| !templates)
}

/// Returns true for `journal` and the folders below it. A front end names
/// the notes of these folders journal notes.
pub fn in_journal(folder: &str) -> bool {
    folder == JOURNAL_DIR || strip_dir(folder, JOURNAL_DIR).is_some()
}

/// Returns `folder` if it is on disk or has notes below it. Otherwise
/// returns the nearest folder above it that is, or [`HOME`]. A reload of
/// the vault can remove the folder that a front end shows, and the front
/// end then shows this folder. `folders` holds the folders on disk, from
/// [`note_folders`].
pub fn nearest_existing<'a>(notes: &[Note], folders: &[String], folder: &'a str) -> &'a str {
    let mut current = folder;
    loop {
        let exists = folders.iter().any(|known| known == current)
            || notes
                .iter()
                .any(|note| strip_dir(&note.path, current).is_some());
        if exists {
            return current;
        }
        match parent(current) {
            Some(above) => current = above,
            None => return HOME,
        }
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
        Item::Folder(Folder {
            name: name.to_string(),
            path: path.to_string(),
            notes,
        })
    }

    #[test]
    fn a_new_note_goes_below_notes_and_the_journal_has_its_own_notes() {
        assert_eq!(below_notes("notes"), Some(""));
        assert_eq!(
            below_notes("notes/projects/kitchen"),
            Some("projects/kitchen")
        );
        // The journal, the templates, and another folder take no new note.
        for folder in ["journal", "journal/old", "notes/templates", "notes-old"] {
            assert_eq!(below_notes(folder), None, "{folder}");
        }
        assert!(in_journal("journal"));
        assert!(in_journal("journal/old"));
        assert!(!in_journal("notes"));
        assert!(!in_journal("journal-old"));
    }

    #[test]
    fn a_folder_has_its_folders_and_then_its_notes() {
        let notes = notes();
        assert_eq!(
            items(&notes, VAULT_ROOT, &[]),
            vec![
                folder("journal", "journal", 1),
                folder("notes", "notes", 5),
                folder("notes-old", "notes-old", 1),
            ]
        );
        // A folder with a name that starts with the name of another folder
        // is another folder.
        assert_eq!(
            items(&notes, "notes", &[]),
            vec![
                folder("projects", "notes/projects", 2),
                folder("reading", "notes/reading", 1),
                Item::Note(1),
                Item::Note(5),
            ]
        );
        assert_eq!(
            items(&notes, "notes/projects", &[]),
            vec![
                folder("kitchen", "notes/projects/kitchen", 1),
                Item::Note(3),
            ]
        );
        assert_eq!(items(&notes, "journal", &[]), vec![Item::Note(0)]);
        assert!(items(&notes, "no-such-folder", &[]).is_empty());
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
        let on_disk = folders_in(&storage, "notes").unwrap();
        assert_eq!(
            on_disk,
            [
                "notes/.obsidian",
                "notes/ideas",
                "notes/projects",
                "notes/templates",
                "notes/zz",
            ]
        );
        assert_eq!(
            items(&notes, "notes", &on_disk),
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
        let missing = folders_in(&storage, "no-such-folder").unwrap();
        assert!(items(&notes, "no-such-folder", &missing).is_empty());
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
            items(&notes, "notes", &folders),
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

    #[test]
    fn a_folder_that_is_gone_gives_the_nearest_folder_that_is_there() {
        let notes = vec![Note::parse("notes/projects/plan.md", "text\n")];
        let folders = vec!["notes".to_string(), "notes/ideas".to_string()];
        let nearest = |folder| nearest_existing(&notes, &folders, folder);
        // A folder with notes and an empty folder on disk stay.
        assert_eq!(nearest("notes/projects"), "notes/projects");
        assert_eq!(nearest("notes/ideas"), "notes/ideas");
        // A folder that is gone gives the nearest folder above it.
        assert_eq!(nearest("notes/projects/kitchen/old"), "notes/projects");
        assert_eq!(nearest("notes/gone"), "notes");
        // A folder outside the notes gives the home folder.
        assert_eq!(nearest("journal"), HOME);
        assert_eq!(nearest("journal/2025"), HOME);
    }
}
