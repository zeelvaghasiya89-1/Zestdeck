//! OS-level Windows Mobile Hotspot / SoftAP helper via WinRT `NetworkOperatorTetheringManager`.

use crate::error::DiscoveryError;

/// Active SoftAP credentials returned when starting a temporary Windows Mobile Hotspot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoftApSession {
    pub ssid: String,
    pub passphrase: String,
}

/// Start Windows Mobile Hotspot (or report an actionable error if unsupported by the Wi-Fi adapter).
#[cfg(target_os = "windows")]
pub fn query_windows_hotspot_status() -> Result<String, DiscoveryError> {
    let script = r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]
$profile = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime]::GetInternetConnectionProfile()
if ($null -eq $profile) { Write-Output 'no_profile'; exit 0 }
$mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($profile)
Write-Output $mgr.TetheringOperationalState.ToString()
"#;
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .output()
        .map_err(|e| DiscoveryError::Mdns(format!("failed querying hotspot state: {e}")))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn query_windows_hotspot_status() -> Result<String, DiscoveryError> {
    Err(DiscoveryError::Mdns(
        "Windows Mobile Hotspot is only supported on Windows".to_string(),
    ))
}
