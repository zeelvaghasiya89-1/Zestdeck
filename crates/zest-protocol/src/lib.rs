//! Core wire protocol types, binary chunk framing, and transfer state machine for ZestDeck.

pub mod error;
pub mod frame;
pub mod messages;
pub mod state;
pub mod types;

pub use error::{ProtocolError, TransferError};
pub use frame::{
    ChunkFrame, ChunkFrameHeader, FRAME_FLAG_COMPRESSED_LZ4, FRAME_FLAG_LAST_CHUNK,
    FRAME_HEADER_LEN, FRAME_MAGIC, FRAME_VERSION,
};
pub use messages::{
    Capability, CommitAck, CommitRequest, CompressionPref, ControlMessage, FileMeta,
    FileResumeHint, Hello, OsType, PrepareTransfer, TransferResponse, TransferStatus,
};
pub use state::{TransferEvent, TransferState};
pub use types::{
    adaptive_block_size, FileId, NodeId, SessionId, DEFAULT_PORT, MDNS_SERVICE_TYPE,
    PROTOCOL_VERSION,
};
