//! Access to the files of a vault.
//!
//! `cairn-core` does not open files directly. Each platform supplies a
//! [`Storage`]: a directory on a computer, a security-scoped folder on iOS,
//! or browser storage on the web. Tests use [`MemoryStorage`].
//!
//! A vault path is relative to the vault root and uses `/` as the separator.
//! A vault path does not start with `/` and does not contain `..`.

use std::collections::BTreeMap;

use crate::error::{Error, Result};

/// The separator between the parts of a vault path.
pub const SEPARATOR: char = '/';
/// The vault path of the vault root.
pub const VAULT_ROOT: &str = "";
/// The first character of the name of a hidden file or directory.
pub const HIDDEN_PREFIX: char = '.';
/// The path part that means the directory itself.
const CURRENT_DIR: &str = ".";
/// The path part that means the directory above.
const PARENT_DIR: &str = "..";
/// The separator of paths on Windows. A vault path must not contain it.
const WINDOWS_SEPARATOR: char = '\\';

pub trait Storage {
    /// Returns the sorted names of the files directly in `dir`. The value
    /// `""` means the vault root. Returns an empty list if the directory
    /// does not exist.
    fn list_files(&self, dir: &str) -> Result<Vec<String>>;

    /// Returns the sorted names of the directories directly in `dir`.
    fn list_dirs(&self, dir: &str) -> Result<Vec<String>>;

    /// Returns the text of the file. Returns `None` if the file does not
    /// exist.
    fn read(&self, path: &str) -> Result<Option<String>>;

    /// Creates or replaces a file. Creates the parent directories if they do
    /// not exist. A reader must never see a partial file.
    fn write(&mut self, path: &str, contents: &str) -> Result<()>;

    /// Deletes a file. Succeeds if the file does not exist.
    fn remove(&mut self, path: &str) -> Result<()>;
}

/// Joins a directory and a name into a vault path.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}{SEPARATOR}{name}")
    }
}

/// Returns the paths of all files in `dir` and in its subdirectories. For
/// each directory, the sorted files come first and the subdirectories
/// follow in sorted order. Skips files and directories with names that
/// start with a dot.
pub fn walk<S: Storage + ?Sized>(storage: &S, dir: &str) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_string()];
    while let Some(current) = pending.pop() {
        for name in storage.list_files(&current)? {
            if !name.starts_with(HIDDEN_PREFIX) {
                found.push(join(&current, &name));
            }
        }
        let mut dirs = storage.list_dirs(&current)?;
        // `pop` takes from the end of the stack. Push the directories in
        // reverse so that the walk visits them in sorted order.
        dirs.reverse();
        for name in dirs {
            if !name.starts_with(HIDDEN_PREFIX) {
                pending.push(join(&current, &name));
            }
        }
    }
    Ok(found)
}

fn check_path(path: &str) -> Result<()> {
    let bad = path.is_empty()
        || path.starts_with(SEPARATOR)
        || path.contains(WINDOWS_SEPARATOR)
        || path
            .split(SEPARATOR)
            .any(|part| part.is_empty() || part == CURRENT_DIR || part == PARENT_DIR);
    if bad {
        Err(Error::Invalid(format!(
            "{path:?} is not a valid vault path"
        )))
    } else {
        Ok(())
    }
}

/// Storage that keeps the files of a vault in memory. Tests use it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryStorage {
    files: BTreeMap<String, String>,
}

impl MemoryStorage {
    pub fn new() -> MemoryStorage {
        MemoryStorage::default()
    }

    /// Builds a vault from `(path, contents)` pairs.
    pub fn with_files(files: &[(&str, &str)]) -> MemoryStorage {
        let mut storage = MemoryStorage::new();
        for (path, contents) in files {
            storage.files.insert(path.to_string(), contents.to_string());
        }
        storage
    }

    /// For each file in `dir` or its subdirectories, returns the path of the
    /// file relative to `dir`.
    fn below<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.files.keys().filter_map(move |path| {
            if dir.is_empty() {
                Some(path.as_str())
            } else {
                path.strip_prefix(dir)?.strip_prefix(SEPARATOR)
            }
        })
    }
}

