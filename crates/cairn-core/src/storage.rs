//! Access to the files of a vault.
//!
//! `cairn-core` does not open files directly. Each platform supplies a
//! [`Storage`]. [`DirStorage`] is a directory on a computer or a server,
//! and the tests use [`MemoryStorage`].
//!
//! A vault path is relative to the vault root and uses `/` as the separator.
//! A vault path does not start with `/` and does not contain `..`.

use std::collections::{BTreeMap, BTreeSet};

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

/// One file or one directory in a directory of the vault.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DirEntry {
    /// The name, without the path of the directory.
    pub name: String,
    pub is_dir: bool,
}

/// The files of a vault. A platform implements `list`, `read`, `write`,
/// `remove`, and `create_dir`. `exists` has a default that reads the file,
/// and a platform can replace it with a faster check.
pub trait Storage {
    /// Returns the files and the directories directly in `dir`, sorted by
    /// name. [`VAULT_ROOT`] means the vault root. Returns an empty list if
    /// the directory does not exist.
    fn list(&self, dir: &str) -> Result<Vec<DirEntry>>;

    /// Returns the text of the file. Returns `None` if the file does not
    /// exist.
    fn read(&self, path: &str) -> Result<Option<String>>;

    /// Returns true if the file exists.
    fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.read(path)?.is_some())
    }

    /// Creates or replaces a file. Creates the parent directories if they do
    /// not exist. A reader must never see a partial file.
    fn write(&mut self, path: &str, contents: &str) -> Result<()>;

    /// Deletes a file. Succeeds if the file does not exist.
    fn remove(&mut self, path: &str) -> Result<()>;

    /// Creates a directory and its parent directories. Returns false if the
    /// directory already exists. A new vault needs this function, because
    /// its note folders start empty.
    fn create_dir(&mut self, dir: &str) -> Result<bool>;
}

/// Joins a directory and a name into a vault path. A name in
/// [`VAULT_ROOT`] is the name alone.
pub fn join(dir: &str, name: &str) -> String {
    if dir == VAULT_ROOT {
        name.to_string()
    } else {
        format!("{dir}{SEPARATOR}{name}")
    }
}

/// Returns the part of a vault path after a directory. Returns `None` if
/// the path is not in the directory or below it. Every path is below
/// [`VAULT_ROOT`]. A directory with a name that starts with the name of
/// `dir`, such as `notes-old` for `notes`, is another directory.
pub fn strip_dir<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    if dir == VAULT_ROOT {
        return Some(path);
    }
    path.strip_prefix(dir)?.strip_prefix(SEPARATOR)
}

/// Returns the last part of a vault path: the name of the file or of the
/// directory, without the directories above it.
pub fn file_name(path: &str) -> &str {
    path.rsplit(SEPARATOR).next().unwrap_or(path)
}

/// Returns the directory above a vault path. Returns `None` for a path
/// directly in the vault root.
pub fn parent(path: &str) -> Option<&str> {
    path.rsplit_once(SEPARATOR).map(|(above, _)| above)
}

