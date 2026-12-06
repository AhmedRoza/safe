// Safe Rescue - أداة إنقاذ مستقلة: بتشيل قفل Safe عن الفولدرات لو الباسورد وكود الاسترجاع ضاعوا.
// لازم تتشغل كمسؤول (Run as administrator). الأفضل تحتفظ بيها على فلاشة، مش على اللابتوب.
//
// v2.2: مسار واحد بدل تلات أزرار:
//   خطوة 1: النطاق (كل الفولدرات / فولدرات محددة)
//   خطوة 2: إيه كمان (الآثار: Run + الريجستري + تتبع المحاولات + SafeData) + مسح الأداة نفسها
//   خطوة 3: تأكيد واحد بيكتب RESCUE، وبيلست كل اللي هيحصل بالترتيب
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui::{self, Align, Color32, Layout, RichText, CornerRadius, Stroke, Vec2};
use safe_core::protect::{self, Op, OpKind};
use safe_core::ui::{bold, configure_style, reg, rtl_row, AMBER, BG, CARD, CYAN, DIM, GREEN, PANEL, RED, TEXT};
use safe_core::{model, win};

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 780.0])
            .with_min_inner_size([520.0, 600.0])
            .with_title("Safe Rescue"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Safe Rescue",
        options,
        Box::new(|cc| {
            configure_style(&cc.egui_ctx);
            Ok(Box::new(Rescue::new()))
        }),
    );
}

struct Entry {
    orig: String,
    decoy: String,
    checked: bool,
}

struct Rescue {
    shot_at: std::time::Instant,
    entries: Vec<Entry>,
    manual: String,
    step: u8,
    /// Scope: true = every folder, false = only the checked ones.
    all: bool,
    // What else to do (step 2).
    clean_autostart: bool,
    clean_registry: bool,
    clean_audit: bool,
    clean_data: bool,
    delete_tool: bool,
    typed: String,
    log: Vec<String>,
    admin: bool,
    done: bool,
}

impl Rescue {
    fn new() -> Self {
        let mut r = Rescue {
            shot_at: std::time::Instant::now(),
            entries: Vec::new(),
            manual: String::new(),
            step: 1,
            all: true,
            clean_autostart: true,
            clean_registry: true,
            clean_audit: true,
            clean_data: true,
            delete_tool: false,
            typed: String::new(),
            log: Vec::new(),
            admin: protect::is_elevated(),
            done: false,
        };
        r.refresh();
        if std::env::var("SAFE_SHOT_NAME").is_ok() && r.entries.is_empty() {
            r.entries = vec![
                Entry { orig: "C:\\Users\\ahmed\\Documents\\SecretFiles".into(), decoy: "Cache 41".into(), checked: true },
                Entry { orig: "C:\\Users\\ahmed\\Pictures\\Private".into(), decoy: String::new(), checked: true },
                Entry { orig: "D:\\Work\\Contracts".into(), decoy: "Temp 12".into(), checked: true },
            ];
        }
        if let Ok(name) = std::env::var("SAFE_SHOT_NAME") {
            // Screenshot mode can jump straight to a step: "rescue-step2", "rescue-step3".
            if name.contains("step2") {
                r.step = 2;
            } else if name.contains("step3") {
                r.step = 3;
            }
        }
        let admin = r.admin;
        r.say(&format!("الأداة اتفتحت. صلاحيات أدمن: {}", if admin { "أيوه" } else { "لأ" }));
        r
    }

    fn say(&mut self, s: &str) {
        let stamp = chrono::Local::now().format("%H:%M:%S").to_string();
        self.log.push(format!("{}  {}", stamp, s));
        model::log_event("RESCUE", s);
    }

    fn refresh(&mut self) {
        let keep: Vec<String> = self.entries.iter().filter(|e| e.checked).map(|e| e.orig.clone()).collect();
        self.entries = win::locked_list()
            .into_iter()
            .map(|(orig, decoy)| {
                let checked = keep.iter().any(|k| k.eq_ignore_ascii_case(&orig));
                Entry { orig, decoy, checked }
            })
            .collect();
    }

    /// Current on-disk path for an entry (the decoy name while it is locked).
    fn current_path(orig: &str, decoy: &str) -> String {
        if decoy.is_empty() {
            return orig.to_string();
        }
        let p = std::path::Path::new(orig);
        match p.parent() {
            Some(parent) => {
                let cand = parent.join(decoy);
                if cand.exists() { cand.to_string_lossy().to_string() } else { orig.to_string() }
            }
            None => orig.to_string(),
        }
    }

