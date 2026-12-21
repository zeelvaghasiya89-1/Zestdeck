use super::*;
use std::sync::mpsc::{self, Receiver, SyncSender};
use zest_direct::{Item, Offer};

pub struct Question {
    pub offer: Offer,
    pub from: SocketAddr,
    pub answer: SyncSender<bool>,
    pub expires: Instant,
}

pub struct Nearby {
    pub retry: Arc<Mutex<Option<Vec<StagedItem>>>>,
    #[cfg(test)]
    accept_at: Pos2,
    pub meters: [Meter; 2],
    pub port: u16,
    requests: Receiver<Question>,
    active: Option<Question>,
    running: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Nearby {
    fn drop(&mut self) {
        self.running
            .store(false, std::sync::atomic::Ordering::Release);
    }
}
impl Nearby {
    pub fn start(
        folder: PathBuf,
        log: Arc<Mutex<Vec<ActivityEntry>>>,
        db: Arc<Mutex<StorageDb>>,
    ) -> Self {
        Self::listen(folder, log, db, "0.0.0.0:0")
    }
    fn listen(
        folder: PathBuf,
        log: Arc<Mutex<Vec<ActivityEntry>>>,
        db: Arc<Mutex<StorageDb>>,
        address: &str,
    ) -> Self {
        let (tx, requests) = mpsc::sync_channel(1);
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let stop = running.clone();
        let meters: [Meter; 2] = Default::default();
        let incoming = meters[0].clone();
        let mut port = 0;
        if let Ok(listener) = std::net::TcpListener::bind(address) {
            port = listener.local_addr().map_or(0, |a| a.port());
            std::thread::spawn(move || {
                if listener.set_nonblocking(true).is_err() {
                    return;
                }
                while stop.load(std::sync::atomic::Ordering::Acquire) {
                    let Ok((socket, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(25));
                        continue;
                    };
                    let _ = socket.set_nonblocking(false);
                    let mut approved = false;
                    let result = zest_direct::receive_progress(
                        socket,
                        &folder,
                        |offer, from| {
                            let (answer, decision) = mpsc::sync_channel(1);
                            let wait = Duration::from_secs(55);
                            if tx
                                .send(Question {
                                    offer: offer.clone(),
                                    from,
                                    answer,
                                    expires: Instant::now() + wait,
                                })
                                .is_err()
                            {
                                return false;
                            }
                            approved = decision.recv_timeout(wait).unwrap_or(false);
                            if approved {
                                incoming.start("Receiving files".into());
                            }
                            approved
                        },
                        |done, total| incoming.update(done, total),
                    );
                    incoming.stop();
                    if !approved {
                        continue;
                    }
                    match result {
                        Ok(files) => {
                            for path in files {
                                let label = path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string();
                                let bytes = path.metadata().map_or(0, |m| m.len());
                                record(&log, &db, "↓", label, bytes, Ok(()));
                            }
                        }
                        Err(e) => record(&log, &db, "↓", "Incoming transfer".into(), 0, Err(e)),
                    }
                }
            });
        }
        Self {
            #[cfg(test)]
            accept_at: Pos2::ZERO,
            retry: Default::default(),
            meters,
            port,
            requests,
            active: None,
            running,
        }
    }
    pub fn prompt(&mut self, ctx: &egui::Context, p: Palette) {
        if self.active.is_none() {
            self.active = self.requests.try_recv().ok();
        }
        let Some(q) = &self.active else { return };
        let mut decision = None;
        let modal = egui::Modal::new("incoming".into())
            .frame(screen::card(p, 24))
            .show(ctx, |ui| {
                ui.set_width(360.);
                ui.spacing_mut().item_spacing.y = 12.;
                ui.heading(format!("Receive from {}?", q.offer.sender));
                ui.label(format!(
                    "{} · {} selected · {}",
                    q.from.ip(),
                    q.offer.files.len(),
                    format_bytes(q.offer.total().unwrap_or_default())
                ));
                egui::ScrollArea::vertical()
                    .max_height(120.)
                    .show(ui, |ui| {
                        for f in &q.offer.files {
                            ui.label(&f.name);
                        }
                    });
                ui.small(
                    "Only accept files from someone you know. Nearby transfers are unencrypted.",
                );
                ui.horizontal(|ui| {
                    let accept = ui.add_sized(
                        [166., 44.],
                        egui::Button::new(
                            RichText::new("Accept").size(16.).color(Palette::DARK.bg),
                        )
                        .fill(p.orange)
                        .corner_radius(12),
                    );
                    #[cfg(test)]
                    {
                        self.accept_at = accept.rect.center();
                    }
                    if accept.clicked() {
                        decision = Some(true);
                    }
                    if screen::action(ui, p, "Decline", false, 166.) {
                        decision = Some(false);
                    }
                });
            });
        if modal.should_close() || Instant::now() >= q.expires {
            decision = Some(false);
        }
        if let Some(ok) = decision {
            let _ = q.answer.send(ok);
            self.active = None;
        }
    }
}
fn record(
    log: &Mutex<Vec<ActivityEntry>>,
    db: &Mutex<StorageDb>,
    direction: &'static str,
    label: String,
    bytes: u64,
    result: std::io::Result<()>,
) {
    let ok = result.is_ok();
    let status = result.map_or_else(
        |e| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                "Failed · No response. Reopen ZestDeck and retry.".into()
            }
            std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::UnexpectedEof => {
                "Failed · Connection lost. Check Wi-Fi and retry.".into()
            }
            _ => format!("Failed · {e}"),
        },
        |()| "Verified".into(),
    );
    if let Ok(store) = db.lock() {
        let _ = store.record_history(
            SessionId::new(),
            &format!("{direction} {label}"),
            1,
            bytes,
            &status,
            now_unix_secs(),
        );
    }
    if let Ok(mut items) = log.lock() {
        items.insert(
            0,
            ActivityEntry {
                direction,
                label,
                bytes,
                status,
                ok,
            },
        );
    }
}
impl ZestDeckApp {
    pub fn send_nearby(&mut self, peer: &PeerInfo, port: u16) {
        if self.staged.is_empty() {
            if let Some(paths) = rfd::FileDialog::new().pick_files() {
                self.stage_paths(paths);
            }
        }
        if self.staged.is_empty() {
            return;
        }
        let Some(ip) = peer.addrs.iter().find(|ip| ip.is_ipv4()).copied() else {
            self.toast("Connect both devices to the same Wi-Fi", false);
            return;
        };
        let address = SocketAddr::new(ip, port);
        let total = self.staged_total_bytes();
        let files = std::mem::take(&mut self.staged);
        let offer = Offer {
            sender: self.identity.alias.clone(),
            files: files
                .iter()
                .map(|f| Item {
                    name: f
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    size: f.bytes,
                })
                .collect(),
        };
        let label = format!(
            "{} → {}",
            if files.len() == 1 {
                offer.files[0].name.clone()
            } else {
                format!("{} files", files.len())
            },
            peer.alias
        );
        let log = self.activity.clone();
        let db = self.db.clone();
        let waiting = format!("Waiting for {}", peer.alias);
        let retry = self.nearby.retry.clone();
        let outgoing = self.nearby.meters[1].clone();
        outgoing.start(waiting.clone());
        if let Ok(mut entries) = log.lock() {
            entries.insert(
                0,
                ActivityEntry {
                    direction: "↑",
                    label: label.clone(),
                    bytes: total,
                    status: waiting.clone(),
                    ok: true,
                },
            );
        }
        std::thread::spawn(move || {
            let result = zest_direct::send_progress(
                address,
                &offer,
                |i| {
                    if let Ok(mut list) = log.lock() {
                        if let Some(row) = list.iter_mut().find(|r| {
                            r.label == label
                                && (r.status == waiting || r.status.starts_with("Sending "))
                        }) {
                            row.status = format!("Sending {} of {}", i + 1, files.len());
                        }
                    }
                    std::fs::File::open(&files[i].path)
                },
                |done, total| outgoing.update(done, total),
            );
            if result.is_err() {
                if let Ok(mut pending) = retry.lock() {
                    *pending = Some(files);
                }
            }
            outgoing.stop();
            if let Ok(mut list) = log.lock() {
                if let Some(n) = list.iter().position(|r| {
                    r.label == label && (r.status == waiting || r.status.starts_with("Sending "))
                }) {
                    list.remove(n);
                }
            }
            record(&log, &db, "↑", label, total, result);
        });
    }
}

