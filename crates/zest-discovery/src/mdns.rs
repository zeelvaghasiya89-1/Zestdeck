use crate::error::DiscoveryError;
use crate::peer::PeerInfo;
use crate::visibility::VisibilityMode;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::{debug, warn};
use zest_protocol::{NodeId, OsType, MDNS_SERVICE_TYPE, PROTOCOL_VERSION};

/// Manages local mDNS advertisement and peer discovery for `_zestdeck._tcp.local.`.
pub struct MdnsDiscovery {
    service_type: &'static str,
    daemon: ServiceDaemon,
    fullname: Option<String>,
    self_node_id: NodeId,
}

impl MdnsDiscovery {
    pub fn new(self_node_id: NodeId) -> Result<Self, DiscoveryError> {
        let daemon = ServiceDaemon::new().map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        Ok(Self {
            service_type: MDNS_SERVICE_TYPE,
            daemon,
            fullname: None,
            self_node_id,
        })
    }

    /// Only list devices that accept the paired session protocol.
    pub fn for_pairs(id: NodeId) -> Result<Self, DiscoveryError> {
        let mut discovery = Self::new(id)?;
        discovery.service_type = "_zestpair2._tcp.local.";
        Ok(discovery)
    }

    /// Advertise this node on the local network.
    pub fn advertise(
        &mut self,
        alias: &str,
        os_type: OsType,
        port: u16,
        visibility: VisibilityMode,
    ) -> Result<(), DiscoveryError> {
        self.advertise_with_direct(alias, os_type, port, visibility, 0)
    }

    pub fn advertise_with_direct(
        &mut self,
        alias: &str,
        os_type: OsType,
        port: u16,
        visibility: VisibilityMode,
        direct: u16,
    ) -> Result<(), DiscoveryError> {
        let host_label = format!("{}.local.", self.self_node_id.short_id());
        let instance_name = format!("{}-{}", alias, self.self_node_id.short_id());

        let mut props = HashMap::new();
        if direct > 0 {
            props.insert("direct".to_string(), direct.to_string());
        }
        props.insert("id".to_string(), self.self_node_id.to_hex());
        props.insert("alias".to_string(), alias.to_string());
        props.insert("os".to_string(), os_type.as_str().to_string());
        props.insert("proto".to_string(), PROTOCOL_VERSION.to_string());
        props.insert("vis".to_string(), visibility.as_txt_value().to_string());

        let service = ServiceInfo::new(
            self.service_type,
            &instance_name,
            &host_label,
            "",
            port,
            props,
        )
        .map_err(|e| DiscoveryError::Mdns(e.to_string()))?
        .enable_addr_auto();

        let fullname = service.get_fullname().to_string();
        self.daemon
            .register(service)
            .map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        self.fullname = Some(fullname);
        Ok(())
    }

    /// Start browsing for nearby ZestDeck peers, sending discovered entries to the returned channel.
    pub fn browse(&self) -> Result<mpsc::Receiver<PeerInfo>, DiscoveryError> {
        self.events(false)
    }

    /// Like browse, but also signal removal with port zero.
    pub fn events(&self, removals: bool) -> Result<mpsc::Receiver<PeerInfo>, DiscoveryError> {
        let receiver = self
            .daemon
            .browse(self.service_type)
            .map_err(|e| DiscoveryError::Mdns(e.to_string()))?;
        let self_id = self.self_node_id;
        let (tx, rx) = mpsc::channel(64);

        tokio::spawn(async move {
            let mut live: HashMap<String, PeerInfo> = HashMap::new();
            while let Ok(event) = receiver.recv_async().await {
                if let ServiceEvent::ServiceRemoved(_, name) = &event {
                    if let Some(mut gone) = live.remove(name) {
                        gone.port = 0;
                        if tx.send(gone).await.is_err() {
                            break;
                        }
                    }
                }
                if let ServiceEvent::ServiceResolved(info) = event {
                    let Some(id_hex) = info.get_property_val_str("id") else {
                        continue;
                    };
                    let Ok(node_id) = NodeId::from_hex(id_hex) else {
                        continue;
                    };
                    if node_id == self_id {
                        continue;
                    }
                    let alias = info
                        .get_property_val_str("alias")
                        .unwrap_or("Unknown-Peer")
                        .to_string();
                    let os_type = match info.get_property_val_str("os") {
                        Some("windows") => OsType::Windows,
                        Some("macos") => OsType::Macos,
                        Some("linux") => OsType::Linux,
                        Some("android") => OsType::Android,
                        Some("ios") => OsType::Ios,
                        Some("web") => OsType::Web,
                        _ => OsType::Unknown,
                    };
                    let mut addrs = info.get_addresses().iter().copied().collect::<Vec<_>>();
                    super::netif::prioritize(&mut addrs);
                    let peer = PeerInfo {
                        node_id,
                        alias,
                        os_type,
                        addrs,
                        direct: info
                            .get_property_val_str("direct")
                            .and_then(|v| v.parse().ok())
                            .filter(|v| *v > 0),
                        web_drop: info.get_property_val_str("transport") == Some("web-drop"),
                        port: info.get_port(),
                        last_seen: Instant::now(),
                    };
                    if removals {
                        if let Some(mut old) =
                            live.insert(info.get_fullname().to_string(), peer.clone())
                        {
                            if old.node_id != peer.node_id {
                                old.port = 0;
                                if tx.send(old).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    debug!(?peer, "discovered peer via mDNS");
                    if tx.send(peer).await.is_err() {
                        break;
                    }
                }
            }
        });

        Ok(rx)
    }

    /// Gracefully unregister and shut down the mDNS daemon.
    pub fn shutdown(self) {
        let wait = std::time::Duration::from_millis(500);
        if let Some(name) = self.fullname {
            match self.daemon.unregister(&name) {
                Ok(rx) => {
                    let _ = rx.recv_timeout(wait);
                }
                Err(err) => warn!(%err, "failed to unregister mDNS service"),
            }
        }
        if let Ok(rx) = self.daemon.shutdown() {
            let _ = rx.recv_timeout(wait);
        }
    }
}
