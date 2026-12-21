//! Local mDNS discovery, physical interface filtering, subnet scan fallback,
//! Tier 2 Smart-Role SoftAP election, Windows Hotspot status, and auto-reverting visibility.

pub mod error;
pub mod mdns;
pub mod netif;
pub mod peer;
pub mod scanner;
pub mod softap;
pub mod softap_win;
pub mod visibility;

pub use error::DiscoveryError;
pub use mdns::MdnsDiscovery;
pub use netif::{detect_primary_lan_ipv4, is_private_lan_ipv4, is_virtual_interface_name};
pub use peer::PeerInfo;
pub use scanner::scan_subnet_for_port;
pub use softap::{can_host_softap, elect_softap_role, format_wifi_qr_payload, SoftApRole};
pub use softap_win::{query_windows_hotspot_status, SoftApSession};
pub use visibility::{VisibilityController, VisibilityMode, EVERYONE_TIMEOUT};

#[cfg(windows)]
pub mod direct_win;