impl Storage for MemoryStorage {
    fn list_files(&self, dir: &str) -> Result<Vec<String>> {
        Ok(self
            .below(dir)
            .filter(|rest| !rest.contains(SEPARATOR))
            .map(str::to_string)
            .collect())
    }

    fn list_dirs(&self, dir: &str) -> Result<Vec<String>> {
        let mut dirs: Vec<String> = self
            .below(dir)
            .filter_map(|rest| rest.split_once(SEPARATOR))
            .map(|(first, _)| first.to_string())
            .collect();
        dirs.dedup();
        Ok(dirs)
    }

    fn read(&self, path: &str) -> Result<Option<String>> {
        check_path(path)?;
        Ok(self.files.get(path).cloned())
    }

    fn write(&mut self, path: &str, contents: &str) -> Result<()> {
        check_path(path)?;
        self.files.insert(path.to_string(), contents.to_string());
        Ok(())
    }

    fn remove(&mut self, path: &str) -> Result<()> {
        check_path(path)?;
        self.files.remove(path);
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
pub use dir::DirStorage;

#[cfg(not(target_family = "wasm"))]
mod dir {
    use std::fmt;
    use std::fs;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    use super::{check_path, Storage, SEPARATOR};
    use crate::error::{Error, Result};

    /// The start and the end of the name of a temporary file.
    const TEMP_PREFIX: &str = ".cairn-";
    const TEMP_SUFFIX: &str = ".tmp";

    /// The operation that failed, for an error message.
    #[derive(Debug, Clone, Copy)]
    enum Action {
        List,
        Read,
        Create,
        Write,
        Remove,
    }

    impl fmt::Display for Action {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(match self {
                Action::List => "list",
                Action::Read => "read",
                Action::Create => "create",
                Action::Write => "write",
                Action::Remove => "remove",
            })
        }
    }

    /// Storage that keeps the files of a vault in a directory on disk.
    #[derive(Debug, Clone)]
    pub struct DirStorage {
        root: PathBuf,
    }

    impl DirStorage {
        pub fn new(root: impl Into<PathBuf>) -> DirStorage {
            DirStorage { root: root.into() }
        }

        pub fn root(&self) -> &Path {
            &self.root
        }

        fn resolve_dir(&self, dir: &str) -> Result<PathBuf> {
            if dir.is_empty() {
                Ok(self.root.clone())
            } else {
                self.resolve(dir)
            }
        }

        fn resolve(&self, path: &str) -> Result<PathBuf> {
            check_path(path)?;
            let mut full = self.root.clone();
            for part in path.split(SEPARATOR) {
                full.push(part);
            }
            Ok(full)
        }

        fn list(&self, dir: &str, want_dirs: bool) -> Result<Vec<String>> {
            let full = self.resolve_dir(dir)?;
            let entries = match fs::read_dir(&full) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(failed(Action::List, &full, &error)),
            };
            let mut names = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|error| failed(Action::List, &full, &error))?;
                // Follow symlinks, so that a symlink to a notes folder works.
                let is_dir = match fs::metadata(entry.path()) {
                    Ok(metadata) => metadata.is_dir(),
                    // A symlink with no target is not a file and not a
                    // directory.
                    Err(_) => continue,
                };
                if is_dir != want_dirs {
                    continue;
                }
                // A name that is not valid Unicode cannot be a vault path.
                if let Ok(name) = entry.file_name().into_string() {
                    names.push(name);
                }
            }
            names.sort();
            Ok(names)
        }
    }

    impl Storage for DirStorage {
        fn list_files(&self, dir: &str) -> Result<Vec<String>> {
            self.list(dir, false)
        }

        fn list_dirs(&self, dir: &str) -> Result<Vec<String>> {
            self.list(dir, true)
        }

        fn read(&self, path: &str) -> Result<Option<String>> {
            let full = self.resolve(path)?;
            match fs::read_to_string(&full) {
                Ok(text) => Ok(Some(text)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(failed(Action::Read, &full, &error)),
            }
        }

        fn write(&mut self, path: &str, contents: &str) -> Result<()> {
            let full = self.resolve(path)?;
            let parent = full.parent().unwrap_or(&self.root).to_path_buf();
            fs::create_dir_all(&parent).map_err(|error| failed(Action::Create, &parent, &error))?;
            // Write a temporary file in the same directory, then rename it
            // to the final name. After a crash, or during a sync, no reader
            // sees a partial file.
            let mut temp = tempfile::Builder::new()
                .prefix(TEMP_PREFIX)
                .suffix(TEMP_SUFFIX)
                .tempfile_in(&parent)
                .map_err(|error| failed(Action::Write, &full, &error))?;
            temp.write_all(contents.as_bytes())
                .map_err(|error| failed(Action::Write, &full, &error))?;
            temp.as_file()
                .sync_all()
                .map_err(|error| failed(Action::Write, &full, &error))?;
            // A temporary file is readable only by its owner. Copy the
            // permissions of the existing file, so that the people who
            // could read the file before can still read it.
            if let Ok(metadata) = fs::metadata(&full) {
                fs::set_permissions(temp.path(), metadata.permissions())
                    .map_err(|error| failed(Action::Write, &full, &error))?;
            }
            temp.persist(&full)
                .map_err(|error| failed(Action::Write, &full, &error.error))?;
            Ok(())
        }

        fn remove(&mut self, path: &str) -> Result<()> {
            let full = self.resolve(path)?;
            match fs::remove_file(&full) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(failed(Action::Remove, &full, &error)),
            }
        }
    }

    fn failed(action: Action, path: &Path, error: &io::Error) -> Error {
        Error::Storage(format!("cannot {action} {}: {error}", path.display()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::storage::walk;

        #[test]
        fn writes_reads_lists_and_removes_files() {
            let temp = tempfile::tempdir().unwrap();
            let mut storage = DirStorage::new(temp.path());

            assert_eq!(storage.read("todo.txt").unwrap(), None);
            assert!(storage.list_files("notes").unwrap().is_empty());

            storage.write("todo.txt", "one\n").unwrap();
            storage.write("todo.txt", "one\ntwo\n").unwrap();
            storage.write("notes/a.md", "A").unwrap();
            storage.write("notes/deep/b.md", "B").unwrap();

            assert_eq!(
                storage.read("todo.txt").unwrap().as_deref(),
                Some("one\ntwo\n")
            );
            assert_eq!(storage.list_files("").unwrap(), vec!["todo.txt"]);
            assert_eq!(storage.list_dirs("").unwrap(), vec!["notes"]);
            assert_eq!(
                walk(&storage, "notes").unwrap(),
                vec!["notes/a.md", "notes/deep/b.md"]
            );

            storage.remove("todo.txt").unwrap();
            storage.remove("todo.txt").unwrap();
            assert_eq!(storage.read("todo.txt").unwrap(), None);
        }

        #[test]
        fn refuses_paths_that_leave_the_vault() {
            let temp = tempfile::tempdir().unwrap();
            let mut storage = DirStorage::new(temp.path());
            for path in ["../x", "/etc/passwd", "a/../../x", "a//b", "", "a\\b"] {
                assert!(storage.read(path).is_err(), "{path:?}");
                assert!(storage.write(path, "x").is_err(), "{path:?}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_storage_lists_one_level_at_a_time() {
        let storage = MemoryStorage::with_files(&[
            ("todo.txt", ""),
            ("notes/a.md", ""),
            ("notes/deep/b.md", ""),
            ("notes/deep/c.md", ""),
            ("notesfile.md", ""),
        ]);
        assert_eq!(
            storage.list_files("").unwrap(),
            vec!["notesfile.md", "todo.txt"]
        );
        assert_eq!(storage.list_dirs("").unwrap(), vec!["notes"]);
        assert_eq!(storage.list_files("notes").unwrap(), vec!["a.md"]);
        assert_eq!(storage.list_dirs("notes").unwrap(), vec!["deep"]);
        assert_eq!(storage.list_files("missing").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn walk_finds_nested_files_and_skips_hidden_ones() {
        let storage = MemoryStorage::with_files(&[
            ("notes/b.md", ""),
            ("notes/a/z.md", ""),
            ("notes/a/y/x.md", ""),
            ("notes/.trash/gone.md", ""),
            ("notes/.hidden.md", ""),
            ("other/skip.md", ""),
        ]);
        assert_eq!(
            walk(&storage, "notes").unwrap(),
            vec!["notes/b.md", "notes/a/z.md", "notes/a/y/x.md"]
        );
    }
}