    fn unlock_one(&mut self, orig: &str, decoy: &str) -> bool {
        let cur = Self::current_path(orig, decoy);
        let mut op = Op::unprotect(&cur);
        op.desktop_ini = true;
        op.orig_attrs = None;
        op.orig_name = std::path::Path::new(orig)
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        // If the app's state still knows this folder, hand over the backup of his own
        // desktop.ini so the rescue puts his file back instead of just deleting ours.
        let st = model::load_state();
        if let Some(f) = st.folders.iter().find(|f| {
            f.real_path().eq_ignore_ascii_case(orig) || f.path.eq_ignore_ascii_case(&cur)
        }) {
            op.ini_backup = f.ini_backup.clone();
            op.ini_backup_hidden = f.ini_backup_hidden;
            op.orig_attrs = f.orig_attrs;
        }
        match protect::run_ops_with(vec![op], false) {
            Ok(res) => {
                let r = &res.results[0];
                if r.ok {
                    win::hk_remove_locked(orig);
                    self.say(&format!("اتفك القفل: {}", orig));
                    true
                } else {
                    self.say(&format!("فشل {}: {}", orig, r.error));
                    false
                }
            }
            Err(e) => {
                self.say(&format!("فشل {}: {}", orig, e));
                false
            }
        }
    }

    /// The folders this run will touch.
    fn picked(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .filter(|e| self.all || e.checked)
            .map(|e| (e.orig.clone(), e.decoy.clone()))
            .collect()
    }

    /// Plain-language list of what the confirm step is about to do, in order.
    fn plan(&self) -> Vec<String> {
        let mut v = Vec::new();
        let n = self.picked().len();
        if self.all {
            v.push(format!("فك القفل عن كل الفولدرات المسجلة ({})", n));
        } else {
            v.push(format!("فك القفل عن {} فولدر مختار", n));
        }
        if self.clean_registry {
            v.push("مسح قائمة الفولدرات المقفولة من الريجستري".into());
        }
        if self.clean_autostart {
            v.push("شيل Safe من التشغيل التلقائي".into());
        }
        if self.clean_audit {
            v.push("إرجاع سياسة تتبع المحاولات زي ما كانت".into());
        }
        if self.clean_data {
            v.push("مسح SafeData (الباسوردات ونسخ الصلاحيات — مش راجعة)".into());
        }
        if self.delete_tool {
            v.push("مسح الأداة نفسها بعد ما تخلص".into());
        }
        v
    }

    /// Why we can't run yet, if anything.
    fn blocker(&self) -> Option<String> {
        if !self.admin {
            return Some("الأداة لازم تتشغل بـ Run as administrator".into());
        }
        if win::app_running() {
            return Some("اقفل Safe الأول (من التِراي: خروج) وبعدين جرّب تاني".into());
        }
        if self.picked().is_empty() {
            return Some("مفيش فولدرات مختارة".into());
        }
        if self.clean_data && !self.all {
            return Some("مسح SafeData محتاج تفك القفل عن كل الفولدرات الأول (نسخ الصلاحيات بتتمسح معاه)".into());
        }
        None
    }

    fn run(&mut self) {
        if let Some(b) = self.blocker() {
            self.say(&b);
            return;
        }
        let picked = self.picked();
        let mut ok = 0;
        for (orig, decoy) in &picked {
            if self.unlock_one(orig, decoy) {
                ok += 1;
            }
        }
        self.say(&format!("فك القفل: {} من {}", ok, picked.len()));
        // Anything still listed is unlocked by hand below, so no folder is left behind.
        if self.all {
            for (orig, decoy) in win::locked_list() {
                self.unlock_one(&orig, &decoy);
            }
        }
        if self.clean_registry {
            win::clear_locked_list();
            self.say("قائمة الريجستري اتمسحت");
        }
        if self.clean_autostart {
            win::remove_autostart();
            self.say("Safe اتشال من التشغيل التلقائي");
        }
        if self.clean_audit {
            let op = Op {
                kind: OpKind::AuditOff,
                path: String::new(),
                hidden: false,
                decoy: None,
                orig_name: None,
                desktop_ini: false,
                orig_attrs: None,
                need_backup: false,
                backup_name: String::new(),
                ini_backup: None,
                ini_backup_hidden: false,
            };
            let _ = protect::run_ops_with(vec![op], false);
            self.say("سياسة تتبع المحاولات رجعت زي ما كانت");
        }
        if self.clean_data {
            let data = model::data_dir();
            match std::fs::remove_dir_all(&data) {
                Ok(_) => self.say(&format!("اتمسح فولدر البيانات: {}", data.to_string_lossy())),
                Err(e) => self.say(&format!("مش قادر أمسح SafeData: {}", e)),
            }
        }
        self.done = true;
        self.entries.clear();
        self.say("خلص. كل اللي فوق ده اتنفذ بالترتيب.");
        if self.delete_tool {
            match win::delete_self() {
                Ok(_) => {
                    self.say("الأداة هتمسح نفسها بعد ما تقفل");
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    std::process::exit(0);
                }
                Err(e) => self.say(&format!("مش قادر أمسح الأداة: {}", e)),
            }
        }
    }
}

