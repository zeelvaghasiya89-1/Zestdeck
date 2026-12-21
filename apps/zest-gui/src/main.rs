#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
#[cfg(windows)]
static SEMIBOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Stroke, Vec2,
};
use qrcode::{Color as QrColor, QrCode};
use std::collections::HashMap;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Runtime;
use zest_crypto::NodeIdentity;
use zest_discovery::{MdnsDiscovery, PeerInfo, VisibilityMode};
use zest_protocol::{OsType, SessionId};
use zest_storage::StorageDb;
mod folder;
use zest_transfer::detect_lan_ip;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Send,
    History,
    Speed,
}

#[derive(Clone)]
struct StagedItem {
    _archive: Option<Arc<tempfile::NamedTempFile>>,
    path: PathBuf,
    name: String,
    bytes: u64,
}

#[derive(Clone)]
struct ActivityEntry {
    direction: &'static str,
    label: String,
    bytes: u64,
    status: String,
    ok: bool,
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let dir = base.join("ZestDeck");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn downloads_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Downloads")
        .join("ZestDeck");
    let _ = std::fs::create_dir_all(&base);
    base
}

fn load_or_create_identity(data_dir: &std::path::Path) -> NodeIdentity {
    let key_path = data_dir.join("identity.key");
    if let Ok(bytes) = std::fs::read(&key_path) {
        if bytes.len() == 32 {
            let mut secret = [0u8; 32];
            secret.copy_from_slice(&bytes);
            if let Ok(id) = NodeIdentity::from_secret_bytes(secret, OsType::current()) {
                return id;
            }
        }
    }
    let fresh = NodeIdentity::generate(OsType::current())
        .unwrap_or_else(|e| panic!("failed to generate node identity: {e}"));
    let _ = std::fs::write(&key_path, fresh.secret_bytes());
    fresh
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn draw_qr(ui: &mut egui::Ui, modules: &[bool], width: usize, size_px: f32) {
    let quiet = 4usize;
    let total = width + quiet * 2;
    let cell = size_px / total as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size_px), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), Color32::WHITE);
    for y in 0..width {
        for x in 0..width {
            if modules[y * width + x] {
                let min = Pos2::new(
                    rect.min.x + (x + quiet) as f32 * cell,
                    rect.min.y + (y + quiet) as f32 * cell,
                );
                painter.rect_filled(
                    Rect::from_min_size(min, Vec2::splat(cell + 0.35)),
                    CornerRadius::ZERO,
                    Color32::from_rgb(0x0E, 0x11, 0x16),
                );
            }
        }
    }
}

struct ZestDeckApp {
    dashboard: screen::Dashboard,
    speed: screen::Speed,

    session: zest_direct::session::Session,
    partner: String,
    pin: String,
    token: String,
    qr: Option<(Vec<bool>, usize)>,
    target: String,
    entry: String,
    status: String,
    question: Option<Value>,
    busy: bool,
    can_cancel: bool,
    cancelling: bool,
    note: bool,
    progress: Option<f32>,
    discovery: Option<MdnsDiscovery>,
    _rt: Arc<Runtime>,
    identity: Arc<NodeIdentity>,
    tab: Tab,
    peers: Arc<Mutex<HashMap<String, PeerInfo>>>,
    db: Arc<Mutex<StorageDb>>,

    download_dir: PathBuf,
    preparing: Option<folder::Job>,
    project: Option<Vec<PathBuf>>,
    selection_error: Option<String>,
    staged: Vec<StagedItem>,
    text_draft: String,
    activity: Arc<Mutex<Vec<ActivityEntry>>>,
}

