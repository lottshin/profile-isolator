//! Typed error definitions for Profile Isolator backend operations.

use thiserror::Error;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Unknown engine: {0}")]
    UnknownEngine(String),

    #[error("{0}")]
    InvalidProfileName(String),

    #[error("Profile '{name}' not found.\nExpected folder:\n{path}")]
    ProfileNotFound { name: String, path: String },

    #[error("Profile already exists: {0}")]
    ProfileAlreadyExists(String),

    #[error("{0}")]
    InvalidWorkDir(String),

    #[error("{0}")]
    CliNotFound(String),

    #[error("{0}")]
    TerminalLaunch(String),

    #[error("{0}")]
    RenameFailed(String),

    #[error("{0}")]
    InvalidPath(String),

    #[error("{0}")]
    LinkFailed(String),

    #[error("Invalid settings: {0}")]
    InvalidSettings(String),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Message(String),
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}
