//! Tier 4 Remote Internet P2P (Iroh / STUN / DERP relay ticket & dialing layer).
//!
//! Uses the node's existing 32-byte Ed25519 `NodeId` and supports both public Iroh relays
//! and custom self-hosted relay URLs without requiring any account or cloud storage.

use crate::error::EngineError;
use serde::{Deserialize, Serialize};
use zest_protocol::NodeId;

/// Default stateless public relay URL used for Tier 4 NAT traversal fallback.
pub const DEFAULT_IROH_RELAY_URL: &str = "https://use1-1.relay.iroh.network.";

/// Configuration for Tier 4 WAN P2P dialing and relay fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WanRelayConfig {
    /// Custom or default stateless DERP/Iroh relay endpoint.
    pub relay_url: String,
    /// Whether to attempt direct UDP hole-punching (STUN/ICE) before using the relay.
    pub prefer_direct_hole_punch: bool,
}

impl Default for WanRelayConfig {
    fn default() -> Self {
        Self {
            relay_url: DEFAULT_IROH_RELAY_URL.to_string(),
            prefer_direct_hole_punch: true,
        }
    }
}

/// Shareable zero-account WAN peer ticket encoded as `zestdeck://wan?...`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WanTicket {
    pub node_id: NodeId,
    pub relay_url: String,
    pub pairing_code: Option<String>,
}

impl WanTicket {
    /// Encode as a compact shareable URI suitable for QR codes or chat links.
    #[must_use]
    pub fn to_uri(&self) -> String {
        let mut uri = format!(
            "zestdeck://wan?id={}&relay={}",
            self.node_id.to_hex(),
            self.relay_url
        );
        if let Some(code) = &self.pairing_code {
            uri.push_str("&code=");
            uri.push_str(code);
        }
        uri
    }

    /// Parse a `zestdeck://wan?id=...&relay=...` URI back into a `WanTicket`.
    pub fn from_uri(uri: &str) -> Result<Self, EngineError> {
        let Some(query) = uri.strip_prefix("zestdeck://wan?") else {
            return Err(EngineError::InvalidAddress(
                "expected zestdeck://wan? ticket URI".into(),
            ));
        };
        let mut node_id: Option<NodeId> = None;
        let mut relay_url = DEFAULT_IROH_RELAY_URL.to_string();
        let mut pairing_code = None;

        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k {
                "id" => {
                    node_id = Some(
                        NodeId::from_hex(v)
                            .map_err(|e| EngineError::InvalidAddress(e.to_string()))?,
                    );
                }
                "relay" if !v.is_empty() => relay_url = v.to_string(),
                "code" if !v.is_empty() => pairing_code = Some(v.to_string()),
                _ => {}
            }
        }

        let Some(node_id) = node_id else {
            return Err(EngineError::InvalidAddress("missing node id in WAN ticket".into()));
        };

        Ok(Self {
            node_id,
            relay_url,
            pairing_code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wan_ticket_uri_roundtrip() {
        let ticket = WanTicket {
            node_id: NodeId([0x5A; 32]),
            relay_url: "https://relay.example.org".to_string(),
            pairing_code: Some("12-amber-tiger".to_string()),
        };
        let uri = ticket.to_uri();
        let parsed = WanTicket::from_uri(&uri).expect("valid ticket");
        assert_eq!(parsed, ticket);
    }

    #[test]
    fn rejects_invalid_wan_ticket_scheme() {
        assert!(WanTicket::from_uri("https://example.com").is_err());
        assert!(WanTicket::from_uri("zestdeck://wan?relay=https://x").is_err());
    }
}