impl ZestDeckApp {
    fn new(ctx: &egui::Context, initial_paths: Vec<PathBuf>) -> Self {
        #[cfg(windows)]
        {
            let font = include_bytes!("../../zest-android/res/font/pop_regular.ttf").to_vec();
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("Segoe".into(), egui::FontData::from_owned(font).into());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "Segoe".into());
            {
                let weight =
                    include_bytes!("../../zest-android/res/font/pop_semibold.ttf").to_vec();
                SEMIBOLD.store(true, std::sync::atomic::Ordering::Relaxed);
                fonts
                    .font_data
                    .insert("Semibold".into(), egui::FontData::from_owned(weight).into());
                let mut names = fonts.families[&egui::FontFamily::Proportional].clone();
                names.insert(0, "Semibold".into());
                fonts
                    .families
                    .insert(egui::FontFamily::Name("Semibold".into()), names);
            }
            ctx.set_fonts(fonts);
        }
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap_or_else(|_| panic!("failed to start tokio runtime")),
        );

        let data_dir = app_data_dir();
        let download_dir = downloads_dir();
        let identity = Arc::new(load_or_create_identity(&data_dir));
        let peers = Arc::new(Mutex::new(HashMap::new()));

        let db_path = data_dir.join("zestdeck.db");
        let db = StorageDb::open(&db_path)
            .or_else(|_| StorageDb::open_in_memory())
            .unwrap_or_else(|e| panic!("failed to init db: {e}"));
        let initial_activity: Vec<ActivityEntry> = db
            .list_history(30)
            .unwrap_or_default()
            .into_iter()
            .map(|r| ActivityEntry {
                direction: if r.peer_alias.starts_with(['↓', '←']) {
                    "↓"
                } else {
                    "↑"
                },
                label: r
                    .peer_alias
                    .trim_start_matches(['↓', '↑', '←'])
                    .trim_start_matches('→')
                    .trim()
                    .to_string(),
                bytes: r.total_bytes,
                status: r.status.clone(),
                ok: !r.status.to_ascii_lowercase().contains("fail"),
            })
            .collect();
        let db = Arc::new(Mutex::new(db));
        let activity = Arc::new(Mutex::new(initial_activity));
        let nearby = zest_direct::session::Session::with_profiles(
            identity.alias.clone(),
            download_dir.clone(),
            Some(data_dir.clone()),
        )
        .expect("Start pairing");
        let mut discovery = None;
        {
            let _guard = rt.enter();
            if let Ok(mut mdns) = MdnsDiscovery::for_pairs(identity.node_id) {
                let advertised = mdns.advertise_with_direct(
                    &identity.alias,
                    OsType::current(),
                    nearby.port,
                    VisibilityMode::Everyone,
                    nearby.port,
                );
                if let Ok(mut rx) = mdns.events(true) {
                    let peers_bg = Arc::clone(&peers);
                    rt.spawn(async move {
                        while let Some(peer) = rx.recv().await {
                            if let Ok(mut map) = peers_bg.lock() {
                                if peer.port == 0 {
                                    map.remove(&peer.node_id.to_hex());
                                } else {
                                    map.insert(peer.node_id.to_hex(), peer);
                                }
                            }
                        }
                    });
                }
                if advertised.is_ok() {
                    discovery = Some(mdns);
                }
            }
        }
        let mut app = Self {

dashboard:Default::default(),speed:Default::default(),session:nearby, partner:String::new(),pin:String::new(),token:String::new(),qr:None,target:String::new(),entry:String::new(),status:"Keep both devices on the same trusted Wi-Fi or hotspot. Codes refresh every five minutes.".into(),question:None,busy:false,can_cancel:false,cancelling:false,note:false,progress:None,discovery,_rt:rt,identity,tab:Tab::Home,
            peers,
            db,

            download_dir,
            preparing:None,project:None,selection_error:None,staged: Vec::new(),
            text_draft: String::new(),
            activity,
        };
        ctx.set_visuals(egui::Visuals::light());
        if !initial_paths.is_empty() {
            app.stage_paths(initial_paths);
            app.tab = Tab::Home;
        }
        app
    }

    fn stage_paths(&mut self, paths: Vec<PathBuf>) {
        if self.preparing.is_some() || self.project.is_some() || paths.is_empty() {
            return;
        }
        if self.staged.len() + paths.len() > 512 {
            self.selection_error = Some(
                "Select up to 512 individual items, or add their containing folder as a ZIP."
                    .into(),
            );
            return;
        }
        if paths.iter().any(|p| p.join("Cargo.toml").is_file()) {
            self.project = Some(paths);
        } else {
            self.preparing = Some(folder::start(paths, false));
        }
    }
    fn staging_dialog(&mut self, ctx: &egui::Context) {
        use std::sync::{atomic::Ordering::Relaxed, mpsc::TryRecvError};
        if self.project.is_some() {
            egui::Modal::new("project".into()).show(ctx,|ui|{
ui.set_max_width(430.);
ui.heading("Share Rust project as ZIP");
ui.label("Source only skips target, build, dist, node_modules, .git, .zestdeck, zd-test-*, .env files, migration telemetry and Java keystores. Review your source for other secrets.");
ui.label("Entire folder includes local data and keys. Both options need temporary disk space for the ZIP.");
ui.horizontal_wrapped(|ui|{
for (label,source) in [("Source only",true),("Entire folder",false)]{
if ui.button(label).clicked(){if let Some(paths)=self.project.take(){self.preparing=Some(folder::start(paths,source));}}
}
if ui.button("Cancel").clicked(){self.project=None;}
});
});
            return;
        }
        if let Some(job) = &self.preparing {
            match job.result.try_recv() {
                Ok(Ok(items)) => {
                    self.staged.extend(items);
                    self.preparing = None;
                }
                Ok(Err(msg)) => {
                    self.selection_error = Some(msg);
                    self.preparing = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.selection_error = Some("Preparation stopped. Try again.".into());
                    self.preparing = None;
                }
                Err(TryRecvError::Empty) => {
                    let n = job.progress.count.load(Relaxed);
                    let bytes = job.progress.bytes.load(Relaxed);
                    egui::Modal::new("preparing".into()).show(ctx, |ui| {
                        ui.heading("Preparing selection");
                        ui.label(format!(
                            "{n} files packed · {} processed",
                            format_bytes(bytes)
                        ));
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        if ui.button("Cancel").clicked() {
                            self.preparing = None;
                        }
                    });
                }
            }
        }
        if let Some(msg) = self.selection_error.clone() {
            egui::Modal::new("selection-error".into()).show(ctx, |ui| {
                ui.set_max_width(420.);
                ui.label(msg);
                if ui.button("OK").clicked() {
                    self.selection_error = None;
                }
            });
        }
    }
    fn staged_total_bytes(&self) -> u64 {
        self.staged.iter().map(|s| s.bytes).sum()
    }
}
impl Drop for ZestDeckApp {
    fn drop(&mut self) {
        if let Some(service) = self.discovery.take() {
            service.shutdown();
        }
    }
}

mod screen;
fn main() -> eframe::Result<()> {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("ZestDeck ", env!("CARGO_PKG_VERSION"), " Beta"))
            .with_inner_size([1160.0, 790.0])
            .with_min_inner_size([784.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    if let Ok(icon) = image::load_from_memory(include_bytes!("../../../artwork/app.png")) {
        options.viewport = options.viewport.with_icon(egui::IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_rgba8().into_raw(),
        });
    }
    eframe::run_native(
        "ZestDeck",
        options,
        Box::new(move |cc| Ok(Box::new(ZestDeckApp::new(&cc.egui_ctx, initial_paths)))),
    )
}
