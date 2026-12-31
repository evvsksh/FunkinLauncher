use thiserror::Error;

#[derive(Debug, Error)]
pub enum GameBananaError {
    #[error("request timed out: {0}")]
    Timeout(#[source] reqwest::Error),
    #[error("network request failed: {0}")]
    Network(#[source] reqwest::Error),
    #[error("GameBanana returned HTTP {status}")]
    Http { status: reqwest::StatusCode },
    #[error("invalid API response: {0}")]
    InvalidResponse(String),
    #[error("could not decode API JSON: {0}")]
    Json(#[from] reqwest::Error),
    #[error("download failed: {0}")]
    Download(String),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, GameBananaError>;
