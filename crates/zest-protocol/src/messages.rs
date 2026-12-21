use crate::types::{FileId, NodeId, SessionId};
use serde::{Deserialize, Serialize};

/// Supported node operating systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsType {
    Windows,
    Macos,
    Linux,
    Android,
    Ios,
    Web,
    Unknown,
}

impl OsType {
    #[must_use]
    pub fn current() -> Self {
        match std::env::consts::OS {
            "windows" => Self::Windows,
            "macos" => Self::Macos,
            "linux" => Self::Linux,
            "android" => Self::Android,
            "ios" => Self::Ios,
            _ => Self::Unknown,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Android => "android",
            Self::Ios => "ios",
            Self::Web => "web",
            Self::Unknown => "unknown",
        }
    }
}

/// Optional protocol capabilities negotiated during `Hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Lz4Compression,
    BaoVerifiedStreaming,
    DeltaResume,
    QuicTransport,
    ParallelTcp,
    ClipboardSync,
    WebDrop,
}

/// Compression preference declared by sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CompressionPref {
    None,
    #[default]
    Auto,
    Lz4,
}

/// Initial peer handshake message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol_version: u16,
    pub node_id: NodeId,
    pub alias: String,
    pub os_type: OsType,
    pub capabilities: Vec<Capability>,
}

/// Metadata for a single file within a transfer batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMeta {
    pub file_id: FileId,
    pub relative_path: String,
    pub byte_size: u64,
    pub mime_type: String,
    pub block_size: u32,
    pub root_hash: [u8; 32],
    pub modified_ts: i64,
}

/// Proposal initiating a file/folder transfer batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrepareTransfer {
    pub session_id: SessionId,
    pub files: Vec<FileMeta>,
    pub total_bytes: u64,
    pub compression_pref: CompressionPref,
}

/// Authorization status returned by the receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferStatus {
    Accepted,
    Rejected,
    PinRequired,
}

/// Per-file resume hint returned on acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileResumeHint {
    pub file_id: FileId,
    pub resume_offset: u64,
    pub existing_block_hashes: Vec<[u8; 32]>,
}

/// Receiver response to `PrepareTransfer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferResponse {
    pub session_id: SessionId,
    pub status: TransferStatus,
    pub accepted_files: Vec<FileResumeHint>,
    pub reason: Option<String>,
}

/// Sender request to verify and atomically commit a completed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitRequest {
    pub session_id: SessionId,
    pub file_id: FileId,
    pub final_root_hash: [u8; 32],
}

/// Receiver acknowledgment after verifying hash and committing to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitAck {
    pub session_id: SessionId,
    pub file_id: FileId,
    pub verified: bool,
    pub saved_name: Option<String>,
}

/// Tagged envelope for all length-prefixed JSON control messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum ControlMessage {
    Hello(Hello),
    PrepareTransfer(PrepareTransfer),
    TransferResponse(TransferResponse),
    CommitRequest(CommitRequest),
    CommitAck(CommitAck),
    Cancel {
        session_id: SessionId,
        reason: Option<String>,
    },
}

/// Maximum size for a single JSON control message (16 MiB).
pub const MAX_CONTROL_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

impl ControlMessage {
    /// Encode as length-prefixed UTF-8 JSON (`[len: u32 BE][json]`).
    pub fn encode(&self) -> Result<Vec<u8>, crate::ProtocolError> {
        let json = serde_json::to_vec(self)?;
        if json.len() > MAX_CONTROL_MESSAGE_BYTES {
            return Err(crate::ProtocolError::MessageTooLarge {
                size: json.len(),
                max: MAX_CONTROL_MESSAGE_BYTES,
            });
        }
        let mut buf = Vec::with_capacity(4 + json.len());
        buf.extend_from_slice(&(json.len() as u32).to_be_bytes());
        buf.extend_from_slice(&json);
        Ok(buf)
    }

    /// Decode a JSON payload slice (after reading the 4-byte length prefix).
    pub fn decode_payload(json: &[u8]) -> Result<Self, crate::ProtocolError> {
        if json.len() > MAX_CONTROL_MESSAGE_BYTES {
            return Err(crate::ProtocolError::MessageTooLarge {
                size: json.len(),
                max: MAX_CONTROL_MESSAGE_BYTES,
            });
        }
        Ok(serde_json::from_slice(json)?)
    }
}
