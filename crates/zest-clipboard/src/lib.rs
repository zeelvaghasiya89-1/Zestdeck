//! Encrypted LAN clipboard payload types and relay policy (trusted peers only).

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zest_protocol::NodeId;

/// Maximum clipboard text payload allowed over LAN relay (1 MiB).
pub const MAX_CLIPBOARD_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("clipboard payload exceeds max size ({actual} > {max} bytes)")]
    PayloadTooLarge { actual: usize, max: usize },

    #[error("peer {0} is not authorized for clipboard sync")]
    UntrustedPeer(NodeId),
}

/// Text clipboard update exchanged between mutually pinned trusted devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardPayload {
    pub sender: NodeId,
    pub text: String,
    pub timestamp_ms: u64,
}

impl ClipboardPayload {
    pub fn new(sender: NodeId, text: String, timestamp_ms: u64) -> Result<Self, ClipboardError> {
        if text.len() > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::PayloadTooLarge {
                actual: text.len(),
                max: MAX_CLIPBOARD_BYTES,
            });
        }
        Ok(Self {
            sender,
            text,
            timestamp_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_max_payload_size() {
        let id = NodeId([7u8; 32]);
        assert!(ClipboardPayload::new(id, "hello".into(), 1).is_ok());
        let huge = "a".repeat(MAX_CLIPBOARD_BYTES + 1);
        assert!(ClipboardPayload::new(id, huge, 1).is_err());
    }
}