/// Checks that a file still has the text `base`, which a front end read
/// before a person changed it. Returns false if the file does not exist,
/// and [`Error::Changed`] if the file has another text now. A front end
/// then writes nothing, so it never writes over the change of another
/// program.
pub fn unchanged<S: Storage + ?Sized>(storage: &S, path: &str, base: &str) -> Result<bool> {
    match storage.read(path)? {
        None => Ok(false),
        Some(text) if text == base => Ok(true),
        Some(_) => Err(Error::Changed(path.to_string())),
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
        let entries = storage.list(&current)?;
        let visible = |entry: &&DirEntry| !entry.name.starts_with(HIDDEN_PREFIX);
        for entry in entries.iter().filter(visible) {
            if !entry.is_dir {
                found.push(join(&current, &entry.name));
            }
        }
        // `pop` takes from the end of the stack. Push the directories in
        // reverse so that the walk visits them in sorted order.
        for entry in entries.iter().rev().filter(visible) {
            if entry.is_dir {
                pending.push(join(&current, &entry.name));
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
    /// The directories that `create_dir` made, each with a separator at
    /// the end. A directory that has a file needs no entry here.
    dirs: BTreeSet<String>,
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

    /// For each file and each created directory in `dir` or its
    /// subdirectories, returns the path relative to `dir`. The path of a
    /// created directory ends with the separator.
    fn below<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.files
            .keys()
            .chain(&self.dirs)
            .filter_map(move |path| strip_dir(path, dir))
            // The entry of `dir` itself is not below it.
            .filter(|rest| !rest.is_empty())
    }
}

impl Storage for MemoryStorage {
    fn list(&self, dir: &str) -> Result<Vec<DirEntry>> {
        // The first part of each path below `dir` is an entry. The entry is
        // a directory if the path has more parts.
        let mut entries: Vec<DirEntry> = self
            .below(dir)
            .map(|rest| match rest.split_once(SEPARATOR) {
                Some((first, _)) => DirEntry {
                    name: first.to_string(),
                    is_dir: true,
                },
                None => DirEntry {
                    name: rest.to_string(),
                    is_dir: false,
                },
            })
            .collect();
        // Sort by name, as `DirStorage` does. The order of the paths is not
        // the order of the names. `notes-old/a.md` comes before
        // `notes/a.md`, and `notes` comes before `notes-old`.
        entries.sort();
        entries.dedup();
        Ok(entries)
    }

    fn read(&self, path: &str) -> Result<Option<String>> {
        check_path(path)?;
        Ok(self.files.get(path).cloned())
    }

    fn exists(&self, path: &str) -> Result<bool> {
        check_path(path)?;
        Ok(self.files.contains_key(path))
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

    fn create_dir(&mut self, dir: &str) -> Result<bool> {
        check_path(dir)?;
        let key = format!("{dir}{SEPARATOR}");
        if self.dirs.contains(&key) || self.below(dir).next().is_some() {
            return Ok(false);
        }
        self.dirs.insert(key);
        Ok(true)
    }
}

pub use dir::DirStorage;

mod dir {
    use std::fs;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    use super::{DirEntry, SEPARATOR, Storage, VAULT_ROOT, check_path};
    use crate::error::{Error, Result};

    /// The start and the end of the name of a temporary file.
    const TEMP_PREFIX: &str = ".cairn-";
    const TEMP_SUFFIX: &str = ".tmp";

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
            if dir == VAULT_ROOT {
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
    }

    impl Storage for DirStorage {
        fn list(&self, dir: &str) -> Result<Vec<DirEntry>> {
            let full = self.resolve_dir(dir)?;
            let Some(read) = or_missing(fs::read_dir(&full).map(Some), None, "list", &full)? else {
                return Ok(Vec::new());
            };
            let mut entries = Vec::new();
            for entry in read {
                let entry = entry.map_err(|error| failed("list", &full, &error))?;
                // Follow symlinks, so that a symlink to a notes folder works.
                let is_dir = match fs::metadata(entry.path()) {
                    Ok(metadata) => metadata.is_dir(),
                    // A symlink with no target is not a file and not a
                    // directory.
                    Err(_) => continue,
                };
                // A name that is not valid Unicode cannot be a vault path.
                if let Ok(name) = entry.file_name().into_string() {
                    entries.push(DirEntry { name, is_dir });
                }
            }
            entries.sort();
            Ok(entries)
        }

        fn read(&self, path: &str) -> Result<Option<String>> {
            let full = self.resolve(path)?;
            or_missing(fs::read_to_string(&full).map(Some), None, "read", &full)
        }

        fn exists(&self, path: &str) -> Result<bool> {
            let full = self.resolve(path)?;
            let is_file = fs::metadata(&full).map(|metadata| metadata.is_file());
            or_missing(is_file, false, "read", &full)
        }

        fn write(&mut self, path: &str, contents: &str) -> Result<()> {
            let full = self.resolve(path)?;
            // If the file is a symlink, write the file that the symlink
            // names. A rename over the symlink would replace the symlink
            // with a regular file. A file that does not exist yet has no
            // other name, so its path stays as it is.
            let full = fs::canonicalize(&full).unwrap_or(full);
            let parent = full.parent().unwrap_or(&self.root).to_path_buf();
            fs::create_dir_all(&parent).map_err(|error| failed("create", &parent, &error))?;
            // Write a temporary file in the same directory, then rename it
            // to the final name. After a crash, or during a sync, no reader
            // sees a partial file.
            let mut temp = tempfile::Builder::new()
                .prefix(TEMP_PREFIX)
                .suffix(TEMP_SUFFIX)
                .tempfile_in(&parent)
                .map_err(|error| failed("write", &full, &error))?;
            temp.write_all(contents.as_bytes())
                .map_err(|error| failed("write", &full, &error))?;
            temp.as_file()
                .sync_all()
                .map_err(|error| failed("write", &full, &error))?;
            // A temporary file is readable only by its owner. Copy the
            // permissions of the existing file, so that the people who
            // could read the file before can still read it.
            if let Ok(metadata) = fs::metadata(&full) {
                fs::set_permissions(temp.path(), metadata.permissions())
                    .map_err(|error| failed("write", &full, &error))?;
            }
            temp.persist(&full)
                .map_err(|error| failed("write", &full, &error.error))?;
            Ok(())
        }

        fn remove(&mut self, path: &str) -> Result<()> {
            let full = self.resolve(path)?;
            or_missing(fs::remove_file(&full), (), "remove", &full)
        }

        fn create_dir(&mut self, dir: &str) -> Result<bool> {
            let full = self.resolve(dir)?;
            // `is_dir` follows a symlink, so a symlink to a folder counts.
            if full.is_dir() {
                return Ok(false);
            }
            fs::create_dir_all(&full).map_err(|error| failed("create", &full, &error))?;
            Ok(true)
        }
    }

    /// Returns the value of a file operation, or `missing` if the file or
    /// the directory does not exist. Any other failure is an error.
    /// `action` is the verb of the operation, for the message.
    fn or_missing<T>(result: io::Result<T>, missing: T, action: &str, path: &Path) -> Result<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(missing),
            Err(error) => Err(failed(action, path, &error)),
        }
    }

    /// Returns the error for a file operation. `action` is the verb of the
    /// operation, for the message.
    fn failed(action: &str, path: &Path, error: &io::Error) -> Error {
        Error::Storage(format!("cannot {action} {}: {error}", path.display()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::storage::tests::names;
        use crate::storage::walk;

        #[test]
        fn writes_reads_lists_and_removes_files() {
            let temp = tempfile::tempdir().unwrap();
            let mut storage = DirStorage::new(temp.path());

            assert_eq!(storage.read("todo.txt").unwrap(), None);
            assert!(!storage.exists("todo.txt").unwrap());
            assert!(storage.list("notes").unwrap().is_empty());

            storage.write("todo.txt", "one\n").unwrap();
            storage.write("todo.txt", "one\ntwo\n").unwrap();
            storage.write("notes/a.md", "A").unwrap();
            storage.write("notes/deep/b.md", "B").unwrap();

            assert_eq!(
                storage.read("todo.txt").unwrap().as_deref(),
                Some("one\ntwo\n")
            );
            assert!(storage.exists("todo.txt").unwrap());
            // A directory is not a file.
            assert!(!storage.exists("notes").unwrap());
            assert_eq!(names(&storage, ""), vec!["notes/", "todo.txt"]);
            assert_eq!(names(&storage, "notes"), vec!["a.md", "deep/"]);
            assert_eq!(
                walk(&storage, "notes").unwrap(),
                vec!["notes/a.md", "notes/deep/b.md"]
            );

            storage.remove("todo.txt").unwrap();
            storage.remove("todo.txt").unwrap();
            assert_eq!(storage.read("todo.txt").unwrap(), None);
        }

        #[test]
        fn creates_a_directory_and_its_parents_once() {
            let temp = tempfile::tempdir().unwrap();
            let mut storage = DirStorage::new(temp.path().join("vault"));
            assert!(storage.create_dir("notes/templates").unwrap());
            assert!(temp.path().join("vault/notes/templates").is_dir());
            assert!(!storage.create_dir("notes/templates").unwrap());
            assert!(!storage.create_dir("notes").unwrap());
            assert!(storage.create_dir("../out").is_err());
        }

        #[test]
        fn refuses_paths_that_leave_the_vault() {
            let temp = tempfile::tempdir().unwrap();
            let mut storage = DirStorage::new(temp.path());
            for path in ["../x", "/etc/passwd", "a/../../x", "a//b", "", "a\\b"] {
                assert!(storage.read(path).is_err(), "{path:?}");
                assert!(storage.exists(path).is_err(), "{path:?}");
                assert!(storage.write(path, "x").is_err(), "{path:?}");
            }
        }

        #[cfg(unix)]
        #[test]
        fn a_write_keeps_a_symlink_and_changes_its_target() {
            let vault = tempfile::tempdir().unwrap();
            let elsewhere = tempfile::tempdir().unwrap();
            let target = elsewhere.path().join("shared-todo.txt");
            fs::write(&target, "one\n").unwrap();
            let link = vault.path().join("todo.txt");
            std::os::unix::fs::symlink(&target, &link).unwrap();

            let mut storage = DirStorage::new(vault.path());
            storage.write("todo.txt", "one\ntwo\n").unwrap();

            assert!(
                fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(fs::read_to_string(&target).unwrap(), "one\ntwo\n");
            assert_eq!(
                storage.read("todo.txt").unwrap().as_deref(),
                Some("one\ntwo\n")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the names of the entries of a directory. The name of a
    /// directory ends with the separator.
    pub(crate) fn names<S: Storage>(storage: &S, dir: &str) -> Vec<String> {
        let entries = storage.list(dir).unwrap();
        entries
            .into_iter()
            .map(|entry| match entry.is_dir {
                true => format!("{}{SEPARATOR}", entry.name),
                false => entry.name,
            })
            .collect()
    }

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
            names(&storage, ""),
            vec!["notes/", "notesfile.md", "todo.txt"]
        );
        assert_eq!(names(&storage, "notes"), vec!["a.md", "deep/"]);
        assert!(storage.list("missing").unwrap().is_empty());
        assert!(storage.exists("notes/a.md").unwrap());
        assert!(!storage.exists("notes").unwrap());
        assert!(!storage.exists("missing.md").unwrap());
    }

    #[test]
    fn memory_storage_lists_an_empty_directory_that_it_created() {
        let mut storage = MemoryStorage::with_files(&[("notes/a.md", "")]);
        assert!(storage.create_dir("journal").unwrap());
        assert!(storage.create_dir("notes/templates").unwrap());
        assert_eq!(names(&storage, ""), vec!["journal/", "notes/"]);
        assert_eq!(names(&storage, "notes"), vec!["a.md", "templates/"]);
        assert!(names(&storage, "journal").is_empty());
        // A directory that exists, with or without a file, is not created
        // again.
        assert!(!storage.create_dir("journal").unwrap());
        assert!(!storage.create_dir("notes").unwrap());
        assert!(storage.create_dir("../out").is_err());
    }

    #[test]
    fn memory_storage_lists_directories_in_the_order_of_their_names() {
        let storage = MemoryStorage::with_files(&[
            ("notes/a.md", ""),
            ("notes-old/a.md", ""),
            ("b/a.md", ""),
        ]);
        assert_eq!(names(&storage, ""), vec!["b/", "notes/", "notes-old/"]);
    }

    #[test]
    fn a_path_has_its_parts() {
        assert_eq!(join("notes", "a.md"), "notes/a.md");
        assert_eq!(join(VAULT_ROOT, "todo.txt"), "todo.txt");
        assert_eq!(strip_dir("notes/deep/a.md", "notes"), Some("deep/a.md"));
        assert_eq!(strip_dir("notes/a.md", VAULT_ROOT), Some("notes/a.md"));
        // A folder with a name that starts with the name of another folder
        // is another folder, and a folder is not below itself.
        assert_eq!(strip_dir("notes-old/a.md", "notes"), None);
        assert_eq!(strip_dir("notes", "notes"), None);
        assert_eq!(file_name("notes/deep/a.md"), "a.md");
        assert_eq!(file_name("todo.txt"), "todo.txt");
        assert_eq!(parent("notes/deep/a.md"), Some("notes/deep"));
        assert_eq!(parent("todo.txt"), None);
    }

    #[test]
    fn a_file_is_unchanged_while_it_has_the_text_that_was_read() {
        let storage = MemoryStorage::with_files(&[("notes/a.md", "one\n")]);
        assert_eq!(unchanged(&storage, "notes/a.md", "one\n"), Ok(true));
        assert_eq!(
            unchanged(&storage, "notes/a.md", "two\n"),
            Err(Error::Changed("notes/a.md".to_string()))
        );
        assert_eq!(unchanged(&storage, "notes/b.md", "one\n"), Ok(false));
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
