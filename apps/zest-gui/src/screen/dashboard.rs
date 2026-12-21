use super::*;
#[derive(Default)]
pub(crate) struct Dashboard {
    disk: (u64, u64),
    checked: Option<std::time::Instant>,
    notice: String,
    export: Option<std::sync::mpsc::Receiver<String>>,
}
#[cfg(windows)]
#[allow(unsafe_code)]
pub(super) fn space(path: &std::path::Path) -> (u64, u64) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            free: *mut u64,
            total: *mut u64,
            unused: *mut u64,
        ) -> i32;
    }
    let Some(folder) = path.ancestors().find(|p| p.is_dir()) else {
        return (0, 0);
    };
    let wide: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0, 0);
    // SAFETY: NUL-terminated directory and two live output buffers. Last output is optional.
    unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut());
    }
    (total, free)
}
#[cfg(not(windows))]
pub(super) fn space(_: &std::path::Path) -> (u64, u64) {
    (0, 0)
}
impl Dashboard {
    fn export(&mut self) {
        if self.export.is_some() {
            return;
        }
        let Some(src) = rfd::FileDialog::new()
            .set_title("Select a file to copy")
            .pick_file()
        else {
            return;
        };
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Choose your synced cloud folder")
            .pick_folder()
        else {
            return;
        };
        let Some(name) = src.file_name() else { return };
        let dst = dir.join(name);
        let (tx, rx) = std::sync::mpsc::channel();
        self.export = Some(rx);
        self.notice = "Copying…".into();
        std::thread::spawn(move || {
            let r = (|| -> std::io::Result<()> {
                let mut input = std::fs::File::open(src)?;
                let mut out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(dst)?;
                std::io::copy(&mut input, &mut out)?;
                out.sync_all()
            })();
            let _ = tx.send(
                match r {
                    Ok(()) => "Copied. Check sync in your cloud app.",
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        "File already exists. Choose another folder."
                    }
                    Err(_) => "Copy failed. Check the destination.",
                }
                .into(),
            );
        });
    }
}
const MINT: Color32 = Color32::from_rgb(101, 235, 206);
const SOFT: Color32 = Color32::from_rgb(207, 219, 239);
pub(super) fn artwork(ui: &egui::Ui, center: Pos2) {
    let p = ui.painter();
    let pt = |x: f32, y: f32| center + vec2(x - 56., y - 56.);
    p.circle_filled(center, 50., Color32::from_rgb(32, 58, 93));
    let turn =
        |x: f32, y: f32, a: f32| center + egui::emath::Rot2::from_angle(a) * vec2(x - 56., y - 56.);
    let poly = |coords: &[(f32, f32)], a, c| {
        p.add(egui::Shape::convex_polygon(
            coords.iter().map(|&(x, y)| turn(x, y, a)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    poly(
        &[(19., 20.), (64., 20.), (64., 78.), (19., 78.)],
        -0.29,
        Color32::from_rgb(117, 150, 255),
    );
    for y in [29., 37., 45.] {
        p.line_segment(
            [turn(26., y, -0.29), turn(51., y, -0.29)],
            Stroke::new(3_f32, SOFT),
        );
    }
    poly(
        &[(32., 29.), (91., 29.), (91., 84.), (32., 84.)],
        0.19,
        WHITE,
    );
    poly(
        &[(37., 34.), (86., 34.), (86., 73.), (37., 73.)],
        0.19,
        Color32::from_rgb(205, 238, 255),
    );
    p.circle_filled(turn(71., 45., 0.19), 5., Color32::from_rgb(255, 179, 66));
    poly(
        &[(37., 61.), (51., 46.), (76., 73.), (37., 73.)],
        0.19,
        BLUE,
    );
    poly(
        &[(55., 73.), (74., 55.), (86., 64.), (86., 73.)],
        0.19,
        Color32::from_rgb(39, 137, 119),
    );
    p.circle_filled(pt(78., 84.), 17., MINT);
    p.line_segment([pt(78., 92.), pt(78., 76.)], Stroke::new(3_f32, INK));
    p.add(egui::Shape::line(
        vec![pt(71., 83.), pt(78., 76.), pt(85., 83.)],
        Stroke::new(3_f32, INK),
    ));
}
const DARK: Color32 = INK;
const SEA: Color32 = BLUE;
const LINE: Color32 = Color32::from_rgb(220, 227, 239);
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, y), vec2(w, h))
}
fn label(ui: &egui::Ui, r: Rect, s: &str, size: f32, c: Color32, bold: bool, center: bool) {
    let family = if bold && cfg!(windows) {
        egui::FontFamily::Name("Semibold".into())
    } else {
        egui::FontFamily::Proportional
    };
    let mut job =
        egui::text::LayoutJob::simple_singleline(s.to_owned(), FontId::new(size, family), c);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let x = if center {
        r.center().x - galley.size().x / 2.
    } else {
        r.left()
    };
    ui.painter()
        .galley(Pos2::new(x, r.center().y - galley.size().y / 2.), galley, c);
}
fn card(ui: &egui::Ui, r: Rect) {
    ui.painter()
        .rect_filled(r.translate(vec2(0., 2.)), 18, Color32::from_black_alpha(5));
    ui.painter().rect_filled(r, 18, WHITE);
    ui.painter()
        .rect_stroke(r, 18, Stroke::new(1_f32, LINE), egui::StrokeKind::Inside);
}
fn action(ui: &mut egui::Ui, r: Rect, title: &str, solid: bool) -> bool {
    let resp = ui
        .put(
            r,
            Button::new(t(title, 14., if solid { INK } else { BLUE }).strong())
                .corner_radius(10)
                .fill(if solid { MINT } else { WHITE })
                .stroke(Stroke::new(1_f32, if solid { MINT } else { LINE }))
                .min_size(r.size()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.clicked()
}
fn line(ui: &egui::Ui, r: Rect, coords: &[(f32, f32)], color: Color32) {
    ui.painter().add(egui::Shape::line(
        coords.iter().map(|(x, y)| r.min + vec2(*x, *y)).collect(),
        Stroke::new(1.7_f32, color),
    ));
}
impl ZestDeckApp {
    pub(super) fn desktop_bar(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let x = area.left();
        let y = area.top();
        let w = area.width();
        let compact = w < 140.;
        let brand = rect(x + 20., y + 24., 40., 40.);
        let p = ui.painter().clone();
        p.rect_filled(brand, 12, INK);
        line(ui, brand, &[(9., 15.), (30., 15.), (24., 9.)], MINT);
        line(ui, brand, &[(31., 25.), (10., 25.), (16., 31.)], MINT);
        if !compact {
            label(
                ui,
                rect(x + 69., y + 24., w - 72., 40.),
                "ZestDeck",
                21.,
                INK,
                true,
                false,
            );
        }
        p.vline(area.right() - 1., area.y_range(), Stroke::new(1_f32, LINE));
        for (i, (tab, name)) in [
            (Tab::Home, "Share"),
            (Tab::History, "Transfers"),
            (Tab::Speed, "Speed"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.tab == tab || tab == Tab::Home && self.tab == Tab::Send;
            let r = rect(x + 12., y + 100. + i as f32 * 62., w - 24., 54.);
            let b = ui
                .interact(r, ui.id().with(("menu", i)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(name);
            if active || b.hovered() || b.has_focus() {
                p.rect_filled(r, 12, if active { PALE } else { BG });
            }
            if b.has_focus() {
                p.rect_stroke(r, 12, Stroke::new(2_f32, BLUE), egui::StrokeKind::Inside);
            }
            let c = if active { BLUE } else { MUTED };
            let icon = rect(
                r.left() + 16.,
                r.top() + if compact { 6. } else { 15. },
                24.,
                24.,
            );
            match i {
                0 => {
                    line(ui, icon, &[(3., 8.), (20., 8.), (15., 3.)], c);
                    line(ui, icon, &[(21., 16.), (4., 16.), (9., 21.)], c);
                }
                1 => {
                    p.circle_stroke(icon.center(), 9., Stroke::new(1.7_f32, c));
                    line(ui, icon, &[(12., 6.), (12., 12.), (16., 14.)], c);
                }
                _ => {
                    let arc: Vec<_> = (0..=26)
                        .map(|j| {
                            let a = 2.8 + j as f32 * 0.145;
                            (12. + 10. * a.cos(), 15. + 10. * a.sin())
                        })
                        .collect();
                    line(ui, icon, &arc, c);
                    line(ui, icon, &[(12., 15.), (17., 9.)], c);
                    p.circle_filled(icon.min + vec2(12., 15.), 2., c);
                }
            }
            if compact {
                label(ui, rect(x, r.top() + 30., w, 22.), name, 12., c, true, true);
            } else {
                label(
                    ui,
                    rect(x + 64., r.top(), w - 68., 54.),
                    name,
                    15.,
                    c,
                    true,
                    false,
                );
            }
            if b.clicked() && !self.busy {
                self.tab = if tab == Tab::Home && !self.partner.is_empty() {
                    Tab::Send
                } else {
                    tab
                };
                if tab == Tab::Speed {
                    self.speed.refresh();
                }
            }
        }
        let bottom = area.bottom();
        p.hline(
            x + 16. ..=area.right() - 16.,
            bottom - 91.,
            Stroke::new(1_f32, LINE),
        );
        let pc = rect(x + 28., bottom - 59., 24., 24.);
        line(
            ui,
            pc,
            &[(1., 1.), (23., 1.), (23., 16.), (1., 16.), (1., 1.)],
            MUTED,
        );
        line(ui, pc, &[(12., 16.), (12., 21.)], MUTED);
        line(ui, pc, &[(6., 21.), (18., 21.)], MUTED);
        if !compact {
            label(
                ui,
                rect(x + 64., bottom - 70., w - 76., 21.),
                "This device",
                12.,
                MUTED,
                false,
                false,
            );
            label(
                ui,
                rect(x + 64., bottom - 49., w - 76., 24.),
                &self.identity.alias,
                13.,
                INK,
                true,
                false,
            );
        }
        ui.interact(
            rect(x + 8., bottom - 84., w - 16., 80.),
            ui.id().with("device"),
            egui::Sense::hover(),
        )
        .on_hover_text(&self.identity.alias);
    }
    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui) {
        let dash = &mut self.dashboard;
        if dash.checked.is_none_or(|t| t.elapsed().as_secs() > 15) {
            dash.disk = space(&self.download_dir);
            dash.checked = Some(std::time::Instant::now());
        }
        if let Some(Ok(s)) = dash.export.as_ref().map(|rx| rx.try_recv()) {
            dash.notice = s;
            dash.export = None;
        }
        let w = ui.available_width();
        let h = ui.available_height().max(642.);
        let (area, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
        let x = area.left();
        let y = area.top() + 68.;
        let h = h - 68.;
        label(
            ui,
            rect(x, area.top(), w - 180., 48.),
            "Share",
            29.,
            INK,
            true,
            false,
        );
        if action(
            ui,
            rect(x + w - 158., area.top(), 158., 42.),
            "Open downloads",
            false,
        ) {
            let _ = std::fs::create_dir_all(&self.download_dir);
            let _ = std::process::Command::new("explorer.exe")
                .arg(&self.download_dir)
                .spawn();
        }
        let right = (w * 0.365).clamp(267., 390.);
        let gap = 20.;
        let left = w - gap - right;
        let rx = x + left + gap;
        let top = (h * 0.58).clamp(350., 410.);
        let drop = rect(x + 20., y + 58., left - 40., top - 149.);
        let hover = ui.input(|i| !i.raw.hovered_files.is_empty());
        let p = ui.painter().clone();
        p.rect_filled(rect(x, y, left, top), 18, INK);
        card(ui, rect(rx, y, right, top));
        label(
            ui,
            rect(x + 23., y + 13., 140., 36.),
            "Send files",
            20.,
            WHITE,
            true,
            false,
        );
        let cloud = rect(x + left - 132., y + 13., 119., 36.);
        if ui
            .interact(cloud, ui.id().with("cloud"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Copy a file to a synced cloud folder")
            .clicked()
        {
            dash.export();
        }
        label(ui, cloud, "Cloud folder", 13., MINT, true, true);
        let pick = ui
            .interact(drop, ui.id().with("choose"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        p.rect_filled(
            drop,
            14,
            if hover || pick.hovered() || pick.has_focus() {
                Color32::from_rgb(35, 61, 100)
            } else {
                Color32::from_rgb(24, 45, 75)
            },
        );
        let stroke = Stroke::new(
            1.4_f32,
            if hover || pick.has_focus() {
                MINT
            } else {
                Color32::from_rgb(86, 113, 151)
            },
        );
        let mut path = Vec::new();
        for (c, angle) in [
            (drop.right_top() + vec2(-14., 14.), -90.),
            (drop.right_bottom() - vec2(14., 14.), 0.),
            (drop.left_bottom() + vec2(14., -14.), 90.),
            (drop.left_top() + vec2(14., 14.), 180.),
        ] {
            for k in 0..=10 {
                let a = (angle + 9. * k as f32).to_radians();
                path.push(c + vec2(a.cos(), a.sin()) * 14.);
            }
        }
        path.push(path[0]);
        p.extend(egui::Shape::dashed_line(&path, stroke, 6., 5.));
        let cx = drop.center().x;
        let cy = drop.center().y;
        if self.staged.is_empty() {
            artwork(ui, Pos2::new(cx, cy - 32.));
            label(
                ui,
                rect(drop.left(), cy + 18., drop.width(), 34.),
                if hover {
                    "Release to add files"
                } else {
                    "Drop files or folders here"
                },
                18.,
                WHITE,
                true,
                true,
            );
            label(
                ui,
                rect(drop.left(), cy + 51., drop.width(), 24.),
                "Click to browse or press Ctrl+O",
                13.,
                SOFT,
                false,
                true,
            );
        } else {
            let n = self.staged.len();
            label(
                ui,
                rect(drop.left(), cy - 72., drop.width(), 30.),
                &format!(
                    "{} selected   ·   {}",
                    n,
                    format_bytes(self.staged_total_bytes())
                ),
                17.,
                WHITE,
                true,
                true,
            );
            for (i, item) in self.staged.iter().take(3).enumerate() {
                label(
                    ui,
                    rect(
                        drop.left() + 20.,
                        cy - 40. + i as f32 * 24.,
                        drop.width() - 40.,
                        22.,
                    ),
                    &item.name,
                    13.,
                    SOFT,
                    false,
                    true,
                );
            }
            label(
                ui,
                rect(drop.left(), cy + 39., drop.width(), 32.),
                "Pair a device to send",
                14.,
                MINT,
                true,
                true,
            );
        }
        let by = y + top - 69.;
        let bw = (left - 60.) / 3.;
        if action(
            ui,
            rect(x + 20., by, bw, 46.),
            if bw < 110. { "Files" } else { "Choose files" },
            true,
        ) || pick.clicked()
        {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                self.stage_paths(files);
            }
        }
        if action(
            ui,
            rect(x + 30. + bw, by, bw, 46.),
            if bw < 110. { "Folder" } else { "Add folder" },
            false,
        ) {
            if let Some(f) = rfd::FileDialog::new().pick_folder() {
                self.stage_paths(vec![f]);
            }
        }
        if self.staged.is_empty() {
            if action(
                ui,
                rect(x + 40. + 2. * bw, by, bw, 46.),
                if bw < 110. { "Text" } else { "Text or link" },
                false,
            ) {
                self.note = true;
            }
        } else if action(ui, rect(x + 40. + 2. * bw, by, bw, 46.), "Clear", false) {
            self.staged.clear();
        }
        label(
            ui,
            rect(rx, y + 13., right, 36.),
            "Pair a device",
            21.,
            DARK,
            true,
            true,
        );
        label(
            ui,
            rect(rx, y + 47., right, 22.),
            "Scan with ZestDeck on your phone",
            13.,
            MUTED,
            false,
            true,
        );
        let size = top - 199.;
        let px = rx + right / 2.;
        let qr = rect(px - size / 2., y + 74., size, size);
        p.rect_stroke(qr, 12, Stroke::new(1_f32, LINE), egui::StrokeKind::Outside);
        if let Some((bits, n)) = &self.qr {
            let cell = size / (*n + 8) as f32;
            for (i, _) in bits.iter().enumerate().filter(|(_, b)| **b) {
                let at = qr.min + vec2((4 + i % n) as f32, (4 + i / n) as f32) * cell;
                p.rect_filled(Rect::from_min_size(at, Vec2::splat(cell + 0.35)), 0, DARK);
            }
        }
        let qr_click = ui
            .interact(qr, ui.id().with("qr"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Enlarge QR or refresh your code");
        label(
            ui,
            rect(px - 101., by - 50., 96., 40.),
            "Your code",
            14.,
            MUTED,
            false,
            true,
        );
        label(
            ui,
            rect(px - 4., by - 50., 108., 40.),
            &self.pin,
            28.,
            SEA,
            true,
            true,
        );
        if action(
            ui,
            rect(rx + 22., by, right - 44., 46.),
            "Enter a code",
            false,
        ) || qr_click.clicked()
        {
            self.tab = Tab::Send;
        }
        let bottom = y + h;
        let recent = y + top + 20.;
        card(ui, rect(x, recent, w, bottom - recent - 48.));
        label(
            ui,
            rect(x + 22., recent + 9., 230., 36.),
            "Recent transfers",
            18.,
            DARK,
            true,
            false,
        );
        let open = rect(x + w - 122., recent + 8., 108., 40.);
        label(ui, open, "View all", 14., SEA, true, true);
        if ui
            .interact(open, ui.id().with("all"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.tab = Tab::History;
        }
        let log = self.activity.lock().unwrap();
        if log.is_empty() {
            let cy = recent + 48. + (bottom - recent - 96.) * 0.5;
            let badge = rect(x + 24., cy - 21., 42., 42.);
            p.rect_filled(badge, 12, PALE);
            p.circle_stroke(badge.center(), 11., Stroke::new(1.8_f32, BLUE));
            line(ui, badge, &[(21., 14.), (21., 21.), (27., 24.)], BLUE);
            label(
                ui,
                rect(x + 80., cy - 24., w - 100., 24.),
                "No transfers yet",
                15.,
                INK,
                true,
                false,
            );
            label(
                ui,
                rect(x + 80., cy + 1., w - 100., 23.),
                "Files you send and receive will appear here.",
                13.,
                MUTED,
                false,
                false,
            );
        }
        let count = ((bottom - recent - 104.) / 51.).max(1.) as usize;
        for (i, e) in log.iter().take(count).enumerate() {
            let row = recent + 52. + 51. * i as f32;
            p.line_segment(
                [Pos2::new(x + 22., row), Pos2::new(x + w - 22., row)],
                Stroke::new(1_f32, LINE),
            );
            let sent = e.direction == "↑";
            let color = if sent {
                SEA
            } else {
                Color32::from_rgb(55, 111, 193)
            };
            let icon = rect(x + 22., row + 9., 33., 33.);
            p.rect_filled(
                icon,
                9,
                if sent {
                    PALE
                } else {
                    Color32::from_rgb(231, 242, 255)
                },
            );
            if sent {
                line(ui, icon, &[(10., 23.), (23., 10.), (11., 10.)], color);
                line(ui, icon, &[(23., 10.), (23., 22.)], color);
            } else {
                line(ui, icon, &[(23., 10.), (10., 23.), (22., 23.)], color);
                line(ui, icon, &[(10., 23.), (10., 11.)], color);
            }
            let name = rect(x + 68., row, w - 382., 51.);
            label(
                ui,
                name,
                &e.label.replace(" → ", " · ").replace(" ← ", " · "),
                14.,
                DARK,
                true,
                false,
            );
            ui.interact(name, ui.id().with(("name", i)), egui::Sense::hover())
                .on_hover_text(&e.label);
            label(
                ui,
                rect(x + w - 299., row, 87., 51.),
                if sent { "Sent" } else { "Received" },
                13.,
                MUTED,
                false,
                false,
            );
            label(
                ui,
                rect(x + w - 207., row, 90., 51.),
                &format_bytes(e.bytes),
                13.,
                MUTED,
                false,
                false,
            );
            label(
                ui,
                rect(x + w - 112., row, 101., 51.),
                &e.status,
                13.,
                if e.ok { SEA } else { Color32::DARK_RED },
                true,
                true,
            );
        }
        let (total, free) = self.dashboard.disk;
        let foot = bottom - 34.;
        if total != 0 {
            let bar = rect(x + 4., foot + 14., 98., 6.);
            p.rect_filled(bar, 3, LINE);
            p.rect_filled(
                rect(
                    bar.left(),
                    bar.top(),
                    bar.width() * (1. - free as f32 / total as f32),
                    6.,
                ),
                3,
                SEA,
            );
            label(
                ui,
                rect(x + 114., foot, 192., 34.),
                &format!("{} free", format_bytes(free)),
                13.,
                MUTED,
                false,
                false,
            );
        }
        let info = rect(x + 240., foot, w - 240., 34.);
        let count = self
            .peers
            .lock()
            .unwrap()
            .values()
            .filter(|v| v.direct.is_some())
            .count();
        let notice = if !self.dashboard.notice.is_empty() {
            self.dashboard.notice.clone()
        } else if count == 0 {
            "Use the same Wi-Fi or hotspot".into()
        } else {
            format!("Nearby devices  ·  {count}")
        };
        label(ui, info, &notice, 12., MUTED, false, true);
        if ui
            .interact(info, ui.id().with("notice"), egui::Sense::click())
            .on_hover_text(&notice)
            .clicked()
        {
            self.dashboard.notice.clear();
            if count > 0 {
                self.tab = Tab::Send;
            }
        }
    }
}
