use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("protocol error: {0}")]
    Protocol(#[from] zest_protocol::ProtocolError),

    #[error("crypto error: {0}")]
    Crypto(#[from] zest_crypto::CryptoError),

    #[error("storage error: {0}")]
    Storage(#[from] zest_storage::StorageError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("compression error: {0}")]
    Compression(String),

    #[error("transfer rejected: {0}")]
    Rejected(String),

    #[error("integrity verification failed for file {0}")]
    IntegrityMismatch(u32),

    #[error("invalid server address: {0}")]
    InvalidAddress(String),

    #[error("web drop error: {0}")]
    WebDrop(String),
}