impl eframe::App for Rescue {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if std::env::var("SAFE_SHOT_NAME").is_ok() {
            if self.shot_at.elapsed() > std::time::Duration::from_millis(1500) {
                self.shot_at = std::time::Instant::now() + std::time::Duration::from_secs(3600);
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let mut saved = false;
            ctx.input(|i| {
                for e in &i.events {
                    if let egui::Event::Screenshot { image, .. } = e {
                        let dir = std::env::var("SAFE_SHOT_DIR").unwrap_or_else(|_| "/shots".into());
                        let _ = std::fs::create_dir_all(&dir);
                        let name = std::env::var("SAFE_SHOT_NAME").unwrap_or_else(|_| "shot".into());
                        let p = format!("{}/{}.png", dir, name);
                        if let Ok(f) = std::fs::File::create(&p) {
                            let mut w = std::io::BufWriter::new(f);
                            if let Some(rgba) = image::RgbaImage::from_raw(
                                image.width() as u32,
                                image.height() as u32,
                                image.as_raw().to_vec(),
                            ) {
                                use std::io::Write;
                                let _ = image::DynamicImage::ImageRgba8(rgba).write_to(&mut w, image::ImageFormat::Png);
                                let _ = w.flush();
                            }
                        }
                        println!("screenshot saved: {}", p);
                        saved = true;
                    }
                }
            });
            if saved {
                std::process::exit(0);
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::same(16)))
            .show(ctx, |ui| {
                rtl_row(ui, 34.0, |ui| {
                    ui.label(RichText::new("Safe Rescue").font(bold(22.0)).color(TEXT));
                    ui.label(RichText::new(format!("v{}", safe_core::VERSION)).font(reg(11.0)).color(DIM));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let (t, c) = if self.admin { ("مسؤول", GREEN) } else { ("مش مسؤول", RED) };
                        egui::Frame::default()
                            .fill(c.gamma_multiply(0.15))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(RichText::new(t).font(bold(11.0)).color(c));
                            });
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(safe_core::i18n::ar("أداة إنقاذ: بتشيل قفل Safe من غير باسورد. خليها على فلاشة، مش على اللابتوب."))
                        .font(reg(11.5))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(safe_core::i18n::ar("مفيش باسورد هنا بالتصميم: أي حد معاه الأداة دي وشغّلها كمسؤول يقدر يفتح كل حاجة."))
                        .font(reg(11.0))
                        .color(AMBER),
                );
                if !self.admin {
                    ui.add_space(6.0);
                    ui.label(RichText::new(safe_core::i18n::ar("اقفل الأداة وشغلها بـ Run as administrator")).font(reg(12.0)).color(RED));
                }
                // note 1: one button that closes the main program, so he never has to hunt for
                // the tray icon first.
                ui.add_space(8.0);
                rtl_row(ui, 30.0, |ui| {
                    let running = win::app_running();
                    let b = egui::Button::new(
                        RichText::new(safe_core::i18n::ar("اقفل برنامج Safe")).font(bold(12.0)).color(Color32::BLACK),
                    )
                    .fill(AMBER);
                    if ui
                        .add_enabled(running, b)
                        .on_hover_text(safe_core::i18n::ar("يقفل Safe.exe علشان الأداة تكمل من غير ما تدور على أيقونته"))
                        .clicked()
                    {
                        match win::kill_app() {
                            Ok(()) => {
                                self.say("برنامج Safe اتقفل");
                                self.refresh();
                            }
                            Err(e) => self.say(&format!("مش قادر أقفل Safe: {}", e)),
                        }
                    }
                    let (t, c) = if running {
                        ("برنامج Safe شغال دلوقتي", AMBER)
                    } else {
                        ("برنامج Safe مش شغال", DIM)
                    };
                    ui.label(RichText::new(safe_core::i18n::ar(t)).font(reg(11.0)).color(c));
                });
                ui.add_space(10.0);

                // ---- step indicator ----
                rtl_row(ui, 26.0, |ui| {
                    for (n, label) in [(3u8, "تأكيد"), (2u8, "إيه كمان"), (1u8, "النطاق")] {
                        let active = self.step == n;
                        let past = self.step > n;
                        let col = if active { CYAN } else if past { GREEN } else { DIM };
                        egui::Frame::default()
                            .fill(if active { col.gamma_multiply(0.15) } else { Color32::TRANSPARENT })
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(9, 3))
                            .show(ui, |ui| {
                                ui.label(RichText::new(safe_core::i18n::ar(&format!("{} {}", n, label))).font(bold(11.0)).color(col));
                            });
                    }
                });
                ui.add_space(8.0);

