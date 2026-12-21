//! 4-tier connectivity model and route-independent promotion policy.

/// Connectivity tiers ordered from highest throughput / lowest latency to fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TransferTier {
    /// Tier 1: Direct LAN / Wi-Fi (mDNS + Parallel TCP/TLS 1.3 or QUIC).
    LanDirect = 1,
    /// Tier 2: Zero-router Wi-Fi Direct / SoftAP with QR pairing.
    SoftApDirect = 2,
    /// Tier 3: Zero-install ephemeral browser drop (Axum HTTP streaming).
    WebDrop = 3,
    /// Tier 4: Remote WAN P2P (Iroh QUIC + STUN/DERP relay).
    WanP2p = 4,
}

impl TransferTier {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LanDirect => "LAN",
            Self::SoftApDirect => "Direct AP",
            Self::WebDrop => "Web",
            Self::WanP2p => "P2P",
        }
    }

    /// Whether switching from `self` to `candidate` is a route promotion (faster/more direct).
    #[must_use]
    pub const fn should_promote_to(self, candidate: Self) -> bool {
        (candidate as u8) < (self as u8)
    }
}

/// Select the best available transfer tier from a list of reachable routes.
#[must_use]
pub fn select_best_tier(available: &[TransferTier]) -> Option<TransferTier> {
    available.iter().copied().min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotes_from_wan_to_lan() {
        assert!(TransferTier::WanP2p.should_promote_to(TransferTier::LanDirect));
        assert!(TransferTier::WebDrop.should_promote_to(TransferTier::SoftApDirect));
        assert!(!TransferTier::LanDirect.should_promote_to(TransferTier::WanP2p));
        assert_eq!(
            select_best_tier(&[TransferTier::WanP2p, TransferTier::LanDirect, TransferTier::WebDrop]),
            Some(TransferTier::LanDirect)
        );
    }
}
