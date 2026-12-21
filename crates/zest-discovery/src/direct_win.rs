//! Windows selects channel width and frequency. Never change the user's adapter policy.
use std::time::{Duration, Instant};
use windows::{
    core::{Result, HSTRING},
    Devices::WiFiDirect::{
        WiFiDirectAdvertisementPublisher as Publisher,
        WiFiDirectAdvertisementPublisherStatus as Status,
    },
    Security::Credentials::PasswordCredential,
};
pub struct DirectHost {
    publisher: Publisher,
    ssid: String,
    password: String,
    start: Instant,
}
impl DirectHost {
    pub fn start() -> Result<Self> {
        let publisher = Publisher::new()?;
        let ad = publisher.Advertisement()?;
        ad.SetIsAutonomousGroupOwnerEnabled(true)?;
        let legacy = ad.LegacySettings()?;
        legacy.SetIsEnabled(true)?;
        let mut random = [0u8; 18];
        getrandom::getrandom(&mut random)
            .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let ssid = format!("DIRECT-{:02X}-ZestDeck{:02X}", random[0], random[1]);
        let password: String = random[2..].iter().map(|x| format!("{x:02x}")).collect();
        legacy.SetSsid(&HSTRING::from(&ssid))?;
        let credential = PasswordCredential::new()?;
        credential.SetPassword(&HSTRING::from(&password))?;
        legacy.SetPassphrase(&credential)?;
        publisher.Start()?;
        Ok(Self {
            publisher,
            ssid,
            password,
            start: Instant::now(),
        })
    }
    pub fn invitation(
        &self,
        port: u16,
        token: &str,
    ) -> std::result::Result<Option<String>, &'static str> {
        match self.publisher.Status() {
            Ok(Status::Started) => {
                if let Some(ip) = super::netif::direct_address() {
                    return Ok(Some(format!(
                        "ZD3|{}|{}|{ip}|{port}|{token}",
                        self.ssid, self.password
                    )));
                }
            }
            Ok(Status::Created) => {}
            _ => return Err("Wi-Fi Direct stopped. Check Wi-Fi and turn off Mobile Hotspot."),
        }
        if self.start.elapsed() > Duration::from_secs(25) {
            return Err("No Direct address. Try a shared Wi-Fi network.");
        }
        Ok(None)
    }
}
impl Drop for DirectHost {
    fn drop(&mut self) {
        let _ = self.publisher.Stop();
    }
}