                match self.step {
                    1 => self.step_scope(ui),
                    2 => self.step_extras(ui),
                    _ => self.step_confirm(ui),
                }

                ui.add_space(8.0);
                // ---- log ----
                egui::Frame::default()
                    .fill(CARD)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("rescue_log").max_height(150.0).stick_to_bottom(true).show(ui, |ui| {
                            for l in self.log.iter().rev().take(120) {
                                ui.label(RichText::new(safe_core::i18n::ar_ltr(l)).font(reg(11.0)).color(DIM));
                            }
                        });
                    });
            });
    }
}

impl Rescue {
    /// Step 1: which folders.
    fn step_scope(&mut self, ui: &mut egui::Ui) {
        egui::Frame::default()
            .fill(PANEL)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.label(RichText::new(safe_core::i18n::ar("1) تفتح إيه؟")).font(bold(14.0)).color(CYAN));
                ui.add_space(6.0);
                ui.radio_value(&mut self.all, true, RichText::new(safe_core::i18n::ar("كل الفولدرات المسجلة")).font(reg(13.0)).color(TEXT));
                ui.radio_value(&mut self.all, false, RichText::new(safe_core::i18n::ar("فولدرات محددة")).font(reg(13.0)).color(TEXT));
                ui.add_space(6.0);
                if self.all {
                    ui.label(
                        RichText::new(safe_core::i18n::ar(&format!("{} فولدر في القايمة", self.entries.len())))
                            .font(reg(11.0))
                            .color(DIM),
                    );
                } else {
                    egui::ScrollArea::vertical().id_salt("rescue_folders").max_height(150.0).show(ui, |ui| {
                        if self.entries.is_empty() {
                            ui.label(RichText::new(safe_core::i18n::ar("مفيش فولدرات في القايمة")).font(reg(12.0)).color(DIM));
                        }
                        for e in self.entries.iter_mut() {
                            ui.checkbox(&mut e.checked, RichText::new(&e.orig).font(reg(12.0)).color(TEXT));
                        }
                    });
                }
                ui.add_space(6.0);
                rtl_row(ui, 26.0, |ui| {
                    if ui.button(RichText::new(safe_core::i18n::ar("تحديث القايمة")).font(reg(11.0))).clicked() {
                        self.refresh();
                    }
                    if !self.all {
                        if ui.button(RichText::new(safe_core::i18n::ar("علّم الكل")).font(reg(11.0))).clicked() {
                            for e in self.entries.iter_mut() { e.checked = true; }
                        }
                        if ui.button(RichText::new(safe_core::i18n::ar("شيل العلَم")).font(reg(11.0))).clicked() {
                            for e in self.entries.iter_mut() { e.checked = false; }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new(safe_core::i18n::ar("فولدر مش في القايمة؟")).font(bold(12.0)).color(TEXT));
                rtl_row(ui, 30.0, |ui| {
                    if ui.button(RichText::new(safe_core::i18n::ar("استعرض")).font(reg(11.0))).clicked() {
                        if let Some(p) = win::pick_folder() {
                            self.manual = p;
                        }
                    }
                    if ui.button(RichText::new(safe_core::i18n::ar("ضيفه")).font(reg(11.0))).clicked() {
                        let p = self.manual.trim().to_string();
                        if !p.is_empty() && !self.entries.iter().any(|e| e.orig.eq_ignore_ascii_case(&p)) {
                            self.entries.push(Entry { orig: p, decoy: String::new(), checked: true });
                            self.manual.clear();
                        }
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.manual).desired_width(250.0).hint_text("C:\\Users\\...").font(reg(12.0)));
                });
            });
        ui.add_space(8.0);
        rtl_row(ui, 34.0, |ui| {
            if ui
                .add(egui::Button::new(RichText::new(safe_core::i18n::ar("التالي")).font(bold(13.0)).color(Color32::BLACK)).fill(CYAN).min_size(Vec2::new(120.0, 32.0)))
                .clicked()
            {
                self.step = 2;
            }
        });
    }

