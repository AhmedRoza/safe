// Safe - UI views (drawing). Split from ui.rs for readability.
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, RichText, CornerRadius, Sense, Stroke, Vec2};

use crate::auth;
use crate::i18n::ar;
use crate::model;
use crate::ui::*;

impl SafeApp {
    pub fn draw_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG))
            .show(ctx, |ui| {
                // animated background: subtle moving neon blobs
                let rect = ui.max_rect();
                let t = self.start_time.elapsed().as_secs_f32();
                let painter = ui.painter();
                let th = self.th;
                for (i, (col, spd)) in [(th.a, 0.31f32), (th.b, 0.23)].iter().enumerate() {
                    let cx = rect.center().x + (t * spd + i as f32 * 2.1).sin() * rect.width() * 0.32;
                    let cy = rect.center().y + (t * spd * 0.8 + i as f32 * 1.3).cos() * rect.height() * 0.30;
                    painter.circle_filled(Pos2::new(cx, cy), rect.width() * 0.35, col.gamma_multiply(0.018));
                }
                self.draw_titlebar(ui, ctx);
                ui.add_space(6.0);
                if self.needs_setup {
                    self.draw_setup(ui);
                } else {
                    self.draw_main(ui);
                }
            });

        self.draw_dialog(ctx);
        self.draw_toasts(ctx);
        self.draw_anim(ctx);
    }

    // ---------------- title bar ----------------
    fn draw_titlebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let bar = egui::Frame::default()
            .fill(Color32::TRANSPARENT)
            .inner_margin(egui::Margin::symmetric(12, 8));
        bar.show(ui, |ui| {
            rtl_row(ui, 28.0, |ui| {
                let close = ui.add(egui::Button::new(RichText::new("×").size(13.0).color(DIM)).frame(false));
                if close.hovered() {
                    ui.painter().circle_filled(close.rect.center(), 11.0, RED.gamma_multiply(0.25));
                }
                if close.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    self.window_visible = false;
                    self.toast(&ar("Safe شغال جنب الساعة"), CYAN);
                }
                let min = ui.add(egui::Button::new(RichText::new("–").size(15.0).color(DIM)).frame(false));
                if min.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                // Maximise / restore, like a normal Windows window (note 18).
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                let maxb = ui
                    .add(egui::Button::new(RichText::new(if maximized { "❐" } else { "□" }).size(12.0).color(DIM)).frame(false))
                    .on_hover_text(ar(if maximized { "رجّع الحجم" } else { "كبّر النافذة" }));
                if maxb.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }

                // logo: pulsing shield
                let (logo_rect, _resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::hover());
                let t = self.start_time.elapsed().as_secs_f32();
                let pulse = 0.5 + 0.5 * (t * 2.0).sin();
                let c = logo_rect.center();
                let s = 11.0;
                let pts = vec![
                    Pos2::new(c.x, c.y - s),
                    Pos2::new(c.x + s * 0.85, c.y - s * 0.55),
                    Pos2::new(c.x + s * 0.75, c.y + s * 0.25),
                    Pos2::new(c.x, c.y + s),
                    Pos2::new(c.x - s * 0.75, c.y + s * 0.25),
                    Pos2::new(c.x - s * 0.85, c.y - s * 0.55),
                ];
                let p = ui.painter();
                let acc = self.th.a;
                p.add(egui::Shape::convex_polygon(pts.clone(), Color32::from_rgb(10, 25, 35), Stroke::NONE));
                p.add(egui::Shape::closed_line(pts, Stroke::new(1.6, acc.gamma_multiply(0.65 + 0.35 * pulse))));
                p.circle_filled(c, 2.6, acc.gamma_multiply(0.7 + 0.3 * pulse));

                ui.label(RichText::new("Safe").font(bold(20.0)).color(TEXT));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(8.0);
                    let locked = self.locked_count();
                    let total = self.state.folders.len();
                    let col = if locked > 0 { GREEN } else { DIM };
                    ui.label(RichText::new(ar(&format!("{}/{} مقفول", locked, total))).font(reg(11.0)).color(col));
                    if !self.attempts.is_empty() {
                        ui.add_space(6.0);
                        ui.label(RichText::new(ar(&format!("⚑ {}", self.attempts.len()))).font(bold(11.0)).color(RED));
                    }
                });

                let resp = ui.interact(ui.max_rect(), ui.id().with("drag"), Sense::drag());
                if resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                // Double-click the title bar toggles full screen, as in any Windows app.
                if resp.double_clicked() {
                    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
            });
        });
    }

    // ---------------- first-run setup ----------------
    fn draw_setup(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(30.0);
            ui.label(RichText::new(ar("أهلاً بيك في Safe")).font(bold(24.0)).color(TEXT));
            ui.add_space(4.0);
            ui.label(RichText::new(ar("حدد الباسورد الأساسي — هو اللي هيفتح ويتحكم في كل حاجة")).font(reg(13.0)).color(DIM));
            ui.add_space(18.0);

            if let Some(code) = self.recovery_code.clone() {
                ui.label(RichText::new(ar("ده كود الاسترجاع بتاعك، احفظه في مكان آمن بره الجهاز")).font(reg(13.0)).color(AMBER));
                ui.add_space(8.0);
                egui::Frame::default()
                    .fill(CARD)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(16))
                    .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.5)))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&code).font(bold(22.0)).color(AMBER));
                    });
                ui.add_space(6.0);
                ui.label(RichText::new(ar("لو الباسورد ضاع، الكود ده هو الوحيد اللي يرجعه")).font(reg(11.5)).color(DIM));
                ui.add_space(10.0);
                // note 5: one button copies the code, no selecting by hand
                if ui
                    .add(
                        egui::Button::new(RichText::new(ar("انسخ الكود")).font(bold(13.0)).color(Color32::BLACK))
                            .fill(AMBER)
                            .min_size(Vec2::new(150.0, 32.0)),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(code.clone());
                    self.toast(&ar("الكود اتنسخ"), GREEN);
                }
                ui.add_space(14.0);
                if ui
                    .add(egui::Button::new(RichText::new(ar("حفظته، ابدأ")).font(bold(14.0)).color(Color32::BLACK)).fill(GREEN).min_size(Vec2::new(180.0, 36.0)))
                    .clicked()
                {
                    self.recovery_code = None;
                    self.needs_setup = false;
                    self.state.password_set = true;
                    self.save();
                    model::log_event("SETUP", "اتعمل باسورد جديد");
                    self.toast(&ar("Safe جاهز"), GREEN);
                }
                return;
            }

            let w = Vec2::new(260.0, 34.0);
            ui.add(egui::TextEdit::singleline(&mut self.setup_pw1).password(true).desired_width(w.x).hint_text(ar("الباسورد")).font(reg(14.0)));
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.setup_pw2).password(true).desired_width(w.x).hint_text(ar("تأكيد الباسورد")).font(reg(14.0)));
            if !self.setup_error.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(ar(&self.setup_error)).font(reg(12.0)).color(RED));
            }
            ui.add_space(14.0);
            let btn = egui::Button::new(RichText::new(ar("إنشاء")).font(bold(14.0)).color(Color32::BLACK)).fill(CYAN).min_size(Vec2::new(180.0, 36.0));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add(btn).clicked() || enter {
                if self.setup_pw1.len() < 4 {
                    self.setup_error = "الباسورد لازم يكون 4 حروف/أرقام على الأقل".into();
                } else if self.setup_pw1 != self.setup_pw2 {
                    self.setup_error = "الباسوردين مش متطابقين".into();
                } else {
                    let code = auth::new_recovery_code();
                    auth::set_password(&mut self.auth, &self.setup_pw1, &code);
                    auth::save(&self.auth);
                    // create the vault key now, so per-folder passwords work from day one
                    let master = self.setup_pw1.clone();
                    let _ = self.ensure_vault(&master);
                    self.wrap_vault_under_code(&code);
                    self.setup_pw2.clear();
                    self.setup_error.clear();
                    self.recovery_code = Some(code);
                }
            }
        });
    }
}

