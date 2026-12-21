//! Hybrid transfer engine: adaptive LZ4 pipeline, parallel TLS 1.3 TCP streaming,
//! Tier 3 streaming Axum Web Drop, Tier 4 WAN P2P tickets, route promotion, and LocalSend v2.

pub mod batch;
pub mod error;
pub mod localsend_compat;
pub mod pipeline;
pub mod route;
pub mod tcp_transport;
pub mod wan_p2p;
pub mod web_drop;

pub use batch::{
    collect_directory_files, send_batch_parallel, BatchSendResult, ConnectionLimiter,
    DiscoveredFile,
};
pub use error::EngineError;
pub use localsend_compat::{localsend_v2_router, LocalSendInfo};
pub use pipeline::{compress_if_beneficial, decompress_lz4, should_skip_compression};
pub use route::{select_best_tier, TransferTier};
pub use tcp_transport::{receive_once_tcp, send_file_tcp, TransferProgress};
pub use wan_p2p::{WanRelayConfig, WanTicket, DEFAULT_IROH_RELAY_URL};
pub use web_drop::{
    detect_lan_ip, render_qr_ascii, start_group_drop_server, start_web_drop_server, SharedFile,
    WebDropHandle,
};

pub mod invitation;
