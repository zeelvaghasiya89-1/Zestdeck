use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("unsafe path rejected: {0}")]
    UnsafePath(String),

    #[error("insufficient disk space: required {required} bytes, available {available} bytes")]
    InsufficientStorage { required: u64, available: u64 },
}
