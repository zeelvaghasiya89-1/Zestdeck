//! Tier 2 Smart-Role Wi-Fi Direct / SoftAP election and Wi-Fi QR payload generator.

use zest_protocol::OsType;

/// Role elected for Tier 2 zero-router direct Wi-Fi pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftApRole {
    /// Device creates the temporary WPA2 SoftAP / Wi-Fi Direct group.
    Host,
    /// Device scans the Wi-Fi QR code and joins the host's SoftAP.
    Client,
}

/// Returns `true` if the OS allows programmatic SoftAP / LocalOnlyHotspot creation.
#[must_use]
pub const fn can_host_softap(os: OsType) -> bool {
    matches!(os, OsType::Windows | OsType::Android | OsType::Linux)
}

/// Smart-role election: because iOS and macOS forbid programmatic hotspot creation,
/// automatically nominate the non-Apple device as `Host` when paired off-router.
#[must_use]
pub const fn elect_softap_role(local: OsType, peer: OsType) -> (SoftApRole, SoftApRole) {
    let local_can = can_host_softap(local);
    let peer_can = can_host_softap(peer);

    match (local_can, peer_can) {
        (true, false) => (SoftApRole::Host, SoftApRole::Client),
        (false, true) => (SoftApRole::Client, SoftApRole::Host),
        // Both capable (or neither): deterministic tie-breaker favoring Windows/Android/Linux.
        _ => (SoftApRole::Host, SoftApRole::Client),
    }
}

/// Build a standard Wi-Fi auto-join QR payload (`WIFI:T:WPA;S:<ssid>;P:<pass>;;`).
#[must_use]
pub fn format_wifi_qr_payload(ssid: &str, passphrase: &str) -> String {
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace(';', "\\;")
            .replace(',', "\\,")
            .replace(':', "\\:")
    };
    format!("WIFI:T:WPA;S:{};P:{};;", esc(ssid), esc(passphrase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_device_is_always_client_when_paired_with_non_apple() {
        assert_eq!(
            elect_softap_role(OsType::Ios, OsType::Windows),
            (SoftApRole::Client, SoftApRole::Host)
        );
        assert_eq!(
            elect_softap_role(OsType::Android, OsType::Macos),
            (SoftApRole::Host, SoftApRole::Client)
        );
        assert_eq!(
            elect_softap_role(OsType::Linux, OsType::Ios),
            (SoftApRole::Host, SoftApRole::Client)
        );
    }

    #[test]
    fn formats_escaped_wifi_qr_payload() {
        let payload = format_wifi_qr_payload("ZestDeck:5G", "pass;word");
        assert_eq!(payload, r"WIFI:T:WPA;S:ZestDeck\:5G;P:pass\;word;;");
    }
}
