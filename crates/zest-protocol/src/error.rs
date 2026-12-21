use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors originating from wire protocol parsing or framing.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("invalid frame magic bytes: expected ZD, got {0:?}")]
    InvalidMagic([u8; 2]),

    #[error("unsupported frame version: {0}")]
    UnsupportedVersion(u8),

    #[error("frame buffer too short: expected at least {expected} bytes, got {actual}")]
    TruncatedFrame { expected: usize, actual: usize },

    #[error("control message too large: {size} bytes exceeds max {max} bytes")]
    MessageTooLarge { size: usize, max: usize },

    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("illegal state transition from {from} on event {event}")]
    IllegalTransition { from: String, event: String },
}

/// High-level transfer failure taxonomy shared across wire and UI layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum TransferError {
    #[error("insufficient disk space: required {required} bytes, available {available} bytes")]
    InsufficientStorage { required: u64, available: u64 },

    #[error("integrity check failed for file {file_id}: hash mismatch")]
    IntegrityMismatch { file_id: u32 },

    #[error("unsafe file path rejected: {path}")]
    UnsafePath { path: String },

    #[error("peer rejected transfer")]
    Rejected,

    #[error("pin authentication required")]
    PinRequired,

    #[error("connection lost: {reason}")]
    ConnectionLost { reason: String },

    #[error("transfer cancelled")]
    Cancelled,

    #[error("io error: {message}")]
    Io { message: String },
}
