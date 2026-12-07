//! The names of the todo lists, and the references to one line of a list.
//!
//! A person and a program name a task by its list and its line, as in
//! `todo:3`. A listing adds the code of the line, as in `todo:3:k7q`, so
//! that a later command acts only on a line that did not change.

use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};
use crate::task::Task;

/// The file names of the three todo lists.
pub const INBOX_FILE: &str = "inbox.txt";
pub const TODO_FILE: &str = "todo.txt";
pub const DONE_FILE: &str = "done.txt";

/// The names of the three todo lists. A person types a name to choose a
/// list, and a task reference starts with it.
pub const INBOX_NAME: &str = "inbox";
pub const TODO_NAME: &str = "todo";
pub const DONE_NAME: &str = "done";

/// The character between the list and the line in a task reference.
const REF_SEPARATOR: char = ':';

/// The kind of a todo list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListKind {
    /// Captures that the user has not processed.
    Inbox,
    /// Every task that the user has processed.
    Todo,
    /// The archive of completed tasks.
    Done,
}

/// The name and the file name of each list, in the order of the variants of
/// [`ListKind`]. This table is the one place that connects a kind with its
/// names.
const LISTS: [(ListKind, &str, &str); 3] = [
    (ListKind::Inbox, INBOX_NAME, INBOX_FILE),
    (ListKind::Todo, TODO_NAME, TODO_FILE),
    (ListKind::Done, DONE_NAME, DONE_FILE),
];

impl ListKind {
    /// The lists that every vault has.
    pub const ALL: [ListKind; 3] = [LISTS[0].0, LISTS[1].0, LISTS[2].0];

    /// Returns the position of the kind in [`ListKind::ALL`], in the table
    /// of the lists, and in the lists of a vault.
    pub(crate) fn position(self) -> usize {
        self as usize
    }

    pub fn file_name(&self) -> &'static str {
        LISTS[self.position()].2
    }

    /// Returns the name that a person types for the list, such as `todo`.
    pub fn name(&self) -> &'static str {
        LISTS[self.position()].1
    }
}

impl fmt::Display for ListKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ListKind {
    type Err = Error;

    /// Parses the name of a list: `inbox`, `todo`, or `done`.
    fn from_str(name: &str) -> Result<ListKind> {
        let found = LISTS.iter().find(|(_, list, _)| *list == name);
        found
            .map(|(kind, _, _)| *kind)
            .ok_or_else(|| Error::NoList(name.to_string()))
    }
}

/// A reference to one line of a list, in the form `LIST:LINE`, such as
/// `todo:3`. The line number in the text starts at 1 and counts blank
/// lines. `index` starts at 0, as the operations on a
/// [`Vault`](crate::vault::Vault) expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskRef {
    pub list: ListKind,
    pub index: usize,
}

impl TaskRef {
    /// Returns the reference of the line at `index` of a list. The index
    /// starts at 0.
    pub const fn new(list: ListKind, index: usize) -> TaskRef {
        TaskRef { list, index }
    }
}

impl fmt::Display for TaskRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{REF_SEPARATOR}{}", self.list, self.index + 1)
    }
}

impl FromStr for TaskRef {
    type Err = Error;

    fn from_str(text: &str) -> Result<TaskRef> {
        let bad = || Error::BadTaskRef(text.to_string());
        let (list, line) = text.rsplit_once(REF_SEPARATOR).ok_or_else(bad)?;
        let line: usize = match line.parse() {
            Ok(line) if line >= 1 => line,
            _ => return Err(bad()),
        };
        Ok(TaskRef {
            list: list.parse()?,
            index: line - 1,
        })
    }
}

/// The characters of a line code, Crockford's base 32. It leaves out the
/// letters that look like digits.
const CODE_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
/// The number of characters of a line code.
const CODE_LENGTH: usize = 3;
/// The bits of the hash that one character of a line code takes.
const CODE_BITS: u32 = 5;
/// The start value and the factor of the FNV-1a hash of 64 bits.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Returns the code of a line: three characters made from its text, such as
/// `k7q`. A listing prints the code in the reference, as in `todo:3:k7q`. A
/// command that gets the reference with the code acts only if the line
/// still has the same text. A line that another program changed after the
/// listing stays as it is.
///
/// The code is FNV-1a, written here and not taken from a crate. The code
/// must stay the same in every version of Cairn and on every platform. The
/// hasher of `std` does not promise that, and the hash is four lines.
pub fn line_code(task: &Task) -> String {
    let mut hash = FNV_OFFSET;
    for byte in task.to_string().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    (0..CODE_LENGTH)
        .map(|position| {
            let shift = CODE_BITS * position as u32;
            let digit = (hash >> shift) as usize % CODE_ALPHABET.len();
            char::from(CODE_ALPHABET[digit])
        })
        .collect()
}