    /// Step 2: what else to clean up.
    fn step_extras(&mut self, ui: &mut egui::Ui) {
        egui::Frame::default()
            .fill(PANEL)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.label(RichText::new(safe_core::i18n::ar("2) إيه كمان؟")).font(bold(14.0)).color(CYAN));
                ui.add_space(6.0);
                ui.checkbox(&mut self.clean_registry, RichText::new(safe_core::i18n::ar("امسح قائمة الفولدرات من الريجستري")).font(reg(12.5)).color(TEXT));
                ui.checkbox(&mut self.clean_autostart, RichText::new(safe_core::i18n::ar("شيل Safe من التشغيل التلقائي")).font(reg(12.5)).color(TEXT));
                ui.checkbox(&mut self.clean_audit, RichText::new(safe_core::i18n::ar("رجّع سياسة تتبع المحاولات زي ما كانت")).font(reg(12.5)).color(TEXT));
                ui.checkbox(&mut self.clean_data, RichText::new(safe_core::i18n::ar("امسح SafeData (الباسوردات ونسخ الصلاحيات)")).font(reg(12.5)).color(TEXT));
                ui.label(
                    RichText::new(safe_core::i18n::ar("لو مسحت SafeData مش هتقدر ترجع باسوردات الفولدرات تاني."))
                        .font(reg(10.5))
                        .color(AMBER),
                );
                ui.add_space(6.0);
                ui.checkbox(&mut self.delete_tool, RichText::new(safe_core::i18n::ar("امسح الأداة نفسها بعد ما تخلص")).font(reg(12.5)).color(RED));
                ui.label(
                    RichText::new(safe_core::i18n::ar("مسح الأداة اختياري — لو مسحتها مش هتلاقيها تاني."))
                        .font(reg(10.5))
                        .color(RED.gamma_multiply(0.85)),
                );
            });
        ui.add_space(8.0);
        rtl_row(ui, 34.0, |ui| {
            if ui
                .add(egui::Button::new(RichText::new(safe_core::i18n::ar("التالي")).font(bold(13.0)).color(Color32::BLACK)).fill(CYAN).min_size(Vec2::new(120.0, 32.0)))
                .clicked()
            {
                self.step = 3;
            }
            if ui.button(RichText::new(safe_core::i18n::ar("رجوع")).font(reg(12.0))).clicked() {
                self.step = 1;
            }
        });
    }

    /// Step 3: one confirmation that lists the plan in order.
    fn step_confirm(&mut self, ui: &mut egui::Ui) {
        egui::Frame::default()
            .fill(PANEL)
            .corner_radius(CornerRadius::same(12))
            .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.35)))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.label(RichText::new(safe_core::i18n::ar("3) ده اللي هيحصل، بالترتيب")).font(bold(14.0)).color(AMBER));
                ui.add_space(6.0);
                for (i, line) in self.plan().iter().enumerate() {
                    rtl_row(ui, 20.0, |ui| {
                        ui.label(RichText::new(safe_core::i18n::ar(&format!("{}", i + 1))).font(bold(11.0)).color(DIM));
                        ui.label(RichText::new(safe_core::i18n::ar(line)).font(reg(12.0)).color(TEXT));
                    });
                }
                ui.add_space(8.0);
                if let Some(b) = self.blocker() {
                    ui.label(RichText::new(safe_core::i18n::ar(&b)).font(reg(11.5)).color(RED));
                    ui.add_space(6.0);
                }
                ui.label(RichText::new(safe_core::i18n::ar("اكتب RESCUE للتأكيد")).font(reg(11.5)).color(DIM));
                ui.add(egui::TextEdit::singleline(&mut self.typed).desired_width(200.0).hint_text("RESCUE").font(reg(13.0)));
                ui.add_space(8.0);
                rtl_row(ui, 34.0, |ui| {
                    let ready = self.typed.trim().eq_ignore_ascii_case("RESCUE") && self.blocker().is_none();
                    if ui
                        .add_enabled(
                            ready,
                            egui::Button::new(RichText::new(safe_core::i18n::ar("نفّذ")).font(bold(13.0)).color(Color32::BLACK)).fill(AMBER).min_size(Vec2::new(120.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.typed.clear();
                        self.run();
                    }
                    if ui.button(RichText::new(safe_core::i18n::ar("رجوع")).font(reg(12.0))).clicked() {
                        self.step = 2;
                    }
                });
            });
    }
}
