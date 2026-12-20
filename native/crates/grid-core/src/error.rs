/// Errors surfaced by `grid-core`.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("invalid connection profile: {0}")]
    InvalidProfile(String),

    #[error("decode error: {0}")]
    Decode(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
