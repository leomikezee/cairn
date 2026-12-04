//! The file watcher of the full-screen interface. It reports that another
//! program, for example a sync tool or an editor, changed a file of the
//! vault, so that the interface can read the file again.

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use cairn_core::note::NOTE_EXTENSION;
use cairn_core::settings::SETTINGS_FILE;
use cairn_core::storage::HIDDEN_PREFIX;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// The end of the name of a todo file and of the pomodoro log.
const LIST_EXTENSION: &str = ".txt";

/// The part of the vault that a changed file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A todo file.
    Lists,
    /// A note.
    Notes,
    /// The settings file of the vault.
    Settings,
}

/// The changes that the watcher reported since the last call of
/// [`Watch::take`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pending {
    pub lists: bool,
    pub notes: bool,
    pub settings: bool,
}

impl Pending {
    pub fn is_empty(self) -> bool {
        !self.lists && !self.notes && !self.settings
    }

    fn add(&mut self, change: Change) {
        match change {
            Change::Lists => self.lists = true,
            Change::Notes => self.notes = true,
            Change::Settings => self.settings = true,
        }
    }
}

/// A watcher that runs until it is dropped.
pub struct Watch {
    /// The watcher of the operating system. It stops when it is dropped,
    /// so this field keeps it alive.
    _watcher: RecommendedWatcher,
    changes: Receiver<Change>,
    pending: Pending,
}

impl Watch {
    /// Starts to watch the vault folder. Returns `None` if the operating
    /// system cannot watch the folder. The interface then works without
    /// the watcher, and the person reloads with a key.
    pub fn start(root: &Path) -> Option<Watch> {
        let (sender, changes) = channel();
        // The operating system can report a path through another name of
        // the folder, for example after a symbolic link. Accept both names.
        let mut roots = vec![root.to_path_buf()];
        if let Ok(real) = root.canonicalize() {
            roots.push(real);
        }
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
                let Ok(event) = result else {
                    return;
                };
                // A read of a file is not a change.
                if event.kind.is_access() {
                    return;
                }
                for path in &event.paths {
                    if let Some(change) = classify(&roots, path) {
                        // The send fails only after the interface closed.
                        let _ = sender.send(change);
                    }
                }
            })
            .ok()?;
        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        Some(Watch {
            _watcher: watcher,
            changes,
            pending: Pending::default(),
        })
    }

    /// Collects the reports that arrived. Returns true if a change waits.
    pub fn poll(&mut self) -> bool {
        while let Ok(change) = self.changes.try_recv() {
            self.pending.add(change);
        }
        !self.pending.is_empty()
    }

    /// Returns the changes that wait, and forgets them.
    pub fn take(&mut self) -> Pending {
        std::mem::take(&mut self.pending)
    }
}

/// Returns the part of the vault that a path belongs to. Returns `None`
/// for a file that Cairn does not read: a hidden file or a file in a hidden
/// folder, such as `.git`, and a file with another extension, such as the
/// temporary file of an editor.
fn classify(roots: &[PathBuf], path: &Path) -> Option<Change> {
    // Look only at the part of the path inside the vault. A folder above
    // the vault can have a hidden name, and that does not hide the vault.
    let relative = roots
        .iter()
        .find_map(|root| path.strip_prefix(root).ok())
        .or_else(|| path.file_name().map(Path::new))?;
    let hidden = relative.components().any(|component| match component {
        Component::Normal(name) => name.to_string_lossy().starts_with(HIDDEN_PREFIX),
        _ => false,
    });
    if hidden {
        return None;
    }
    let name = relative.file_name()?.to_string_lossy();
    if relative == Path::new(SETTINGS_FILE) {
        Some(Change::Settings)
    } else if name.ends_with(NOTE_EXTENSION) {
        Some(Change::Notes)
    } else if name.ends_with(LIST_EXTENSION) {
        Some(Change::Lists)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(path: &str) -> Option<Change> {
        classify(&[PathBuf::from("/home/you/vault")], Path::new(path))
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
        assert_eq!(kind("/home/you/vault/cairn.toml"), Some(Change::Settings));
        // Only the settings file in the vault root is the settings file.
        assert_eq!(kind("/home/you/vault/notes/cairn.toml"), None);
        // Cairn does not read these files.
        for path in [
            "/home/you/vault/.git/index",
            "/home/you/vault/.git/notes.txt",
            "/home/you/vault/.todo.txt.swp",
            "/home/you/vault/notes/.hidden.md",
            "/home/you/vault/attachments/photo.png",
            "/home/you/vault/todo.txt~",
        ] {
            assert_eq!(kind(path), None, "{path}");
        }
        // A hidden folder above the vault does not hide the vault.
        let roots = [PathBuf::from("/tmp/.hidden/vault")];
        assert_eq!(
            classify(&roots, Path::new("/tmp/.hidden/vault/todo.txt")),
            Some(Change::Lists)
        );
        // A path outside every known name of the vault counts by its name.
        assert_eq!(
            classify(&roots, Path::new("/other/.name/todo.txt")),
            Some(Change::Lists)
        );
    }

    #[test]
    fn the_changes_wait_until_they_are_taken() {
        let mut pending = Pending::default();
        assert!(pending.is_empty());
        pending.add(Change::Notes);
        pending.add(Change::Notes);
        assert_eq!(
            pending,
            Pending {
                lists: false,
                notes: true,
                settings: false,
            }
        );
        pending.add(Change::Lists);
        assert!(!pending.is_empty());
        assert!(std::mem::take(&mut pending).lists);
        assert!(pending.is_empty());
    }

    #[test]
    fn the_watcher_reports_a_change_of_a_todo_file() {
        let vault = tempfile::tempdir().unwrap();
        let Some(mut watch) = Watch::start(vault.path()) else {
            // This system cannot watch a folder, so there is nothing to
            // test.
            return;
        };
        std::fs::write(vault.path().join("todo.txt"), "A task\n").unwrap();
        // The report comes from another thread. Wait for it, but not for
        // ever.
        for _ in 0..100 {
            if watch.poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(watch.take().lists);
    }
}