#[derive(Default, Clone)]
pub struct Meter(Arc<Mutex<Option<Reading>>>);
#[derive(Clone)]
pub struct Reading {
    pub title: String,
    pub start: Instant,
    pub done: u64,
    pub total: u64,
}
impl Meter {
    fn start(&self, title: String) {
        if let Ok(mut m) = self.0.lock() {
            *m = Some(Reading {
                title,
                start: Instant::now(),
                done: 0,
                total: 0,
            })
        }
    }
    fn stop(&self) {
        if let Ok(mut m) = self.0.lock() {
            *m = None
        }
    }
    fn update(&self, done: u64, total: u64) {
        if let Ok(mut m) = self.0.lock() {
            if let Some(r) = m.as_mut() {
                if r.done == 0 {
                    r.start = Instant::now();
                }
                r.done = done;
                r.total = total
            }
        }
    }
    pub fn read(&self) -> Option<Reading> {
        self.0.lock().ok()?.clone()
    }
}

#[cfg(test)]
mod device_test {
    use super::*;

    // Exercise the consent widget without advertising on the local network.
    #[test]
    fn receive_fixture() {
        let ctx = egui::Context::default();
        let name = "zd-widget-test.bin";
        let data = vec![0x67; 32768];
        let ip = "127.0.0.1";
        let folder = std::env::temp_dir().join(format!("zest-widget-{}", SessionId::new()));
        let target = folder.join(name);
        let log = Arc::new(Mutex::new(vec![]));
        let mut inbox = Nearby::listen(
            folder.clone(),
            log.clone(),
            Arc::new(Mutex::new(StorageDb::open_in_memory().unwrap())),
            "127.0.0.1:0",
        );
        assert_ne!(inbox.port, 0);
        let addr = SocketAddr::from(([127, 0, 0, 1], inbox.port));
        let source = data.clone();
        let tx = std::thread::spawn(move || {
            let offer = Offer {
                sender: "Test PC".into(),
                files: vec![Item {
                    name: name.into(),
                    size: source.len() as u64,
                }],
            };
            zest_direct::send(addr, &offer, |_| Ok(std::io::Cursor::new(source.clone())))
        });
        let mut frames = 0;
        for _ in 0..150 {
            let mut input = egui::RawInput::default();
            if let Some(q) = &inbox.active {
                assert_eq!(ip, q.from.ip().to_string());
                assert_eq!(q.offer.files.len(), 1);
                assert_eq!(q.offer.files[0].name, name);
                assert_eq!(q.offer.files[0].size, data.len() as u64);
                frames += 1;
                if (3..=5).contains(&frames) {
                    let pos = inbox.accept_at;
                    input.events.push(egui::Event::PointerMoved(pos));
                    if frames > 3 {
                        input.events.push(egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: frames == 4,
                            modifiers: Default::default(),
                        });
                    }
                }
            }
            let _ = ctx.run(input, |ctx| inbox.prompt(ctx, Palette::DARK));
            if !log.lock().unwrap().is_empty() {
                tx.join().unwrap().unwrap();
                assert_eq!(log.lock().unwrap()[0].status, "Verified");
                assert_eq!(std::fs::read(&target).unwrap(), data);
                std::fs::remove_file(target).unwrap();
                std::fs::remove_dir(folder).unwrap();
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("fixture did not arrive");
    }
}
