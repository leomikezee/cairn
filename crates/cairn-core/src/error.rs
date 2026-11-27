/// The errors that `cairn-core` returns.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The storage of the vault failed. The platform supplies the message.
    #[error("storage error: {0}")]
    Storage(String),
    /// The caller passed a value that the vault format does not allow.
    #[error("invalid input: {0}")]
    Invalid(String),
    /// The caller named a list, a task, or a note that does not exist.
    #[error("not found: {0}")]
    NotFound(String),
}

pub type Result<T> = std::result::Result<T, Error>;
