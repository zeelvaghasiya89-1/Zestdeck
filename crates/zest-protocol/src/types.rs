use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

/// Current wire protocol version.
pub const PROTOCOL_VERSION: u16 = 1;

/// Default TCP/UDP port for ZestDeck LAN discovery and transfers.
pub const DEFAULT_PORT: u16 = 53317;

/// mDNS service type advertised by ZestDeck nodes.
pub const MDNS_SERVICE_TYPE: &str = "_zestdeck._tcp.local.";

/// Minimum adaptive block size (128 KiB).
pub const MIN_BLOCK_SIZE: u32 = 128 * 1024;

/// Maximum adaptive block size (16 MiB).
pub const MAX_BLOCK_SIZE: u32 = 16 * 1024 * 1024;

/// Target maximum number of blocks per file.
const TARGET_MAX_BLOCKS: u64 = 2_000;

/// 32-byte Ed25519 public key identifying a ZestDeck node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub [u8; 32]);

impl NodeId {
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn from_hex(s: &str) -> Result<Self, hex::FromHexError> {
        let mut bytes = [0u8; 32];
        hex::decode_to_slice(s, &mut bytes)?;
        Ok(Self(bytes))
    }

    /// Short human-readable fingerprint (first 8 hex characters).
    #[must_use]
    pub fn short_id(&self) -> String {
        hex::encode(&self.0[..4])
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeId({})", self.short_id())
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Unique identifier for a single transfer batch/session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

impl SessionId {
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Compact per-session file identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileId(pub u32);

impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "f-{}", self.0)
    }
}

/// Compute a Syncthing-style adaptive power-of-two block size between
/// 128 KiB and 16 MiB keeping the file under ~2,000 blocks.
#[must_use]
pub fn adaptive_block_size(file_size: u64) -> u32 {
    let mut block_size = u64::from(MIN_BLOCK_SIZE);
    let max_block = u64::from(MAX_BLOCK_SIZE);
    while block_size < max_block && file_size / block_size >= TARGET_MAX_BLOCKS {
        block_size *= 2;
    }
    block_size as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_block_scales_correctly() {
        assert_eq!(adaptive_block_size(0), MIN_BLOCK_SIZE);
        assert_eq!(adaptive_block_size(10 * 1024 * 1024), MIN_BLOCK_SIZE);
        assert_eq!(adaptive_block_size(500 * 1024 * 1024), 512 * 1024);
        assert_eq!(adaptive_block_size(100 * 1024 * 1024 * 1024), MAX_BLOCK_SIZE);
    }

    #[test]
    fn node_id_hex_roundtrip() {
        let id = NodeId([0xAB; 32]);
        let hex_str = id.to_hex();
        let decoded = NodeId::from_hex(&hex_str).expect("valid hex");
        assert_eq!(id, decoded);
        assert_eq!(id.short_id(), "abababab");
    }
}
