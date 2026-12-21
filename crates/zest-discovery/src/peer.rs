use std::net::IpAddr;
use std::time::Instant;
use zest_protocol::{NodeId, OsType};

/// A discovered peer on the local network.
#[derive(Debug, Clone)]
pub struct PeerInfo {
    pub node_id: NodeId,
    pub alias: String,
    pub os_type: OsType,
    pub addrs: Vec<IpAddr>,
    pub direct: Option<u16>,
    pub web_drop: bool,
    pub port: u16,
    pub last_seen: Instant,
}
