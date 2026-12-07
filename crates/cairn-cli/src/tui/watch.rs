//! The file watcher of the full-screen interface. It reports that another
//! program, for example a sync tool or an editor, changed a file of the
//! vault, so that the interface can read the file again.
//!
//! `cairn_core::watch` decides which part of the vault a changed path
//! belongs to, the same way for the web app.

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use cairn_core::watch::{Change, classify_path};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// The changes that the watcher reported between two calls of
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
            // The interface reads the timer at each tick, so a change of
            // the timer file needs no reload.
            Change::Timer => {}
        }
    }
}

/// A watcher that runs until it is dropped.
pub struct Watch {
    /// The watcher of the operating system. It stops when it is dropped,
    /// so this field keeps it alive.
    _watcher: RecommendedWatcher,
    changes: Receiver<Change>,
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
                    if let Some(change) = classify_path(&roots, path) {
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
        })
    }

    /// Returns the changes that arrived since the last call. Returns `None`
    /// if nothing changed.
    pub fn take(&mut self) -> Option<Pending> {
        let mut pending = Pending::default();
        for change in self.changes.try_iter() {
            pending.add(change);
        }
        (!pending.is_empty()).then_some(pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // A change of the timer file needs no reload.
        pending.add(Change::Timer);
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
            if let Some(pending) = watch.take() {
                assert!(pending.lists);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the watcher reported no change");
    }
}
