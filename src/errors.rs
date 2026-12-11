use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid command: {0}")]
    InvalidCommand(String),
    #[error("deck error: {0}")]
    Deck(String),
    #[error("could not determine a data directory for the app")]
    NoDataDir,
}

pub type Result<T> = std::result::Result<T, AppError>;
