use crate::pomodoro::{format_clock, Phase};
use crate::vault::TaskRef;

/// The errors that `cairn-core` returns.
///
/// An error that a front end can react to has its own variant, so that the
/// front end does not compare messages. For example, a front end reads the
/// lists again after [`Error::Changed`], and it can say in its own words
/// that a task is already completed. The text of each error is a message
/// in English for a front end that shows the error as it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The storage of the vault failed. The platform supplies the message.
    #[error("storage error: {0}")]
    Storage(String),
    /// Another program changed a file after `cairn-core` read the file. The
    /// value is the name of the file. `cairn-core` did not write anything.
    #[error("another program changed {0}. Nothing is saved. Do the action again.")]
    Changed(String),
    /// The line of the reference is blank or is past the end of its list.
    #[error("no task at {0}")]
    NoTask(TaskRef),
    /// The reference has the code of its line, and the line has another
    /// text now. `cairn-core` did not change anything.
    #[error("{0} changed after it was listed. Nothing is saved. List the tasks again.")]
    LineChanged(TaskRef),
    /// The caller completed a task that is completed.
    #[error("the task is already completed")]
    AlreadyCompleted,
    /// The caller reopened a task that is open.
    #[error("the task is not completed")]
    NotCompleted,
    /// The caller moved a task to the list that it is in.
    #[error("the task is already in that list")]
    SameList,
    /// The text for a task has no words.
    #[error("a task needs some text")]
    BlankTask,
    /// The text for a task has a line break. A task is exactly one line.
    #[error("a task must be a single line")]
    NotOneLine,
    /// The value is not the name of a list.
    #[error(
        "{0:?} is not a list. The lists are inbox, todo, and done. For a project, add the \
         word +{0} to the task."
    )]
    NoList(String),
    /// A timer runs, so a new phase cannot start. The values are the phase
    /// and the seconds that remain.
    #[error("a {} timer runs, with {} left. Stop it first.", .0.name(), format_clock(*.1))]
    TimerRuns(Phase, i64),
    /// The value is not a task reference in the form `LIST:LINE`.
    #[error("{0:?} is not a task. Write LIST:LINE, such as todo:3. The line number starts at 1.")]
    BadTaskRef(String),
    /// The value cannot be the key of a tag.
    #[error("{0:?} is not a valid tag key")]
    BadTagKey(String),
    /// The value cannot be the value of a tag.
    #[error("{0:?} is not a valid tag value")]
    BadTagValue(String),
    /// The value is not a word that a person can put on a task.
    #[error("{0:?} is not a +project, an @context, or a key:value tag")]
    BadWord(String),
    /// A note already has the id.
    #[error("a note with id {0} already exists")]
    NoteIdTaken(String),
    /// A file already has the path of the new note.
    #[error("{0} already exists")]
    FileExists(String),
    /// No template with this name exists in `notes/templates/`.
    #[error("no template named {0:?} in notes/templates/")]
    NoTemplate(String),
    /// The settings file of the vault is not valid. The value says why.
    #[error("{} is not valid: {}", crate::settings::SETTINGS_FILE, .0)]
    BadSettings(String),
    /// The caller passed another value that the vault format does not
    /// allow. The value of the variant is the whole message. These cases
    /// are rare, and a front end has no reason to tell them apart.
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;
