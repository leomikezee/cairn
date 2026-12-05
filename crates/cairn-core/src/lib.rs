//! `cairn-core` is the library that every Cairn front end uses.
//!
//! The front ends are the terminal, the web app, the iOS app, and the
//! Android app. This crate contains the vault format and all
//! the rules. The crate does not read the clock. The crate reads and writes
//! files only through [`storage::Storage`].
//!
//! - [`task`] and [`todo_file`]: todo.txt lines and files. When the crate
//!   reads a file and writes it back, the file keeps every byte and the
//!   order of its lines.
//! - [`recur`]: repeating tasks.
//! - [`date`]: the `YYYY-MM-DD` dates that the todo.txt format uses.
//! - [`ganzhi`]: the 干支 calendar, the solar terms, and the lunar date.
//! - [`vault`]: the todo lists of a vault and the operations on them.
//! - [`query`]: the task filter that all front ends share.
//! - [`review`]: the lists of a weekly review.
//! - [`agenda`]: what a calendar shows for each day.
//! - [`calendar`]: the Gregorian and 干支 months and years of a calendar.
//! - [`note`]: Markdown notes, wikilinks, and backlinks.
//! - [`browse`]: the folders of the notes, for a front end that shows them.
//! - [`pomodoro`]: the pomodoro timer and the log of work sessions.
//! - [`settings`]: the settings file of a vault, `cairn.toml`.
//! - [`storage`]: access to the files of a vault.

pub mod agenda;
pub mod browse;
pub mod calendar;
pub mod date;
pub mod error;
pub mod ganzhi;
pub mod note;
pub mod pomodoro;
pub mod query;
pub mod recur;
pub mod review;
pub mod settings;
pub mod storage;
pub mod task;
pub mod todo_file;
pub mod vault;

pub use date::Date;
pub use error::{Error, Result};
pub use ganzhi::{GanZhi, GanZhiMonth, GanZhiYear, LunarDate, StemBranch};
pub use note::{Link, NewNote, Note, NoteIndex, Related};
pub use query::{Filter, Show};
pub use review::{Review, Section, SectionKind};
pub use settings::Settings;
pub use storage::{DirStorage, MemoryStorage, Storage};
pub use task::{Part, PartKind, Task, Word};
pub use todo_file::TodoFile;
pub use vault::{
    line_code, CheckedRef, Entry, Hide, ListKind, Moved, Position, ProjectSummary, Rules, TaskRef,
    TodoList, Vault,
};
