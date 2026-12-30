use thiserror::Error;
use uuid::Uuid;

#[derive(Error, Debug)]
pub enum EngineError {
    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Connection timed out waiting for data")]
    StreamTimeout,

    #[error("Disk I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Server did not provide a valid Content-Length header")]
    MissingContentLength,

    #[error("Worker task panicked or was cancelled: {0}")]
    WorkerJoin(#[from] tokio::task::JoinError),

    #[error("HTTP request returned error status: {0}")]
    HttpStatus(reqwest::StatusCode),

    #[error("Incomplete segment download: expected {expected} bytes, received {actual} bytes")]
    IncompleteSegment { expected: u64, actual: u64 },

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("Task not found: {0}")]
    TaskNotFound(Uuid),

    #[error("Task already exists: {0}")]
    TaskAlreadyExists(Uuid),

    #[error("Task {0} has no failed conversion to retry")]
    ConversionNotRetryable(Uuid),

    #[error("Task {0} is processing")]
    ConversionInProgress(Uuid),

    #[error("Download was cancelled")]
    Cancelled,

    #[error("Insufficient disk space: required {required} bytes, available {available} bytes")]
    InsufficientDiskSpace { required: u64, available: u64 },

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    Config(#[from] rdm_config::ConfigError),

    #[error("No update installer found in release assets")]
    NoUpdateInstaller,

    #[error("Update failed: {0}")]
    UpdateError(String),

    #[error("Invalid task state: {0}")]
    InvalidTaskState(String),

    #[error(
        "Refreshed URL points to a different file size: expected {expected} bytes, got {actual} bytes"
    )]
    UrlSizeMismatch { expected: u64, actual: u64 },

    #[error("Invalid checksum specification: {0}")]
    InvalidChecksum(String),

    #[error("Checksum mismatch ({algorithm}): expected {expected}, got {actual}")]
    ChecksumMismatch {
        algorithm: String,
        expected: String,
        actual: String,
    },
}