impl SafeApp {
    // ---------------- main screen ----------------
    fn draw_main(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // repair banner: only for a *missing* lock (never for a leftover one)
        if !self.repair_needed.is_empty() {
            let n = self.repair_needed.len();
            egui::Frame::default()
                .fill(AMBER.gamma_multiply(0.08))
                .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.5)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    rtl_row(ui, 26.0, |ui| {
                        ui.label(RichText::new(format!("{} {}", ar("فيه"), ar(&format!("{} فولدر صلاحياته اتغيرت ولسه مفتوح", n)))).font(reg(12.5)).color(AMBER));
                        if ui.button(RichText::new(ar("اقفله تاني")).font(bold(12.0)).color(Color32::BLACK)).clicked() {
                            let idxs: Vec<usize> = self
                                .repair_needed
                                .iter()
                                .filter_map(|(path, _)| self.state.folders.iter().position(|f| &f.path == path))
                                .collect();
                            let ops: Vec<_> = idxs.iter().map(|i| self.protect_op(*i)).collect();
                            self.repair_needed.clear();
                            self.run_ops(ops);
                        }
                    });
                });
            ui.add_space(6.0);
        }

        // action row
        rtl_row(ui, 36.0, |ui| {
            let lockall = egui::Button::new(RichText::new(format!("{}  {}", "🔒", ar("قفل الكل"))).font(bold(13.0)).color(Color32::BLACK)).fill(RED.gamma_multiply(0.85)).min_size(Vec2::new(100.0, 32.0));
            if ui.add(lockall).on_hover_text(ar("يقفل كل الفولدرات فورًا (Ctrl+Alt+S)")).clicked() {
                self.lock_all(false);
            }
            let add = egui::Button::new(RichText::new(format!("{}  {}", "+", ar("إضافة فولدر"))).font(bold(13.0))).min_size(Vec2::new(110.0, 32.0));
            if ui.add(add).clicked() {
                self.dialog = Some(Dialog::AddFolder { input: String::new(), error: String::new() });
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.button(RichText::new("⚙").size(16.0)).on_hover_text(ar("الإعدادات")).clicked() {
                    self.dialog = Some(Dialog::Settings);
                }
                if ui.button(RichText::new("🕓").size(15.0)).on_hover_text(ar("سجل المحاولات")).clicked() {
                    self.dialog = Some(Dialog::Password { purpose: PwPurpose::ViewLog, input: String::new(), error: String::new(), shake_until: None });
                }
                if ui.button(RichText::new("⚑").size(15.0)).on_hover_text(ar("محاولات فتح الفولدرات المقفولة")).clicked() {
                    self.dialog = Some(Dialog::Attempts);
                }
                if ui.button(RichText::new("🩺").size(15.0)).on_hover_text(ar("فحص إن كل فولدر مقفول فعلاً")).clicked() {
                    self.start_health_check();
                    self.dialog = Some(Dialog::Health);
                }
                if ui.button(RichText::new("📊").size(15.0)).on_hover_text(ar("إحصائيات")).clicked() {
                    self.stats_at = None;
                    self.dialog = Some(Dialog::Stats);
                }
                if ui.button(RichText::new("👤").size(15.0)).on_hover_text(ar("تواصل مع أحمد روزا")).clicked() {
                    self.dialog = Some(Dialog::Contact);
                }
                // note 8: every password in one place, behind the master password.
                if ui.button(RichText::new("🔑").size(15.0)).on_hover_text(ar("كل الباسوردات في مكان واحد")).clicked() {
                    self.dialog = Some(Dialog::AllPw { master: String::new(), error: String::new(), items: vec![] });
                }
            });
        });
        ui.add_space(6.0);

        // ---- groups (idea 1): one chip per group with lock / unlock / remove ----
        {
            let groups = self.state.groups.clone();
            let mut lock_g: Option<String> = None;
            let mut unlock_g: Option<String> = None;
            let mut drop_g: Option<String> = None;
            let mut pw_g: Option<String> = None;
            let mut new_group = false;
            rtl_row(ui, 32.0, |ui| {
                if ui
                    .add(egui::Button::new(RichText::new(format!("+ {}", ar("جروب"))).font(bold(11.5)).color(self.th.a)).frame(false))
                    .on_hover_text(ar("اعمل جروب تقفل كل فولدراته مرة واحدة"))
                    .clicked()
                {
                    new_group = true;
                }
                for g in groups.iter().take(6) {
                    let col = crate::theme::group_color(&g.color);
                    let idxs = crate::model::folders_in_group(&self.state, &g.id);
                    let n = idxs.len();
                    let locked = idxs.iter().filter(|i| self.state.folders[**i].protected).count();
                    egui::Frame::default()
                        .fill(col.gamma_multiply(0.10))
                        .stroke(Stroke::new(1.0, col.gamma_multiply(0.45)))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            rtl_row(ui, 22.0, |ui| {
                                if ui
                                    .add(egui::Button::new(RichText::new("×").size(11.0).color(DIM)).frame(false))
                                    .on_hover_text(ar("شيل الجروب (الفولدرات مش هتتفتح)"))
                                    .clicked()
                                {
                                    drop_g = Some(g.id.clone());
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new(ar("فتح")).font(reg(9.5)).color(col)).frame(false))
                                    .on_hover_text(ar("افتح كل فولدرات الجروب (باسورد)"))
                                    .clicked()
                                {
                                    unlock_g = Some(g.id.clone());
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new(ar("قفل")).font(reg(9.5)).color(col)).frame(false))
                                    .on_hover_text(ar("اقفل كل فولدرات الجروب مرة واحدة"))
                                    .clicked()
                                {
                                    lock_g = Some(g.id.clone());
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(if g.has_pw { "🔑" } else { "🔓" })
                                                .font(reg(9.5))
                                                .color(if g.has_pw { AMBER } else { DIM }),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text(if g.has_pw { ar("باسورد الجروب — غيّره أو شيله") } else { ar("حط باسورد للجروب") })
                                    .clicked()
                                {
                                    pw_g = Some(g.id.clone());
                                }
                                ui.label(
                                    RichText::new(format!("{}  {}/{}", ar(&g.name), locked, n))
                                        .font(bold(11.0))
                                        .color(col),
                                );
                            });
                        });
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if groups.is_empty() {
                        ui.label(RichText::new(ar("اعمل جروب واقفل فولدرات كتير بضغطة")).font(reg(10.5)).color(DIM));
                    }
                });
            });
            if new_group {
                self.dialog = Some(Dialog::GroupNew { name: String::new(), color: "violet".into(), error: String::new() });
            }
            if let Some(g) = pw_g {
                self.dialog = Some(Dialog::GroupPw {
                    gid: g,
                    pw1: String::new(),
                    pw2: String::new(),
                    master: String::new(),
                    error: String::new(),
                });
            }
            if let Some(g) = drop_g {
                let name = crate::model::group_name(&self.state, &g);
                crate::model::remove_group(&mut self.state, &g);
                self.save();
                self.toast(&format!("{} {} {}", ar("اتشال الجروب"), ar(&name), ar("— الفولدرات زي ما هي")), AMBER);
            }
            if let Some(g) = lock_g {
                self.lock_group(&g, false);
            }
            if let Some(g) = unlock_g {
                self.dialog = Some(Dialog::Password {
                    purpose: PwPurpose::UnlockGroup(g),
                    input: String::new(),
                    error: String::new(),
                    shake_until: None,
                });
            }
        }
        ui.add_space(6.0);

        // ---- quick lock word (idea 6, option A): typed here, never a global hook ----
        {
            let has_word = !self.state.quick_hash.is_empty();
            let mut fire = false;
            rtl_row(ui, 28.0, |ui| {
                if has_word {
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.quick_input)
                            .password(true)
                            .desired_width(140.0)
                            .hint_text(ar("الكلمة"))
                            .font(reg(12.0)),
                    );
                    if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        fire = true;
                    }
                    ui.label(RichText::new(ar("⚡ قفل سريع:")).font(reg(11.5)).color(self.th.a));
                } else {
                    ui.label(
                        RichText::new(ar("كلمة القفل السريع متحددةش — من الإعدادات"))
                            .font(reg(10.5))
                            .color(DIM),
                    );
                }
            });
            if fire {
                self.quick_lock(&ctx);
            }
        }
        ui.add_space(6.0);

        // ---- health line (idea 8) ----
        if !self.health.is_empty() {
            let bad = self.health.iter().filter(|(_, ok)| !ok).count();
            let (txt, col) = if bad == 0 {
                (ar("كل الفولدرات المقفولة سليمة ✔"), GREEN)
            } else {
                (format!("{} {}", ar("محتاج إصلاح:"), ar(&format!("{} فولدر", bad))), AMBER)
            };
            rtl_row(ui, 18.0, |ui| {
                ui.label(RichText::new(txt).font(reg(10.5)).color(col));
            });
            ui.add_space(4.0);
        }

        // "Execute safely" panic button (idea 7): press and hold, kept apart from normal controls
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click_and_drag());
        let down = resp.is_pointer_button_down_on();
        if down {
            let t0 = *self.hold_start.get_or_insert_with(Instant::now);
            if t0.elapsed().as_secs_f32() >= 0.6 {
                self.hold_start = None;
                self.do_panic(&ctx);
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        } else {
            self.hold_start = None;
        }
        let held = self.hold_start.map(|t| (t.elapsed().as_secs_f32() / 0.6).min(1.0)).unwrap_or(0.0);
        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(10),
            RED.gamma_multiply(0.06 + 0.14 * held),
            Stroke::new(1.2, RED.gamma_multiply(0.45 + 0.4 * held)),
            egui::StrokeKind::Inside,
        );
        if held > 0.0 {
            let mut r = rect;
            r.set_left(rect.right() - rect.width() * held);
            p.rect_filled(r, CornerRadius::same(10), RED.gamma_multiply(0.30));
        }
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            ar("⚡ تنفيذ آمن: اقفل الكل + اخفي الشاشة + فضّي الكليبورد (اضغط وامسك)"),
            bold(11.5),
            RED.gamma_multiply(0.9),
        );
        ui.add_space(8.0);

        // drop zone (note 14): a real drop target, not a thin old box
        let drop_h = 108.0;
        let (drop_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), drop_h), Sense::hover());
        let hovering = !ctx.input(|i| i.raw.hovered_files.is_empty());
        let t = self.start_time.elapsed().as_secs_f32();
        let breathe = 0.5 + 0.5 * (t * 1.4).sin();
        let edge = if hovering { self.th.a } else { self.th.a.gamma_multiply(0.35 + 0.15 * breathe) };
        let dz = ui.painter();
        dz.rect(
            drop_rect,
            CornerRadius::same(16),
            if hovering { self.th.a.gamma_multiply(0.10) } else { CARD.gamma_multiply(0.55) },
            Stroke::NONE,
            egui::StrokeKind::Inside,
        );
        let dashes = 7.0;
        let gap = 5.0;
        let st = Stroke::new(if hovering { 1.8 } else { 1.2 }, edge);
        let r = drop_rect.shrink(0.5);
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for w in corners.windows(2) {
            dz.add(egui::Shape::dashed_line(&[w[0], w[1]], st, dashes, gap));
        }
        let c = drop_rect.center();
        dz.text(
            Pos2::new(c.x, c.y - 22.0),
            Align2::CENTER_CENTER,
            ar("اسحب الفولدر هنا"),
            bold(15.0),
            if hovering { self.th.a } else { TEXT },
        );
        dz.text(
            Pos2::new(c.x, c.y + 2.0),
            Align2::CENTER_CENTER,
            ar("أو اضغط اختار فولدر — بيتقفل بباسورد على طول"),
            reg(11.5),
            DIM,
        );
        let browse_rect = egui::Rect::from_center_size(Pos2::new(c.x, c.y + 32.0), Vec2::new(150.0, 28.0));
        let browse = ui.put(
            browse_rect,
            egui::Button::new(RichText::new(ar("اختار فولدر")).font(bold(12.0)).color(Color32::BLACK))
                .fill(self.th.a)
                .corner_radius(CornerRadius::same(9)),
        );
        if browse.clicked() {
            if let Some(folder) = crate::win::pick_folder() {
                match model::add_folder(&mut self.state, &folder) {
                    Ok(_) => {
                        self.save();
                        self.toast(&format!("{} {}", ar("اتضاف:"), folder), GREEN);
                    }
                    Err(e) if e == "duplicate" => self.toast(&ar("الفولدر ده موجود أصلاً"), AMBER),
                    Err(_) => self.toast(&ar("ده مش فولدر صالح"), RED),
                }
            }
        }
        ctx.input(|i| {
            for f in &i.raw.dropped_files {
                if let Some(p) = &f.path {
                    let s = p.to_string_lossy().to_string();
                    // note 6: a key file dropped on the window opens everything at once.
                    if p.is_file() {
                        match self.import_key_file(&s) {
                            Ok(()) => {
                                self.dialog = Some(Dialog::KeyImport {
                                    path: s.clone(),
                                    pw1: String::new(),
                                    pw2: String::new(),
                                    error: String::new(),
                                    opened: true,
                                });
                                self.toast(&ar("اتفتح كل حاجة بملف المفتاح"), GREEN);
                            }
                            Err(_) => self.toast(&ar("الملف ده مش ملف مفتاح Safe"), RED),
                        }
                        continue;
                    }
                    match model::add_folder(&mut self.state, &s) {
                        Ok(_) => {
                            self.save();
                            self.toast(&format!("{} {}", ar("اتضاف:"), s), GREEN);
                        }
                        Err(e) if e == "duplicate" => self.toast(&ar("الفولدر ده موجود أصلاً"), AMBER),
                        Err(_) => self.toast(&ar("ده مش فولدر صالح"), RED),
                    }
                }
            }
        });
        ui.add_space(8.0);

        // folder cards
        let mut lock_req: Option<usize> = None;
        let mut unlock_req: Option<usize> = None;
        let mut remove_req: Option<usize> = None;
        let mut toggle_hide: Option<usize> = None;
        let mut toggle_icon: Option<usize> = None;
        let mut toggle_name: Option<usize> = None;
        let mut open_req: Option<usize> = None;
        let mut folder_pw_req: Option<usize> = None;
        let mut reveal_req: Option<usize> = None;
        let mut copy_req: Option<usize> = None;
        let reveal_now = self.reveal;
        let reveal_text = self.reveal_text.clone();
        egui::ScrollArea::vertical().id_salt("folders").auto_shrink([false, false]).show(ui, |ui| {
            if self.state.folders.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("⛨").size(44.0).color(DIM.gamma_multiply(0.5)));
                    ui.label(RichText::new(ar("لسه مفيش فولدرات. ضيف أول فولدر تحميه")).font(reg(13.0)).color(DIM));
                });
            }
            let folders = self.state.folders.clone();
            for (i, f) in folders.iter().enumerate() {
                let exists = model::folder_exists(&f.path);
                let resp = egui::Frame::default()
                    .fill(CARD)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0, if f.protected { self.th.a.gamma_multiply(0.35) } else { Color32::from_white_alpha(12) }))
                    .show(ui, |ui| {
                        rtl_row(ui, 44.0, |ui| {
                            let (label, col) = if !exists {
                                (ar("مش موجود"), AMBER)
                            } else if f.protected {
                                (ar("محمي"), GREEN)
                            } else {
                                (ar("مفتوح"), DIM)
                            };
                            egui::Frame::default()
                                .fill(col.gamma_multiply(0.12))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(10, 4))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(label).font(bold(11.5)).color(col));
                                });

                            ui.add_space(6.0);
                            if exists {
                                let (icon, tip, glow) = if f.protected { ("🔒", ar("فتح (باسورد)"), GREEN) } else { ("🔓", ar("قفل"), DIM) };
                                let b = ui.add(egui::Button::new(RichText::new(icon).size(15.0).color(glow)).frame(false)).on_hover_text(tip);
                                if b.clicked() {
                                    if f.protected {
                                        unlock_req = Some(i);
                                    } else {
                                        lock_req = Some(i);
                                    }
                                }
                                // note 8: every per-folder option lives under one "⋯" menu. The card keeps
                                // only the lock/unlock button plus small marks for the options that are on.
                                let menu_col = if f.has_own_pw || f.hidden || f.desktop_ini || f.decoy_name.is_some() { self.th.a } else { DIM };
                                ui.menu_button(RichText::new("...").size(15.0).color(menu_col), |ui| {
                                    ui.set_min_width(190.0);
                                    if !f.protected {
                                        if ui.button(RichText::new(ar("افتح الفولدر")).font(reg(12.5))).clicked() {
                                            open_req = Some(i);
                                            ui.close();
                                        }
                                    }
                                    if ui.button(RichText::new(ar("انسخ المسار")).font(reg(12.5))).clicked() {
                                        copy_req = Some(i);
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button(RichText::new(ar("باسورد خاص للفولدر")).font(reg(12.5))).clicked() {
                                        folder_pw_req = Some(i);
                                        ui.close();
                                    }
                                    if f.has_own_pw && ui.button(RichText::new(ar("اعرض الباسورد")).font(reg(12.5))).clicked() {
                                        reveal_req = Some(i);
                                        ui.close();
                                    }
                                    if !f.protected {
                                        ui.separator();
                                        let eye = if f.hidden { ar("مش هيتخبى مع القفل") } else { ar("يتخبى مع القفل") };
                                        if ui.button(RichText::new(eye).font(reg(12.5))).clicked() {
                                            toggle_hide = Some(i);
                                            ui.close();
                                        }
                                        let ic = if f.fake_icon { ar("أيقونته العادية") } else { ar("أيقونة مقفولة") };
                                        if ui.button(RichText::new(ic).font(reg(12.5))).clicked() {
                                            toggle_icon = Some(i);
                                            ui.close();
                                        }
                                        let nm = if f.fake_name { ar("اسمه الحقيقي") } else { ar("اسم وهمي مع القفل") };
                                        if ui.button(RichText::new(nm).font(reg(12.5))).clicked() {
                                            toggle_name = Some(i);
                                            ui.close();
                                        }
                                        ui.separator();
                                    }
                                    if ui.button(RichText::new(ar("إزالة من القايمة")).font(reg(12.5)).color(RED)).clicked() {
                                        remove_req = Some(i);
                                        ui.close();
                                    }
                                });
                                // state marks stay visible even when the menu is closed
                                if f.has_own_pw {
                                    ui.label(RichText::new("🔑").size(11.0).color(AMBER)).on_hover_text(ar("باسورد خاص"));
                                }
                                if f.hidden {
                                    ui.label(RichText::new("🙈").size(11.0).color(VIOLET));
                                }
                                if f.desktop_ini {
                                    ui.label(RichText::new("🖼").size(11.0).color(CYAN));
                                }
                                if f.decoy_name.is_some() {
                                    ui.label(RichText::new("🏷").size(11.0).color(CYAN));
                                }
                            }

                            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                ui.vertical(|ui| {
                                    let shown = if let Some(d) = &f.decoy_name {
                                        format!("{}  ←  {}", f.real_path(), d)
                                    } else {
                                        f.real_path().to_string()
                                    };
                                    ui.add(egui::Label::new(RichText::new(&shown).font(reg(13.0)).color(if exists { TEXT } else { DIM })).truncate());
                                    let mut bits = vec![format!("{} {}", ar("اتضاف"), &f.added_at)];
                                    if f.has_own_pw {
                                        bits.push(ar("باسورد خاص"));
                                    }
                                    ui.label(RichText::new(bits.join(" · ")).font(reg(10.5)).color(DIM));
                                    if let Some((ri, _)) = reveal_now {
                                        if ri == i && !reveal_text.is_empty() {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!("{} {}", ar("الباسورد:"), reveal_text))
                                                        .font(bold(12.0))
                                                        .color(AMBER),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    }
                                });
                            });
                        });
                    });
                let hov = ctx.animate_bool(ui.id().with((i, "hov")), resp.response.hovered());
                if hov > 0.0 {
                    ui.painter().rect_stroke(resp.response.rect, CornerRadius::same(12), Stroke::new(1.0, self.th.a.gamma_multiply(0.35 * hov)), egui::StrokeKind::Inside);
                }
                if f.protected {
                    let t = self.start_time.elapsed().as_secs_f32();
                    let pulse = 0.5 + 0.5 * (t * 1.6 + i as f32).sin();
                    let r = resp.response.rect;
                    ui.painter().circle_stroke(Pos2::new(r.left() - 6.0, r.center().y), 3.0, Stroke::new(1.5, GREEN.gamma_multiply(0.4 + 0.6 * pulse)));
                }
                ui.add_space(6.0);
            }
        });

        rtl_row(ui, 18.0, |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Ahmed Roza · @ahmed_roza_").font(reg(10.5)).color(DIM.gamma_multiply(0.8)))
                        .frame(false),
                )
                .on_hover_text(ar("تواصل / إنستجرام"))
                .clicked()
            {
                self.dialog = Some(Dialog::Contact);
            }
        });

        if let Some(i) = lock_req {
            self.lock_idx(i, false);
        }
        if let Some(i) = unlock_req {
            self.dialog = Some(Dialog::Password { purpose: PwPurpose::Unlock(i), input: String::new(), error: String::new(), shake_until: None });
        }
        if let Some(i) = remove_req {
            if self.state.folders[i].protected {
                self.toast(&ar("افتح الفولدر الأول قبل ما تشيله"), AMBER);
            } else {
                self.dialog = Some(Dialog::Password { purpose: PwPurpose::Remove(i), input: String::new(), error: String::new(), shake_until: None });
            }
        }
        if let Some(i) = toggle_hide {
            self.state.folders[i].hidden = !self.state.folders[i].hidden;
            self.save();
            let on = self.state.folders[i].hidden;
            self.toast(&ar(if on { "هيتخبى مع القفل" } else { "مش هيتخبى" }), CYAN);
        }
        if let Some(i) = toggle_icon {
            self.state.folders[i].fake_icon = !self.state.folders[i].fake_icon;
            self.save();
            let on = self.state.folders[i].fake_icon;
            self.toast(&ar(if on { "هياخد أيقونة مقفولة" } else { "هيفضل بأيقونته" }), CYAN);
        }
        if let Some(i) = toggle_name {
            self.state.folders[i].fake_name = !self.state.folders[i].fake_name;
            self.save();
            let on = self.state.folders[i].fake_name;
            self.toast(&ar(if on { "هياخد اسم وهمي مع القفل" } else { "هيفضل باسمه" }), AMBER);
        }
        if let Some(i) = copy_req {
            let p = self.state.folders[i].real_path().to_string();
            ctx.copy_text(p.clone());
            self.toast(&format!("{} {}", ar("اتنسخ المسار:"), p), CYAN);
        }
        if let Some(i) = reveal_req {
            self.dialog = Some(Dialog::RevealPw { idx: i, master: String::new(), error: String::new() });
        }
        if let Some(i) = folder_pw_req {
            self.dialog = Some(Dialog::FolderPw { idx: i, pw1: String::new(), pw2: String::new(), master: String::new(), error: String::new() });
        }
        if let Some(i) = open_req {
            let p = self.state.folders[i].path.clone();
            crate::win::open_path(&p);
        }
    }

    // ---------------- lock / unlock animation (idea 6) ----------------
    fn draw_anim(&mut self, ctx: &egui::Context) {
        let (t0, locked) = match self.anim {
            Some(v) => v,
            None => return,
        };
        let p = (t0.elapsed().as_secs_f32() / 0.76).min(1.0);
        let alpha = if p < 0.15 { p / 0.15 } else if p > 0.7 { (1.0 - p) / 0.3 } else { 1.0 };
        let col = if locked { GREEN } else { CYAN };
        let screen = ctx.screen_rect();
        let center = screen.center() + Vec2::new(0.0, -20.0);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lockanim")));
        painter.circle_filled(center, 26.0 + 34.0 * (1.0 - p), col.gamma_multiply(0.10 * alpha));
        let body = egui::Rect::from_center_size(center + Vec2::new(0.0, 10.0), Vec2::new(46.0, 36.0));
        painter.rect_filled(body, CornerRadius::same(8), col.gamma_multiply(0.18 * alpha));
        painter.rect_stroke(body, CornerRadius::same(8), Stroke::new(2.0, col.gamma_multiply(alpha)), egui::StrokeKind::Middle);
        let lift = if locked { 0.0 } else { 6.0 * p };
        let r = 15.0;
        let cy = body.top() - 4.0 - lift;
        let mut pts = Vec::new();
        let mut a = std::f32::consts::PI;
        while a <= 2.0 * std::f32::consts::PI + 0.01 {
            pts.push(Pos2::new(center.x + r * a.cos(), cy + r * a.sin()));
            a += 0.12;
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, col.gamma_multiply(alpha))));
        painter.circle_filled(center + Vec2::new(0.0, 6.0), 3.4, col.gamma_multiply(alpha));
        painter.line_segment(
            [center + Vec2::new(0.0, 8.0), center + Vec2::new(0.0, 17.0)],
            Stroke::new(2.0, col.gamma_multiply(alpha)),
        );
        painter.circle_stroke(center, 20.0 + 60.0 * p, Stroke::new(1.5, col.gamma_multiply(0.35 * alpha)));
    }
}
