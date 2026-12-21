use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Default)]
pub(crate) struct Speed {
    pub(super) profile: String,
    check: Option<Receiver<String>>,
    summary: String,
    awake: bool,
    held: bool,
    #[cfg(windows)]
    pub(super) host: Option<zest_discovery::direct_win::DirectHost>,
    #[cfg(windows)]
    pub(super) poll: Option<std::time::Instant>,
    #[cfg(windows)]
    pub(super) direct_message: String,
}

fn describe(text: &str) -> Option<String> {
    let field = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim())
    };
    if field("State")? != "connected" {
        return None;
    }
    let rate = |key: &str| {
        field(key)?
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.)
    };
    let tx = rate("Transmit rate (Mbps)")? / 8.;
    let rx = rate("Receive rate (Mbps)")? / 8.;
    let band = field("Band").unwrap_or("Wi-Fi");
    let tip = if band.starts_with("2.4") {
        "Try 5 GHz nearby."
    } else if tx.min(rx) < 100. {
        "This link limits large file speeds. Try a faster hotspot or router."
    } else {
        "Check the other device’s link too."
    };
    Some(format!("{band}   ·   Send up to {tx:.1} MB/s   ·   Receive up to {rx:.1} MB/s\nBefore Wi-Fi overhead. {tip}"))
}

#[cfg(windows)]
fn query() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let exe = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join("System32")
        .join("netsh.exe");
    let result = std::process::Command::new(exe)
        .args(["wlan", "show", "interfaces"])
        .creation_flags(0x08000000)
        .output()
        .ok()?;
    describe(&String::from_utf8_lossy(&result.stdout))
}
#[cfg(not(windows))]
fn query() -> Option<String> {
    None
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn prevent_idle(hold: bool) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    // SAFETY: Only documented integer flags, on the same UI thread for set and clear.
    // ES_CONTINUOUS plus optional ES_SYSTEM_REQUIRED. The display may still turn off.
    unsafe { SetThreadExecutionState(0x80000000 | u32::from(hold)) != 0 }
}
#[cfg(not(windows))]
fn prevent_idle(_: bool) -> bool {
    false
}

impl Speed {
    pub(crate) fn power(&mut self, active: bool) {
        let need = active && self.awake;
        if self.held != need {
            if prevent_idle(need) {
                self.held = need;
            } else {
                self.awake = false;
                self.summary = "Windows could not update the sleep request.".into();
            }
        }
    }
    pub(crate) fn refresh(&mut self) {
        if self.check.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.check = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(query().unwrap_or_else(|| {
                "Wi-Fi details unavailable. Check the active connection in Settings.".into()
            }));
        });
    }
    fn settings(&mut self, page: &str) {
        let Some(root) = std::env::var_os("SystemRoot") else {
            return;
        };
        if std::process::Command::new(PathBuf::from(root).join("explorer.exe"))
            .arg(page)
            .spawn()
            .is_err()
        {
            self.summary = "Open Network & internet in Windows Settings.".into();
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.check {
            match rx.try_recv() {
                Ok(s) => {
                    self.summary = s;
                    self.check = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.summary = "Wi-Fi details unavailable.".into();
                    self.check = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        ui.label(t("Transfer speed", 26., INK));
        ui.add_space(8.);
        panel(PALE, 22).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(t(
                if self.check.is_some() {
                    "Checking Wi-Fi…"
                } else {
                    &self.summary
                },
                17.,
                INK,
            ));
            ui.add_space(8.);
            if !self.profile.is_empty() {
                ui.label(t("Last transfer", 17., INK));
                ui.label(t(&self.profile, 14., MUTED));
                ui.add_space(10.);
            }
            if btn(ui, "Check again", true, 146.) {
                self.refresh();
            }
        });
        ui.add_space(12.);
        panel(WHITE,22).show(ui,|ui|{
 ui.set_width(ui.available_width());
 ui.label(t("Choose a faster connection",19.,INK));
 ui.label(t("Use 5 GHz or 6 GHz nearby. If you have a router, try connecting the PC by Ethernet. Changing networks can disconnect a paired device.",16.,MUTED));
 ui.horizontal_wrapped(|ui|{
 if btn(ui,"Wi-Fi settings",false,155.){self.settings("ms-settings:network-wifi");}
 if btn(ui,"Hotspot settings",false,175.){self.settings("ms-settings:network-mobilehotspot");}
 });
 ui.add_space(10.);
 ui.checkbox(&mut self.awake,t("Keep this PC awake during transfers",17.,INK));
 ui.label(t("Optional for this session. Uses more battery. Your display can still turn off.",15.,MUTED));
 });
    }
}
impl Drop for Speed {
    fn drop(&mut self) {
        self.power(false);
    }
}
#[test]
fn link_rate() {
    let info =
        "State : connected\nBand : 5 GHz\nReceive rate (Mbps) : 480\nTransmit rate (Mbps) : 1201";
    let s = describe(info).unwrap();
    assert!(s.contains("150.1 MB/s") && s.contains("60.0 MB/s"));
    assert!(describe("State : disconnected").is_none());
    assert!(describe("Permission denied").is_none());
}

#[cfg(windows)]
#[test]
fn power_only_during_transfer() {
    let mut speed = Speed::default();
    speed.power(true);
    assert!(!speed.held);
    speed.awake = true;
    speed.power(true);
    assert!(speed.held);
    speed.power(false);
    assert!(!speed.held);
}
