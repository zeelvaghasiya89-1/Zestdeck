use super::*;
mod dashboard;
mod speed;
pub(super) use dashboard::Dashboard;
use egui::{vec2, Button, Frame};
pub(super) use speed::Speed;
const INK: Color32 = Color32::from_rgb(18, 36, 62);
const MUTED: Color32 = Color32::from_rgb(84, 94, 118);
const BLUE: Color32 = Color32::from_rgb(49, 87, 213);
const PALE: Color32 = Color32::from_rgb(235, 240, 255);
const WHITE: Color32 = Color32::WHITE;
const BG: Color32 = Color32::from_rgb(245, 247, 251);
fn t(s: impl Into<String>, size: f32, c: Color32) -> RichText {
    let r = RichText::new(s).size(size).color(c);
    #[cfg(windows)]
    if size >= 16. && SEMIBOLD.load(std::sync::atomic::Ordering::Relaxed) {
        return r.family(egui::FontFamily::Name("Semibold".into()));
    }
    r
}
fn panel(c: Color32, pad: i8) -> Frame {
    Frame::new()
        .inner_margin(pad)
        .fill(c)
        .stroke(Stroke::new(1_f32, Color32::from_rgb(220, 227, 239)))
        .corner_radius(16)
}
fn btn(ui: &mut egui::Ui, s: &str, primary: bool, w: f32) -> bool {
    let (fg, bg) = if primary { (WHITE, BLUE) } else { (BLUE, PALE) };
    ui.add_sized(
        [w, 44.],
        Button::new(t(s, 16., fg))
            .fill(bg)
            .stroke(Stroke::NONE)
            .corner_radius(13),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}
impl ZestDeckApp {
    #[cfg(windows)]
    fn direct_panel(&mut self, ui: &mut egui::Ui) {
        if !self.partner.is_empty() || self.busy {
            return;
        }
        ui.add_space(12.);
        panel(WHITE,18).show(ui,|ui|{
            ui.label(t("Wi-Fi Direct",20.,INK));
            ui.label(t("Host a private network for a phone. Windows chooses the band. Prefer 5 GHz in adapter settings if available.",15.,MUTED));
            if self.speed.host.is_some(){
                if btn(ui,"Stop hosting",false,170.){self.speed.host=None;self.speed.direct_message.clear();self.command(json!({"op":"refresh"}));}
            }else if btn(ui,"Start hosting",true,170.){
                match zest_discovery::direct_win::DirectHost::start(){
                    Ok(h)=>{self.speed.host=Some(h);self.speed.direct_message="Starting Wi-Fi Direct…".into();self.speed.poll=None;}
                    Err(e)=>self.speed.direct_message=format!("Could not host Wi-Fi Direct ({:?}). Check Wi-Fi and Mobile Hotspot.",e.code())
                }
            }
            ui.label(t(&self.speed.direct_message,15.,MUTED));
        });
    }
    #[cfg(windows)]
    fn poll_direct(&mut self) {
        let Some(host) = &self.speed.host else { return };
        if self
            .speed
            .poll
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1))
        {
            return;
        }
        self.speed.poll = Some(std::time::Instant::now());
        match host.invitation(self.session.port, &self.token) {
            Ok(Some(code)) => {
                self.qr = QrCode::new(code).ok().map(|q| {
                    (
                        q.to_colors()
                            .into_iter()
                            .map(|c| c == QrColor::Dark)
                            .collect(),
                        q.width(),
                    )
                });
                if self.speed.direct_message.starts_with("Starting") {
                    self.tab = Tab::Send;
                }
                self.speed.direct_message = "Hosting • Scan the QR on the pairing screen.".into();
            }
            Ok(None) => {}
            Err(e) => {
                self.speed.direct_message = e.into();
                self.speed.host = None;
                self.command(json!({"op":"refresh"}));
            }
        }
    }
    fn command(&self, v: Value) {
        let _ = self.session.commands.send(v);
    }
    fn receive_events(&mut self) {
        while let Ok(v) = self.session.events.try_recv() {
            let kind = v["event"].as_str().unwrap_or_default();
            if self.cancelling && matches!(kind, "progress" | "status") {
                continue;
            }
            self.cancelling = false;
            match kind {
                "ready" => {
                    self.pin = v["pin"].as_str().unwrap_or_default().to_owned();
                    self.token = v["token"].as_str().unwrap_or_default().into();
                    let ip = zest_discovery::detect_primary_lan_ipv4()
                        .map(|a| a.to_string())
                        .unwrap_or_else(|| detect_lan_ip().to_string());
                    #[cfg(windows)]
                    {
                        self.speed.poll = None;
                    }
                    self.qr = QrCode::new(format!("ZD2|{ip}|{}|{}", self.session.port, self.token))
                        .ok()
                        .map(|q| {
                            (
                                q.to_colors()
                                    .into_iter()
                                    .map(|x| x == QrColor::Dark)
                                    .collect(),
                                q.width(),
                            )
                        });
                    self.busy = false;
                }
                "pair" | "offer" => {
                    self.tab = Tab::Send;
                    self.question = Some(v.clone());
                    self.note = false;
                }
                "connected" => {
                    self.can_cancel = v["canCancel"] == true;
                    self.partner = v["name"].as_str().unwrap_or_default().into();
                    self.busy = false;
                    self.status = "Ready to send and receive".into();
                    self.entry.clear();
                    self.tab = Tab::Send;
                }
                "status" | "failed" | "disconnected" | "cancelled" => {
                    self.status = v["message"].as_str().unwrap_or_default().into();
                    if kind == "failed" && self.tab == Tab::Home {
                        self.selection_error = Some(self.status.clone());
                    }
                    self.question = None;
                    if kind == "disconnected" {
                        #[cfg(windows)]
                        {
                            self.speed.host = None;
                            self.speed.direct_message.clear();
                        }
                        self.partner.clear();
                        self.note = false;
                    }
                    if v["finishing"] == true {
                        self.busy = true;
                        self.cancelling = true;
                    } else if kind != "status" || !self.status.starts_with("Waiting") {
                        self.busy = false;
                        self.progress = None;
                    }
                }
                "progress" => {
                    let n = v["done"].as_u64().unwrap_or_default();
                    let total = v["total"].as_u64().unwrap_or(1).max(1);
                    let ms = v["ms"].as_u64().unwrap_or(0);
                    let rate = n.saturating_sub(v["resumed"].as_u64().unwrap_or_default()) as f64
                        / 1000.
                        / ms.max(1) as f64;
                    self.busy = true;
                    self.tab = Tab::Send;
                    self.progress = Some((n as f32 / total as f32).clamp(0., 1.));
                    self.status = format!(
                        "{}   ·   {} of {}   ·   {}%   {}",
                        format!(
                            "{} {}",
                            v["label"].as_str().unwrap_or_default(),
                            v["route"].as_str().unwrap_or_default()
                        ),
                        format_bytes(n),
                        format_bytes(total),
                        n.saturating_mul(100) / total,
                        if ms >= 250 {
                            format!("{rate:.1} MB/s")
                        } else {
                            String::new()
                        }
                    );
                }
                "saved" | "sent" => {
                    self.speed.profile = v["profile"].as_str().unwrap_or_default().to_owned();
                    let sent = kind == "sent";
                    let list = v[if sent { "files" } else { "paths" }].as_array().unwrap();
                    let label = if list.len() > 1 {
                        format!("{} files", list.len())
                    } else if sent {
                        list[0]["name"].as_str().unwrap_or_default().into()
                    } else {
                        PathBuf::from(list[0].as_str().unwrap_or_default())
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    };
                    let bytes = v["bytes"].as_u64().unwrap_or_default();
                    let direction = if sent { "↑" } else { "↓" };
                    self.status = format!(
                        "{} {}   ·   Verified",
                        if sent { "Sent" } else { "Received" },
                        label
                    );
                    if let Some(route) = v["route"].as_str().filter(|s| !s.is_empty()) {
                        self.status.push_str(&format!(" · {route}"));
                    }
                    let elapsed = v["ms"].as_u64().unwrap_or(0);
                    if elapsed >= 100 {
                        self.status.push_str(&format!(
                            "   ·   {:.1} MB/s",
                            bytes.saturating_sub(v["resumed"].as_u64().unwrap_or_default()) as f64
                                / 1000.
                                / elapsed as f64
                        ));
                    }
                    if let Ok(db) = self.db.lock() {
                        let _ = db.record_history(
                            SessionId::new(),
                            &format!("{direction} {label}"),
                            list.len() as i64,
                            bytes,
                            "Verified",
                            now_unix_secs(),
                        );
                    }
                    if let Ok(mut log) = self.activity.lock() {
                        log.insert(
                            0,
                            ActivityEntry {
                                direction,
                                label,
                                bytes,
                                status: "Verified".into(),
                                ok: true,
                            },
                        );
                    }
                    if sent {
                        self.staged.clear();
                    }
                    self.busy = false;
                    self.progress = None;
                }
                _ => {}
            }
        }
    }
    fn history(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(t("Transfers", 26., INK).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, "Open downloads", false, 152.) {
                    let _ = std::fs::create_dir_all(&self.download_dir);
                    let _ = std::process::Command::new(if cfg!(windows) {
                        "explorer"
                    } else if cfg!(target_os = "macos") {
                        "open"
                    } else {
                        "xdg-open"
                    })
                    .arg(&self.download_dir)
                    .spawn();
                }
            });
        });
        ui.add_space(16.);
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Ok(history) = self.activity.lock() {
                if history.is_empty() {
                    ui.label(t(
                        "Files you send and receive will appear here.",
                        16.,
                        MUTED,
                    ));
                }
                for entry in history.iter() {
                    panel(WHITE, 15).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(t(
                                format!(
                                    "{}   ·   {}",
                                    if entry.direction == "↑" {
                                        "Sent"
                                    } else {
                                        "Received"
                                    },
                                    entry.label.replace(" → ", " · ").replace(" ← ", " · ")
                                ),
                                16.,
                                INK,
                            ))
                            .truncate(),
                        )
                        .on_hover_text(&entry.label);
                        ui.label(t(
                            format!("{}   ·   {}", format_bytes(entry.bytes), entry.status),
                            14.,
                            if entry.ok { MUTED } else { Color32::DARK_RED },
                        ));
                    });
                    ui.add_space(6.);
                }
            }
        });
    }
    fn show_pair(&mut self, ui: &mut egui::Ui) {
        if !self.busy && btn(ui, "Back to sharing", false, 168.) {
            self.tab = Tab::Home;
        }
        ui.add_space(10.);
        let mut peers: Vec<_> = self
            .peers
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.direct.is_some())
            .cloned()
            .collect();
        peers.sort_by_key(|p| p.alias.clone());
        ui.spacing_mut().item_spacing.x = 24.;
        ui.columns(2,|cols|{
 panel(WHITE,22).show(&mut cols[0],|ui|{
 ui.set_min_size(vec2(ui.available_width(),400.));
 ui.vertical_centered(|ui|{
 ui.label(t("Your QR code",22.,INK));
 ui.label(t("Scan with ZestDeck on Android",15.,MUTED));
 ui.add_space(13.);
 if let Some((modules,width))=&self.qr { draw_qr(ui,modules,*width,202.); }
 ui.add_space(12.);
 ui.label(t("Your four-digit code",15.,MUTED));
 ui.label(t(self.pin.chars().map(|c|c.to_string()).collect::<Vec<_>>().join("  "),34.,BLUE));
 if ui.add(Button::new(t("Refresh code",15.,BLUE)).frame(false)).clicked(){self.command(json!({"op":"refresh"}));}
 });
 });
 panel(WHITE,26).show(&mut cols[1],|ui|{
 ui.set_min_size(vec2(ui.available_width(),392.));
 ui.label(t("Enter a code",22.,INK));
 ui.label(t("Use this for another PC or phone.",15.,MUTED));
 ui.add_space(17.);
 ui.label(t("Choose the device showing the code",15.,INK));
 ui.spacing_mut().item_spacing.x=6.;
 egui::ScrollArea::vertical().id_salt("peers").max_height(104.).auto_shrink([false,false]).show(ui,|ui|{
 if peers.is_empty(){ui.add_space(10.);ui.label(t("Looking for devices… Open ZestDeck on the same Wi-Fi or hotspot.",15.,MUTED));}
 if peers.len()==1{self.target=peers[0].node_id.to_hex();}
 for p in &peers{
 let id=p.node_id.to_hex();
 let active=self.target==id;
 if ui.add_sized([ui.available_width(),42.],Button::new(t(format!("{}  ·  {}",p.alias,p.os_type.as_str()),16.,if active{BLUE}else{INK})).fill(if active{PALE}else{BG}).stroke(Stroke::NONE).corner_radius(12)).clicked(){self.target=id;}
 }
 });
 ui.add_space(9.);
 ui.label(t("Their four-digit code",15.,INK));
 let r=Frame::new().fill(BG).stroke(Stroke::new(1.0_f32,PALE)).inner_margin(10).corner_radius(12).show(ui,|ui|ui.add(egui::TextEdit::singleline(&mut self.entry).font(FontId::monospace(25.)).char_limit(4).hint_text("0000").frame(false).desired_width(ui.available_width()))).inner;
 self.entry.retain(|c|c.is_ascii_digit());
 ui.add_space(11.);
 let peer=peers.iter().find(|p|p.node_id.to_hex()==self.target);
 let ok=self.entry.len()==4&&peer.is_some()&&!self.busy;
 let click=ui.add_enabled_ui(ok,|ui|btn(ui,"Connect",true,ui.available_width())).inner;
 if ok&&(click||r.lost_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter))){
 let p=peer.unwrap();
 if let Some(addr)=p.addrs.iter().find(|a|a.is_ipv4()){
 self.busy=true;self.status="Connecting…".into();self.command(json!({"op":"join","address":format!("{addr}:{}",p.direct.unwrap()),"key":self.entry}));
 }}
 });
 });
    }
    fn connected(&mut self, ui: &mut egui::Ui) {
        panel(Color32::from_rgb(222, 248, 237), 18).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui(vec2((ui.available_width() - 160.).max(100.), 44.), |ui| {
                    ui.add(
                        egui::Label::new(t(format!("Connected to {}", self.partner), 20., INK))
                            .truncate(),
                    )
                    .on_hover_text(&self.partner);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !self.busy && btn(ui, "Disconnect", false, 132.) {
                        self.command(json!({"op":"leave"}));
                    }
                });
            });
        });
        ui.add_space(16.);
        if self.busy {
            panel(WHITE, 24).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(t(&self.status, 18., INK));
                ui.add_space(12.);
                if let Some(f) = self.progress {
                    ui.add(egui::ProgressBar::new(f).fill(BLUE).desired_height(12.));
                } else {
                    ui.spinner();
                }
                ui.add_space(16.);
                if self.cancelling || self.status == "Preparing transfer…" {
                    return;
                }
                let label = if self.can_cancel {
                    "×  Cancel transfer"
                } else {
                    "Stop and disconnect"
                };
                let hint = if self.can_cancel {
                    "Keep this device paired"
                } else {
                    "Update both apps to cancel without disconnecting."
                };
                if !self.can_cancel {
                    ui.label(t(hint, 14., MUTED));
                }
                if ui
                    .add_sized(
                        [208., 46.],
                        Button::new(t(label, 16., Color32::from_rgb(166, 32, 49)))
                            .fill(Color32::from_rgb(255, 233, 236))
                            .stroke(Stroke::NONE)
                            .corner_radius(12),
                    )
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.session.cancel.stop();
                    self.cancelling = true;
                    self.status = "Cancelling…".into();
                }
            });
            return;
        }
        if !self.status.is_empty() {
            ui.label(t(&self.status, 15., INK));
            ui.add_space(10.);
        }
        panel(WHITE, 24).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_enabled_ui(!self.busy, |ui| {
                ui.horizontal(|ui| {
                    if btn(ui, "+   Choose files", true, 168.) {
                        if let Some(paths) = rfd::FileDialog::new().pick_files() {
                            self.stage_paths(paths);
                        }
                    }
                    if btn(ui, "Folder", false, 110.) {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            self.stage_paths(vec![p]);
                        }
                    }
                    if btn(ui, "Text or link", false, 128.) {
                        self.note = true;
                    }
                });
                ui.add_space(16.);
                if self.staged.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(25.);
                        let (art, _) =
                            ui.allocate_exact_size(vec2(112., 112.), egui::Sense::hover());
                        dashboard::artwork(ui, art.center());
                        ui.label(t("Drop files here", 21., INK));
                        ui.label(t(
                            "Your other device can send files back at any time.",
                            15.,
                            MUTED,
                        ));
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(148.)
                        .show(ui, |ui| {
                            for f in &self.staged {
                                ui.add(
                                    egui::Label::new(t(
                                        format!("{}    ·    {}", f.name, format_bytes(f.bytes)),
                                        16.,
                                        INK,
                                    ))
                                    .truncate(),
                                );
                            }
                        });
                    ui.add_space(20.);
                    ui.horizontal(|ui| {
                        if btn(
                            ui,
                            &format!("Send   ·   {}", format_bytes(self.staged_total_bytes())),
                            true,
                            185.,
                        ) {
                            let files = self
                                .staged
                                .iter()
                                .map(|f| json!({"name":f.name,"size":f.bytes,"path":f.path}))
                                .collect::<Vec<_>>();
                            self.busy = true;
                            self.status = "Preparing transfer…".into();
                            self.command(json!({"op":"send","files":files}));
                        }
                        if btn(ui, "Clear", false, 95.) {
                            self.staged.clear();
                        }
                    });
                }
            });
        });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(v) = self.question.clone() {
            let mut answer = None;
            let d = egui::Modal::new("approve".into())
                .frame(panel(WHITE, 24))
                .show(ctx, |ui| {
                    ui.set_width(370.);
                    let name = v["name"].as_str().unwrap_or_default();
                    if let Some(files) = v["files"].as_array() {
                        ui.label(t(format!("Receive from {name}?"), 21., INK));
                        let bytes = v["bytes"].as_u64().unwrap_or_default();
                        ui.label(format_bytes(bytes));
                        let (capacity, free) = dashboard::space(&self.download_dir);
                        if capacity > 0 && free < bytes {
                            ui.label(t(
                                format!(
                                    "Low storage. Only {} free. A new transfer may not fit.",
                                    format_bytes(free)
                                ),
                                15.,
                                Color32::from_rgb(168, 55, 22),
                            ));
                        }
                        egui::ScrollArea::vertical()
                            .max_height(140.)
                            .show(ui, |ui| {
                                for f in files {
                                    ui.label(f["name"].as_str().unwrap_or_default());
                                }
                            });
                    } else {
                        ui.label(t(format!("Pair with {name}?"), 23., INK));
                        ui.label(v["address"].as_str().unwrap_or_default());
                    }
                    ui.label(t(
                        "Only accept devices you recognize. Transfers are encrypted.",
                        15.,
                        MUTED,
                    ));
                    ui.add_space(15.);
                    ui.horizontal(|ui| {
                        if btn(ui, "Accept", true, 160.) {
                            answer = Some(true);
                        }
                        if btn(ui, "Decline", false, 160.) {
                            answer = Some(false);
                        }
                    });
                });
            if d.should_close() {
                answer = Some(false);
            }
            if let Some(yes) = answer {
                self.command(json!({"op":"answer","yes":yes,"id":v["id"]}));
                self.question = None;
                self.busy = yes;
                self.status = if !yes {
                    "Declined"
                } else if v["event"] == "offer" {
                    "Preparing to receive…"
                } else {
                    "Connecting…"
                }
                .into();
            }
        } else if self.note {
            let d = egui::Modal::new("note".into())
                .frame(panel(WHITE, 24))
                .show(ctx, |ui| {
                    ui.set_width(370.);
                    ui.label(t("Text or link", 22., INK));
                    ui.text_edit_multiline(&mut self.text_draft);
                    if btn(ui, "Cancel", false, 108.) {
                        self.note = false;
                    }
                    if btn(ui, "Add as text file", true, 188.) && !self.text_draft.is_empty() {
                        let path = app_data_dir().join(format!("Note-{}.txt", now_unix_secs()));
                        if std::fs::write(&path, &self.text_draft).is_ok() {
                            self.stage_paths(vec![path]);
                            self.text_draft.clear();
                            self.note = false;
                        }
                    }
                });
            if d.should_close() {
                self.note = false;
            }
        }
    }
}
impl eframe::App for ZestDeckApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(150));
        self.receive_events();
        #[cfg(windows)]
        self.poll_direct();
        self.speed.power(self.progress.is_some());
        if self.selection_error.is_none()
            && self.preparing.is_none()
            && self.project.is_none()
            && !self.busy
            && self.question.is_none()
            && !self.note
        {
            if self.tab == Tab::Send
                && self.partner.is_empty()
                && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.tab = Tab::Home;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
                if let Some(paths) = rfd::FileDialog::new().pick_files() {
                    self.stage_paths(paths);
                    self.tab = if self.partner.is_empty() {
                        Tab::Home
                    } else {
                        Tab::Send
                    };
                }
            }
        }
        let dropped: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() && !self.busy {
            self.stage_paths(dropped);
            self.tab = if self.partner.is_empty() {
                Tab::Home
            } else {
                Tab::Send
            };
        }
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(if ctx.content_rect().width() < 985. {
                80.
            } else {
                200.
            })
            .frame(Frame::new().fill(WHITE))
            .show(ctx, |ui| self.desktop_bar(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(24))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(10., 7.);
                if self.tab == Tab::Home {
                    egui::ScrollArea::vertical()
                        .id_salt("home")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.dashboard(ui));
                    return;
                }
                if self.tab == Tab::Speed {
                    egui::ScrollArea::vertical()
                        .id_salt("speed")
                        .show(ui, |ui| {
                            self.speed.show(ui);
                            #[cfg(windows)]
                            self.direct_panel(ui);
                        });
                } else if self.tab == Tab::History {
                    self.history(ui);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("body")
                        .max_height(ui.available_height() - 58.)
                        .show(ui, |ui| {
                            if self.partner.is_empty() {
                                self.show_pair(ui);
                            } else {
                                self.connected(ui);
                            }
                        });
                    ui.add_space(12.);
                    if self.partner.is_empty() {
                        ui.add(egui::Label::new(t(&self.status, 15., MUTED)).truncate())
                            .on_hover_text(&self.status);
                    }
                }
            });
        self.dialogs(ctx);
        self.staging_dialog(ctx);
    }
}