/// A task reference as a person or a program types it: `LIST:LINE`, or
/// `LIST:LINE:CODE` with the code of the line from a listing. With the
/// code, [`Vault::check`](crate::vault::Vault::check) makes sure that the
/// line did not change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedRef {
    pub task: TaskRef,
    /// The code of the line, from [`line_code`].
    pub code: Option<String>,
}

impl CheckedRef {
    /// Returns the reference of a task with the code of its line, as a
    /// listing shows it.
    pub fn of(list: ListKind, index: usize, task: &Task) -> CheckedRef {
        CheckedRef {
            task: TaskRef::new(list, index),
            code: Some(line_code(task)),
        }
    }
}

impl fmt::Display for CheckedRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.task)?;
        if let Some(code) = &self.code {
            write!(f, "{REF_SEPARATOR}{code}")?;
        }
        Ok(())
    }
}

impl FromStr for CheckedRef {
    type Err = Error;

    fn from_str(text: &str) -> Result<CheckedRef> {
        // The code is the part after the second separator.
        let (task, code) = match text.match_indices(REF_SEPARATOR).nth(1) {
            Some((at, _)) => (&text[..at], Some(&text[at + 1..])),
            None => (text, None),
        };
        if code.is_some_and(str::is_empty) {
            return Err(Error::BadTaskRef(text.to_string()));
        }
        Ok(CheckedRef {
            task: task.parse()?,
            code: code.map(str::to_string),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_list_has_its_file() {
        assert_eq!(ListKind::Inbox.file_name(), "inbox.txt");
        assert_eq!(ListKind::Todo.file_name(), "todo.txt");
        assert_eq!(ListKind::Done.file_name(), "done.txt");
    }

    #[test]
    fn list_names_and_task_references_round_trip() {
        // The table of the lists is in the order of the kinds, because the
        // position of a kind is its place in the table.
        for (position, (kind, name, file)) in LISTS.iter().enumerate() {
            assert_eq!(kind.position(), position);
            assert_eq!(ListKind::ALL[position], *kind);
            assert_eq!(kind.name(), *name);
            assert_eq!(kind.file_name(), *file);
            assert_eq!(name.parse(), Ok(*kind));
            assert_eq!(kind.to_string(), *name);
        }
        // A project is a word in a task, not a list.
        let error = "kitchen".parse::<ListKind>().unwrap_err();
        assert!(error.to_string().contains("+kitchen"), "{error}");

        let reference = TaskRef {
            list: ListKind::Todo,
            index: 2,
        };
        assert_eq!(reference.to_string(), "todo:3");
        assert_eq!("todo:3".parse(), Ok(reference));
        for text in ["todo", "todo:", "todo:0", "todo:x", "kitchen:1", ":1", "3"] {
            assert!(text.parse::<TaskRef>().is_err(), "{text}");
        }
    }

    #[test]
    fn a_line_code_stays_the_same_in_every_version() {
        // A listing and a later command can come from two versions of
        // Cairn, so the codes are fixed values.
        assert_eq!(line_code(&Task::parse("Call Bob")), "a5a");
        assert_eq!(
            line_code(&Task::parse("(A) Call Bob @phone due:2026-11-28")),
            "87z"
        );
    }

    #[test]
    fn a_checked_reference_prints_and_parses_with_its_code() {
        let reference: CheckedRef = "todo:1:87z".parse().unwrap();
        assert_eq!(reference.task, TaskRef::new(ListKind::Todo, 0));
        assert_eq!(reference.to_string(), "todo:1:87z");
        let task = Task::parse("(A) Call Bob @phone due:2026-11-28");
        assert_eq!(CheckedRef::of(ListKind::Todo, 0, &task), reference);

        // A reference without a code has no check.
        let plain: CheckedRef = "todo:1".parse().unwrap();
        assert_eq!(plain.code, None);
        assert_eq!(plain.to_string(), "todo:1");

        for text in ["todo:1:", "kitchen:1:87z", "todo:0:87z"] {
            assert!(text.parse::<CheckedRef>().is_err(), "{text}");
        }
    }
}
