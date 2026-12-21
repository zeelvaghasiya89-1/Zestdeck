//! Network interface helpers to prefer physical LAN/Wi-Fi adapters over virtual tunnels.

use std::net::{IpAddr, Ipv4Addr};

/// Returns `true` if the interface name looks like a virtual/container/VPN adapter.
#[must_use]
pub fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const VIRTUAL_PREFIXES: &[&str] = &[
        "docker",
        "br-",
        "veth",
        "wsl",
        "virbr",
        "vmnet",
        "vbox",
        "wg",
        "tun",
        "tap",
        "tailscale",
        "zerotier",
        "loopback",
        "lo",
    ];
    VIRTUAL_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(prefix))
}

/// Detect the host's primary physical LAN/hotspot IPv4 address via the OS routing table
/// (no network packet is sent). Returns `None` if offline or loopback-only.
#[must_use]
pub fn detect_primary_lan_ipv4() -> Option<Ipv4Addr> {
    if let Some(r) = routes().first() {
        return Some(r.1);
    }
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Returns `true` if an IPv4 address belongs to an RFC 1918 private LAN range.
#[must_use]
pub const fn is_private_lan_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    matches!(octets, [10, ..] | [172, 16..=31, ..] | [192, 168, ..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_virtual_adapters() {
        assert!(is_virtual_interface_name("docker0"));
        assert!(is_virtual_interface_name("veth9a1b"));
        assert!(is_virtual_interface_name("Tailscale"));
        assert!(is_virtual_interface_name("wg0"));
        assert!(!is_virtual_interface_name("Wi-Fi"));
        assert!(!is_virtual_interface_name("Ethernet"));
    }

    #[test]
    fn identifies_rfc1918_ranges() {
        assert!(is_private_lan_ipv4(Ipv4Addr::new(10, 89, 40, 141)));
        assert!(is_private_lan_ipv4(Ipv4Addr::new(192, 168, 1, 20)));
        assert!(is_private_lan_ipv4(Ipv4Addr::new(172, 20, 0, 5)));
        assert!(!is_private_lan_ipv4(Ipv4Addr::new(8, 8, 8, 8)));
    }
}

/// Lower is preferred. Match the route before comparing adapter classes.
fn rank(name: &str) -> u8 {
    let n = name.to_ascii_lowercase();
    if n.contains("wi-fi direct") || n.contains("p2p") {
        1
    } else if is_virtual_interface_name(&n) || n.contains("virtual") {
        9
    } else if ["ethernet", "rndis", "ncm", "usb", "gigabit", "eth", "enp"]
        .iter()
        .any(|s| n.contains(s))
    {
        0
    } else if n.contains("wi-fi") || n.contains("wireless") || n.starts_with("wl") {
        2
    } else {
        3
    }
}
#[cfg(windows)]
#[allow(unsafe_code)]
fn description(index: u32) -> String {
    use windows::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: index,
        ..Default::default()
    };
    // SAFETY: the OS fills a valid, uniquely borrowed row selected by interface index.
    if unsafe { GetIfEntry2(&mut row) }.is_ok() {
        return String::from_utf16_lossy(&row.Description)
            .trim_end_matches('\0')
            .into();
    }
    String::new()
}
fn routes() -> Vec<(u8, Ipv4Addr, u32)> {
    let mut list = vec![];
    for a in if_addrs::get_if_addrs().unwrap_or_default() {
        let if_addrs::IfAddr::V4(v) = a.addr else {
            continue;
        };
        if !v.ip.is_private() && !v.ip.is_link_local() {
            continue;
        }
        #[cfg(windows)]
        let name = format!("{} {}", a.name, description(a.index.unwrap_or_default()));
        #[cfg(not(windows))]
        let name = a.name;
        let r = rank(&name);
        if r < 9 {
            list.push((r, v.ip, u32::from(v.netmask)))
        }
    }
    list.sort();
    list
}
pub fn prioritize(peers: &mut [IpAddr]) {
    let local = routes();
    peers.sort_by_key(|p| match p {
        IpAddr::V4(v) => local
            .iter()
            .find(|(_, ip, m)| u32::from(*v) & m == u32::from(*ip) & m)
            .map_or(8, |r| r.0),
        _ => 10,
    });
}
pub fn direct_address() -> Option<Ipv4Addr> {
    routes()
        .into_iter()
        .find(|x| x.0 == 1 && x.1.is_private())
        .map(|x| x.1)
}
#[test]
fn priority() {
    assert!(rank("USB RNDIS") < rank("Microsoft Wi-Fi Direct Virtual Adapter"));
    assert!(rank("p2p0") < rank("Wi-Fi"));
}
