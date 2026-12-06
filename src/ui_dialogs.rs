// Safe - dialogs and toasts.
use std::time::Instant;

use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, RichText, CornerRadius, Sense, Stroke, Vec2};

use crate::auth;
use crate::i18n::ar;
use crate::model;
use crate::protect::OpKind;
use crate::ui::*;
use crate::win::set_autostart;

/// One number tile on the stats screen (idea 7). Fixed width so six of them sit in a tidy grid
/// instead of wrapping into slivers.
fn tile(ui: &mut egui::Ui, title: &str, value: &str, col: Color32) {
    ui.allocate_ui(Vec2::new(132.0, 46.0), |ui| {
        egui::Frame::default()
            .fill(CARD)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(110.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(value).font(bold(15.0)).color(col));
                    ui.label(RichText::new(title).font(reg(10.0)).color(DIM));
                });
            });
    });
}

/// note 16: Enter confirms in every dialog, not just the password one.
fn enter(ui: &egui::Ui) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Enter))
}

fn human_bytes(b: u64) -> String {
    let mb = b as f64 / (1024.0 * 1024.0);
    if mb >= 10.0 { format!("{:.0} MB", mb) } else { format!("{:.1} MB", mb) }
}

fn human_uptime(secs: u64) -> String {
    if secs < 60 {
        format!("{} ث", secs)
    } else if secs < 3600 {
        format!("{} د", secs / 60)
    } else {
        format!("{} س {} د", secs / 3600, (secs % 3600) / 60)
    }
}

fn human_ms(ms: u64) -> String {
    if ms == 0 {
        "-".to_string()
    } else if ms < 1000 {
        format!("{} ms", ms)
    } else {
        format!("{:.1} ث", ms as f64 / 1000.0)
    }
}

impl SafeApp {
    fn dim_background(ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("dim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.painter().rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(160));
            });
    }

    pub fn draw_dialog(&mut self, ctx: &egui::Context) {
        if self.dialog.is_none() {
            return;
        }
        let mut dialog = self.dialog.take().unwrap();
        Self::dim_background(ctx);
        let mut close = false;
        let mut next_dialog: Option<Dialog> = None;
        // The dialog is taken out of `self` while it renders, so `submit_password()` (which reads
        // it back out of `self.dialog`) has to run *after* it is put back - otherwise the confirm
        // button was a silent no-op and no password ever opened anything.
        let mut submit_pw = false;
        egui::Window::new("dialog")
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .frame(
                egui::Frame::default()
                    .fill(PANEL)
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0, self.th.a.gamma_multiply(0.3)))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(320.0);
                match &mut dialog {
                    Dialog::Password { purpose, input, error, shake_until } => {
                        let folder_pw = match purpose {
                            PwPurpose::Unlock(i) => {
                                self.state.folders.get(*i).map(|f| f.has_own_pw).unwrap_or(false)
                            }
                            PwPurpose::UnlockGroup(g) => crate::model::folders_in_group(&self.state, g)
                                .iter()
                                .any(|i| self.state.folders[*i].has_own_pw),
                            _ => false,
                        };
                        let title = match purpose {
                            PwPurpose::Unlock(_) => "الباسورد عشان تفتح الفولدر",
                            PwPurpose::UnlockGroup(_) => "الباسورد عشان تفتح فولدرات الجروب",
                            PwPurpose::Remove(_) => "الباسورد عشان تشيل الفولدر من القايمة",
                            PwPurpose::Exit => "الباسورد عشان تقفل Safe",
                            PwPurpose::ChangePw => "الباسورد الحالي",
                            PwPurpose::ViewLog => "الباسورد عشان تشوف السجل",
                        };
                        ui.label(RichText::new(ar(title)).font(bold(15.0)).color(TEXT));
                        if folder_pw {
                            ui.add_space(4.0);
                            ui.label(RichText::new(ar("الفولدر ده ليه باسورد خاص، أو استخدم باسورد Safe الأساسي")).font(reg(11.0)).color(DIM));
                        }
                        ui.add_space(10.0);

                        let lock_rem = auth::lockout_remaining(&self.auth);
                        if lock_rem > 0 {
                            ui.label(RichText::new(format!("{} {}", ar("مقفول مؤقتًا. استنى"), ar(&format!("{} ثانية", lock_rem)))).font(reg(12.5)).color(RED));
                            ui.add_space(8.0);
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                            return;
                        }

                        let mut dx = 0.0f32;
                        if let Some(until) = shake_until {
                            let rem = until.saturating_duration_since(Instant::now()).as_secs_f32();
                            if rem > 0.0 {
                                dx = (rem * 40.0).sin() * 6.0 * rem / 0.4;
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(dx.max(0.0));
                            let te = egui::TextEdit::singleline(input).password(true).desired_width(260.0).font(reg(14.0));
                            let r = ui.add(te);
                            r.request_focus();
                        });
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(error.clone()).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button(RichText::new(ar("تأكيد")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter {
                                submit_pw = true;
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.link(RichText::new(ar("نسيت الباسورد؟")).font(reg(11.0)).color(VIOLET)).clicked() {
                                    self.dialog = Some(Dialog::Recovery { code: String::new(), pw1: String::new(), pw2: String::new(), error: String::new() });
                                }
                            });
                        });
                    }
                    Dialog::Recovery { code, pw1, pw2, error } => {
                        ui.label(RichText::new(ar("استرجاع الباسورد")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("اكتب كود الاسترجاع اللي حفظته وباسورد جديد")).font(reg(12.0)).color(DIM));
                        ui.add_space(10.0);
                        let rem = auth::recovery_lockout_remaining(&self.auth);
                        if rem > 0 {
                            ui.label(RichText::new(format!("{} {} {}", ar("مقفول مؤقتًا. استنى"), rem, ar("ثانية"))).font(reg(12.5)).color(RED));
                            ui.add_space(8.0);
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                            return;
                        }
                        ui.add(egui::TextEdit::singleline(code).desired_width(280.0).hint_text("RK-XXXX-XXXX-XXXX-XXXX").font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(280.0).hint_text(ar("الباسورد الجديد")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(280.0).hint_text(ar("تأكيد الباسورد الجديد")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("إعادة تعيين")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter(ui) {
                                let (c, p1, p2) = (code.clone(), pw1.clone(), pw2.clone());
                                if p1.len() < 4 {
                                    *error = "الباسورد لازم يكون 4 على الأقل".into();
                                } else if p1 != p2 {
                                    *error = "الباسوردين مش متطابقين".into();
                                } else {
                                    match self.recovery_reset(&c, &p1) {
                                        Ok(new_code) => {
                                            self.toast(&ar("الباسورد اتغير"), GREEN);
                                            next_dialog = Some(Dialog::NewCode { code: new_code });
                                            close = true;
                                        }
                                        Err(e) => *error = e,
                                    }
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::ChangePw { old, pw1, pw2, error } => {
                        ui.label(RichText::new(ar("تغيير الباسورد")).font(bold(15.0)).color(TEXT));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(old).password(true).desired_width(260.0).hint_text(ar("الباسورد الحالي")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(260.0).hint_text(ar("الجديد")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(260.0).hint_text(ar("تأكيد الجديد")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("تغيير")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter(ui) {
                                let (o, p1, p2) = (old.clone(), pw1.clone(), pw2.clone());
                                match auth::check(&mut self.auth, &o) {
                                    auth::Check::Ok => {
                                        let _ = self.ensure_vault(&o);
                                        if p1.len() < 4 {
                                            *error = "الباسورد لازم يكون 4 على الأقل".into();
                                        } else if p1 != p2 {
                                            *error = "الباسوردين مش متطابقين".into();
                                        } else {
                                            auth::change_password(&mut self.auth, &p1);
                                            auth::save(&self.auth);
                                            self.rewrap_vault(&p1);
                                            model::log_event("CHANGEPW", "اتغير الباسورد");
                                            self.toast(&ar("الباسورد اتغير"), GREEN);
                                            close = true;
                                        }
                                    }
                                    auth::Check::Wrong { .. } => *error = "الباسورد الحالي غلط".into(),
                                    auth::Check::Locked { seconds } => *error = format!("مقفول مؤقتًا {} ثانية", seconds),
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::AddFolder { input, error } => {
                        ui.label(RichText::new(ar("إضافة فولدر")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("الصق مسار الفولدر أو اختاره")).font(reg(12.0)).color(DIM));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(input).desired_width(300.0).hint_text("C:\\Users\\...").font(reg(13.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button(RichText::new(ar("إضافة")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter {
                                let s = input.clone();
                                match model::add_folder(&mut self.state, &s) {
                                    Ok(_) => {
                                        self.save();
                                        self.toast(&format!("{} {}", ar("اتضاف:"), model::normalize_path(&s)), GREEN);
                                        close = true;
                                    }
                                    Err(e) => {
                                        *error = match e.as_str() {
                                            "duplicate" => "الفولدر ده موجود أصلاً".into(),
                                            "missing" => "المسار ده مش موجود أو مش فولدر".into(),
                                            _ => "مسار غلط".into(),
                                        };
                                    }
                                }
                            }
                            if ui.button(RichText::new(ar("استعراض"))).clicked() {
                                if let Some(folder) = crate::win::pick_folder() {
                                    *input = folder;
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::Log => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("سجل المحاولات والأحداث")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let log = model::read_log();
                        egui::ScrollArea::vertical().id_salt("log").max_height(280.0).stick_to_bottom(true).show(ui, |ui| {
                            if log.trim().is_empty() {
                                ui.label(RichText::new(ar("السجل فاضي")).font(reg(12.0)).color(DIM));
                            } else {
                                for line in log.lines().rev().take(200) {
                                    let col = if line.contains("FAIL") || line.contains("LOCKOUT") {
                                        RED
                                    } else if line.contains("LOCK") {
                                        GREEN
                                    } else {
                                        DIM
                                    };
                                    ui.label(RichText::new(crate::i18n::ar_ltr(line)).font(reg(11.5)).color(col));
                                }
                            }
                        });
                    }
                    Dialog::Attempts => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("محاولات فتح الفولدرات المقفولة")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(ar("بيتسجل هنا كل مرة حد يحاول يفتح فولدر مقفول (محتاج تتبع المحاولات مفعّل)")).font(reg(11.0)).color(DIM));
                        ui.add_space(8.0);
                        let lines = model::read_attempts();
                        egui::ScrollArea::vertical().id_salt("attempts").max_height(260.0).stick_to_bottom(true).show(ui, |ui| {
                            if lines.is_empty() {
                                ui.label(RichText::new(ar("مفيش محاولات")).font(reg(12.0)).color(DIM));
                            } else {
                                for l in lines.iter().rev().take(200) {
                                    ui.label(
                                        RichText::new(crate::i18n::ar_ltr(l))
                                            .font(reg(11.0))
                                            .color(RED.gamma_multiply(0.9)),
                                    );
                                }
                            }
                        });
                        ui.add_space(8.0);
                        if ui.button(RichText::new(ar("امسح السجل")).font(reg(12.0))).clicked() {
                            let _ = std::fs::remove_file(model::attempts_path());
                            self.attempts.clear();
                            self.attempts_seen = 0;
                        }
                    }
                    Dialog::FolderPw { idx, pw1, pw2, master, error } => {
                        let i = *idx;
                        let has = self.state.folders.get(i).map(|f| f.has_own_pw).unwrap_or(false);
                        ui.label(RichText::new(ar("باسورد خاص للفولدر")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("باسورد Safe الأساسي بيفتح أي فولدر. الباسورد الخاص بيقفل فولدر لوحده.")).font(reg(11.0)).color(DIM));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(260.0).hint_text(ar("الباسورد الخاص")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(260.0).hint_text(ar("تأكيد الباسورد الخاص")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("حفظ")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter(ui) {
                                let (m, p1, p2) = (master.clone(), pw1.clone(), pw2.clone());
                                if p1.len() < 4 {
                                    *error = "الباسورد لازم يكون 4 على الأقل".into();
                                } else if p1 != p2 {
                                    *error = "الباسوردين مش متطابقين".into();
                                } else {
                                    match self.set_folder_pw(i, &p1, &m) {
                                        Ok(()) => {
                                            self.toast(&ar("اتعمل باسورد خاص للفولدر"), GREEN);
                                            close = true;
                                        }
                                        Err(e) => *error = e,
                                    }
                                }
                            }
                            if has && ui.button(RichText::new(ar("شيل الباسورد")).font(reg(12.0)).color(RED)).clicked() {
                                self.clear_folder_pw(i);
                                self.toast(&ar("اتشال الباسورد الخاص"), AMBER);
                                close = true;
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::Export { master, plain, confirm, error, done } => {
                        ui.label(RichText::new(ar("تصدير باسوردات الفولدرات")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("بيتصدّر باسوردات الفولدرات اللي ليها باسورد خاص بس. الباسورد الأساسي مش بيتصدّر.")).font(reg(11.0)).color(DIM));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        ui.add_space(8.0);
                        ui.radio_value(plain, false, RichText::new(ar("ملف مشفر (الافتراضي)")).font(reg(13.0)).color(TEXT));
                        ui.radio_value(plain, true, RichText::new(ar("ملف نص مقروء")).font(reg(13.0)).color(AMBER));
                        if *plain {
                            ui.add_space(4.0);
                            ui.label(RichText::new(ar("تحذير: الملف النصي أي حد يلاقيه هيقرا كل الباسوردات. متحطوش على الجهاز.")).font(reg(11.0)).color(RED));
                            ui.checkbox(confirm, RichText::new(ar("فاهم، عايز ملف مقروء")).font(reg(12.0)).color(AMBER));
                        }
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        if let Some(d) = done {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar("اتحفظ في:")).font(reg(11.0)).color(GREEN));
                            ui.label(RichText::new(d.clone()).font(reg(11.0)).color(DIM));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            let ready = !*plain || *confirm;
                            if ui.add_enabled(ready, egui::Button::new(RichText::new(ar("تصدير")).font(bold(13.0)).color(Color32::BLACK))).clicked() {
                                let m = master.clone();
                                match self.write_export(&m, *plain) {
                                    Ok((n, path)) => {
                                        *done = Some(format!("{} {}", path, ar(&format!("({} فولدر)", n))));
                                        self.toast(&ar("التصدير خلص"), GREEN);
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::RevealPw { idx, master, error } => {
                        let i = *idx;
                        let name = self
                            .state
                            .folders
                            .get(i)
                            .map(|f| f.real_path().to_string())
                            .unwrap_or_default();
                        ui.label(RichText::new(ar("اعرض باسورد الفولدر")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(&name).font(reg(11.5)).color(DIM));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("اكتب الباسورد الأساسي، والباسورد هيظهر على كارت الفولدر لثواني وبعدها يختفي.")).font(reg(11.0)).color(DIM));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("اعرض")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter(ui) {
                                let m = master.clone();
                                match self.reveal_folder_pw(i, &m) {
                                    Ok(()) => close = true,
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::NewCode { code } => {
                        ui.label(RichText::new(ar("كود الاسترجاع الجديد")).font(bold(15.0)).color(AMBER));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("الكود القديم اتلغى. احفظ الكود ده في مكان آمن بره الجهاز — مش هيظهر تاني.")).font(reg(11.5)).color(DIM));
                        ui.add_space(10.0);
                        egui::Frame::default()
                            .fill(CARD)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(egui::Margin::same(14))
                            .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.5)))
                            .show(ui, |ui| {
                                ui.label(RichText::new(code.as_str()).font(bold(19.0)).color(AMBER));
                            });
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("حفظته")).font(bold(13.0)).color(Color32::BLACK)).fill(GREEN))
                                .clicked()
                                || enter(ui)
                            {
                                close = true;
                            }
                            // note 5: copy the new code instead of retyping it
                            if ui
                                .add(egui::Button::new(RichText::new(ar("انسخ")).font(reg(12.0)).color(AMBER)).frame(false))
                                .clicked()
                            {
                                ui.ctx().copy_text(code.clone());
                                self.toast(&ar("الكود اتنسخ"), GREEN);
                            }
                        });
                    }
                    Dialog::PreLock { hits, ops, audit, dont_ask } => {
                        ui.label(RichText::new(ar("فيه ملفات مفتوحة جوه الفولدر")).font(bold(15.0)).color(AMBER));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("القفل بيمنع الفتح الجديد، لكن البرامج اللي فاتحة الملفات دي هتفضل تقدر تكتب فيها. اقفلهم الأول لو ينفع.")).font(reg(11.5)).color(DIM));
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical().id_salt("prelock").max_height(140.0).show(ui, |ui| {
                            for (file, proc) in hits.iter().take(12) {
                                let name = std::path::Path::new(file)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| file.clone());
                                let line = if proc.is_empty() { name } else { format!("{}  ({})", name, proc) };
                                ui.label(RichText::new(line).font(reg(12.0)).color(TEXT));
                            }
                        });
                        ui.add_space(8.0);
                        ui.checkbox(dont_ask, RichText::new(ar("متسألنيش تاني")).font(reg(12.0)).color(DIM));
                        ui.add_space(10.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("اقفل برضه")).font(bold(13.0)).color(Color32::BLACK)).clicked() || enter(ui) {
                                if *dont_ask {
                                    self.state.prelock_ask = false;
                                    self.save();
                                }
                                let o = std::mem::take(ops);
                                let a = *audit;
                                self.run_ops_with(o, a);
                                close = true;
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::GroupNew { name, color, error } => {
                        ui.label(RichText::new(ar("جروب جديد")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar("الفولدرات اللي في الجروب بتتقفل وتتفتح مع بعض")).font(reg(11.0)).color(DIM));
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(name).desired_width(260.0).hint_text(ar("اسم الجروب")).font(reg(14.0)));
                        ui.add_space(8.0);
                        ui.label(RichText::new(ar("اللون")).font(reg(11.5)).color(DIM));
                        ui.add_space(4.0);
                        rtl_row(ui, 26.0, |ui| {
                            for t in crate::theme::THEMES.iter().rev() {
                                let sel = color == t.key;
                                let b = egui::Button::new(
                                    RichText::new(ar(t.label))
                                        .font(bold(11.0))
                                        .color(if sel { Color32::BLACK } else { t.a }),
                                )
                                .fill(if sel { t.a } else { CARD })
                                .min_size(Vec2::new(56.0, 24.0));
                                if ui.add(b).clicked() {
                                    *color = t.key.to_string();
                                }
                            }
                        });
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui
                                .add(egui::Button::new(RichText::new(ar("إنشاء")).font(bold(13.0)).color(Color32::BLACK)).fill(CYAN))
                                .clicked()
                                || enter
                            {
                                let (n, c) = (name.clone(), color.clone());
                                match crate::model::add_group(&mut self.state, &n, &c) {
                                    Ok(_) => {
                                        self.save();
                                        self.toast(&format!("{} {}", ar("اتعمل جروب:"), ar(n.trim())), GREEN);
                                        close = true;
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::Stats => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("إحصائيات")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        self.refresh_stats();
                        let snap = self.stats.clone().unwrap_or_default();
                        egui::Grid::new("stats_grid").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
                            tile(ui, &ar("فولدرات"), &format!("{}", snap.total), TEXT);
                            tile(ui, &ar("مقفول"), &format!("{}", snap.locked), GREEN);
                            ui.end_row();
                            tile(ui, &ar("محاولات"), &format!("{}", snap.attempts), RED);
                            tile(ui, &ar("متوسط القفل"), &human_ms(snap.avg_ms), self.th.a);
                            ui.end_row();
                            tile(ui, &ar("الرام"), &human_bytes(snap.ram), VIOLET);
                            tile(ui, &ar("معالج"), &human_ms(snap.cpu_ms), AMBER);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        // note 15: real charts, drawn with the painter (no extra dependency)
                        let (chart_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 104.0), Sense::hover());
                        {
                            let p = ui.painter();
                            let center = Pos2::new(chart_rect.right() - 54.0, chart_rect.center().y);
                            let r = 36.0;
                            let total = (snap.locked + snap.unlocked).max(1) as f32;
                            let frac = snap.locked as f32 / total;
                            p.circle_stroke(center, r, Stroke::new(9.0, DIM.gamma_multiply(0.22)));
                            let steps = 60;
                            let mut last: Option<Pos2> = None;
                            for i in 0..=steps {
                                let a = -std::f32::consts::FRAC_PI_2
                                    + frac * std::f32::consts::TAU * (i as f32 / steps as f32);
                                let pt = center + Vec2::new(a.cos(), a.sin()) * r;
                                if let Some(prev) = last {
                                    p.line_segment([prev, pt], Stroke::new(9.0, GREEN));
                                }
                                last = Some(pt);
                            }
                            p.text(center, Align2::CENTER_CENTER, format!("{}", snap.locked), bold(17.0), TEXT);
                            p.text(center + Vec2::new(0.0, 17.0), Align2::CENTER_CENTER, ar("مقفول"), reg(9.0), DIM);

                            let bars_w = (chart_rect.width() - 130.0).max(120.0);
                            let max = snap.attempts_by_day.iter().map(|(_, c)| *c).max().unwrap_or(0).max(1) as f32;
                            let n = snap.attempts_by_day.len().max(1) as f32;
                            let bw = (bars_w / n) * 0.5;
                            let base = chart_rect.bottom() - 16.0;
                            for (i, (label, count)) in snap.attempts_by_day.iter().enumerate() {
                                let x = chart_rect.left() + 8.0 + (i as f32 + 0.5) * (bars_w / n);
                                let h = (*count as f32 / max) * 52.0;
                                p.rect_filled(
                                    egui::Rect::from_min_max(
                                        Pos2::new(x - bw / 2.0, base - h.max(1.5)),
                                        Pos2::new(x + bw / 2.0, base),
                                    ),
                                    CornerRadius::same(3),
                                    RED.gamma_multiply(if *count > 0 { 0.8 } else { 0.25 }),
                                );
                                if *count > 0 {
                                    p.text(Pos2::new(x, base - h - 8.0), Align2::CENTER_CENTER, format!("{}", count), reg(9.0), TEXT);
                                }
                                p.text(Pos2::new(x, base + 9.0), Align2::CENTER_CENTER, label.clone(), reg(8.5), DIM);
                            }
                            p.text(
                                Pos2::new(chart_rect.left() + 8.0, chart_rect.top() + 8.0),
                                Align2::LEFT_TOP,
                                ar("محاولات آخر 7 أيام"),
                                reg(9.5),
                                DIM,
                            );
                        }
                        ui.add_space(6.0);
                        egui::Grid::new("stats_grid2").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
                            tile(ui, &ar("باسورد خاص"), &format!("{}", snap.own_pw), AMBER);
                            tile(ui, &ar("جروبات"), &format!("{}", snap.groups), VIOLET);
                            ui.end_row();
                            tile(ui, &ar("حجم البيانات"), &human_bytes(snap.data_bytes), self.th.a);
                            tile(ui, &ar("شغال من"), &human_uptime(snap.uptime_secs), GREEN);
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        rtl_row(ui, 20.0, |ui| {
                            let last_lock = if snap.last_lock.is_empty() { "-".to_string() } else { snap.last_lock.clone() };
                            let last_unlock = if snap.last_unlock.is_empty() { "-".to_string() } else { snap.last_unlock.clone() };
                            ui.label(
                                RichText::new(format!("{} {}  ·  {} {}", ar("آخر قفل:"), last_lock, ar("آخر فتح:"), last_unlock))
                                    .font(reg(11.0))
                                    .color(DIM),
                            );
                        });
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().id_salt("stats").max_height(150.0).show(ui, |ui| {
                            for (p, locked) in snap.rows.iter() {
                                rtl_row(ui, 18.0, |ui| {
                                    let (t, c) = if *locked { (ar("مقفول"), GREEN) } else { (ar("مفتوح"), DIM) };
                                    ui.label(RichText::new(t).font(bold(10.0)).color(c));
                                    ui.add(egui::Label::new(RichText::new(p).font(reg(10.5)).color(DIM)).truncate());
                                });
                            }
                        });
                    }
                    Dialog::Health => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("فحص الصحة")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                                if ui.button(RichText::new(ar("افحص تاني")).font(reg(11.0))).clicked() {
                                    self.health_rows.clear();
                                    self.start_health_check();
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("بيتأكد إن كل فولدر مقفول فعلاً: الصلاحيات + الإخفاء + الأيقونة + الاسم"))
                                .font(reg(10.5))
                                .color(DIM),
                        );
                        ui.add_space(8.0);
                        if self.health_running {
                            ui.label(RichText::new(ar("بيفحص...")).font(reg(12.0)).color(self.th.a));
                        }
                        let rows = self.health_rows.clone();
                        if rows.is_empty() && !self.health_running {
                            ui.label(RichText::new(ar("اضغط افحص تاني")).font(reg(12.0)).color(DIM));
                        }
                        let mut bad = 0;
                        egui::ScrollArea::vertical().id_salt("health").max_height(200.0).show(ui, |ui| {
                            for (path, ok, problems) in rows.iter() {
                                if !ok {
                                    bad += 1;
                                }
                                rtl_row(ui, 22.0, |ui| {
                                    let (t, c) = if *ok { (ar("سليم"), GREEN) } else { (ar("محتاج إصلاح"), AMBER) };
                                    egui::Frame::default()
                                        .fill(c.gamma_multiply(0.12))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(egui::Margin::symmetric(8, 2))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(t).font(bold(10.0)).color(c));
                                        });
                                    if !problems.is_empty() {
                                        ui.label(RichText::new(ar(problems)).font(reg(10.0)).color(AMBER.gamma_multiply(0.8)));
                                    }
                                    ui.add(egui::Label::new(RichText::new(path).font(reg(10.5)).color(DIM)).truncate());
                                });
                            }
                        });
                        ui.add_space(8.0);
                        rtl_row(ui, 30.0, |ui| {
                            let b = egui::Button::new(RichText::new(ar("اقفل اللي محتاج إصلاح")).font(bold(12.0)).color(Color32::BLACK)).fill(AMBER);
                            if ui.add_enabled(bad > 0, b).clicked() {
                                self.repair_flagged();
                                close = true;
                            }
                            ui.label(RichText::new(ar("الإصلاح بيقفل بس — مش بيفتح حاجة")).font(reg(10.0)).color(DIM));
                        });
                    }
                    Dialog::Backup { master, error, done } => {
                        ui.label(RichText::new(ar("نسخة احتياطية مشفرة")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("ملف واحد فيه كل حاجة: الفولدرات + الباسوردات المشفرة + نسخ الصلاحيات والأيقونات."))
                                .font(reg(11.0))
                                .color(DIM),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("الملف بيتقفل بالباسورد الأساسي — يعني قوته قد قوة الباسورد بالظبط."))
                                .font(reg(10.5))
                                .color(AMBER),
                        );
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        if let Some(d) = done {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar("اتحفظ في:")).font(reg(11.0)).color(GREEN));
                            ui.label(RichText::new(d.clone()).font(reg(10.5)).color(DIM));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("اعمل النسخة")).font(bold(13.0)).color(Color32::BLACK)).fill(CYAN))
                                .clicked()
                            {
                                let m = master.clone();
                                match self.write_backup(&m) {
                                    Ok((n, path)) => {
                                        *done = Some(format!("{}  ({})", path, ar(&format!("{} ملف", n))));
                                        self.toast(&ar("النسخة الاحتياطية اتعملت"), GREEN);
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::Restore { path, master, error, confirm } => {
                        ui.label(RichText::new(ar("استرجاع من نسخة")).font(bold(15.0)).color(AMBER));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("هياخد نسخة من SafeData الحالي الأول (SafeData.bak-وقت)، وبعدها يحط بيانات النسخة."))
                                .font(reg(10.5))
                                .color(DIM),
                        );
                        ui.label(
                            RichText::new(ar("الفولدرات المقفولة دلوقتي هتفضل مقفولة — الاسترجاع مش بيفك قفل حاجة."))
                                .font(reg(10.5))
                                .color(AMBER),
                        );
                        ui.add_space(10.0);
                        rtl_row(ui, 30.0, |ui| {
                            if ui.button(RichText::new(ar("اختار ملف")).font(reg(11.5))).clicked() {
                                if let Some(f) = crate::win::pick_open_file("Safe backup|*.safebak") {
                                    *path = f;
                                }
                            }
                            ui.add(egui::TextEdit::singleline(path).desired_width(240.0).hint_text("Safe-backup-....safebak").font(reg(11.5)));
                        });
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد الملف (وقت ما اتعمل)")).font(reg(14.0)));
                        ui.add_space(8.0);
                        ui.checkbox(confirm, RichText::new(ar("فاهم إن ده بيستبدل الإعدادات الحالية")).font(reg(12.0)).color(AMBER));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            let ready = *confirm && !path.trim().is_empty() && !master.is_empty();
                            if ui
                                .add_enabled(ready, egui::Button::new(RichText::new(ar("استرجع")).font(bold(13.0)).color(Color32::BLACK)).fill(AMBER))
                                .clicked()
                            {
                                let text = match std::fs::read_to_string(path.trim()) {
                                    Ok(t) => t,
                                    Err(e) => {
                                        *error = format!("مش قادر أقرا الملف: {}", e);
                                        return;
                                    }
                                };
                                let m = master.clone();
                                match self.restore_backup(&text, &m) {
                                    Ok((n, bak)) => {
                                        self.toast(&format!("{} {}", ar("اتسترجع:"), ar(&format!("{} ملف", n))), GREEN);
                                        self.toast(&format!("{} {}", ar("نسخة الحالي في:"), bak), DIM);
                                        close = true;
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء"))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::LockPw { idxs, custom, pw1, pw2, master, error } => {
                        let n = idxs.len();
                        ui.label(RichText::new(ar("باسورد الفولدر")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        let sub = if n > 1 {
                            format!("{} {}", ar("هتقفل"), ar(&format!("{} فولدر", n)))
                        } else {
                            ar("هتقفل الفولدر ده")
                        };
                        ui.label(
                            RichText::new(format!("{} — {}", sub, ar("بالباسورد الرئيسي ولا بباسورد مخصص؟")))
                                .font(reg(11.5))
                                .color(DIM),
                        );
                        ui.add_space(10.0);
                        ui.radio_value(custom, false, RichText::new(ar("الباسورد الرئيسي")).font(reg(13.0)).color(TEXT));
                        ui.radio_value(custom, true, RichText::new(ar("باسورد مخصص للفولدر")).font(reg(13.0)).color(TEXT));
                        if *custom {
                            ui.add_space(8.0);
                            ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(260.0).hint_text(ar("الباسورد المخصص")).font(reg(14.0)));
                            ui.add_space(6.0);
                            ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(260.0).hint_text(ar("تأكيد الباسورد المخصص")).font(reg(14.0)));
                            ui.add_space(6.0);
                            ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي (للتصريح)")).font(reg(14.0)));
                        }
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("اقفل")).font(bold(13.0)).color(Color32::BLACK)).fill(RED.gamma_multiply(0.85)))
                                .clicked()
                                || enter(ui)
                            {
                                let ids = idxs.clone();
                                if *custom {
                                    let (p1, p2, m) = (pw1.clone(), pw2.clone(), master.clone());
                                    if p1.len() < 4 {
                                        *error = "الباسورد لازم يكون 4 على الأقل".into();
                                    } else if p1 != p2 {
                                        *error = "الباسوردين مش متطابقين".into();
                                    } else {
                                        let mut fail: Option<String> = None;
                                        for i in &ids {
                                            if let Err(e) = self.set_folder_pw(*i, &p1, &m) {
                                                fail = Some(e);
                                                break;
                                            }
                                        }
                                        match fail {
                                            Some(e) => *error = e,
                                            None => {
                                                self.run_lock_ops(&ids);
                                                close = true;
                                            }
                                        }
                                    }
                                } else {
                                    self.run_lock_ops(&ids);
                                    close = true;
                                }
                            }
                            if ui.button(RichText::new(ar("إلغاء")).font(reg(12.0))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::AllPw { master, error, items } => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("كل الباسوردات")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("باسوردات الفولدرات والجروبات، مقفولة بالباسورد الأساسي."))
                                .font(reg(11.0))
                                .color(DIM),
                        );
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(10.0);
                        rtl_row(ui, 32.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("اعرض الكل")).font(bold(12.5)).color(Color32::BLACK)).fill(AMBER))
                                .clicked()
                                || enter(ui)
                            {
                                let m = master.clone();
                                match self.all_passwords(&m) {
                                    Ok(v) => {
                                        *items = v;
                                        *error = String::new();
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                        });
                        if !items.is_empty() {
                            ui.add_space(10.0);
                            let rows = items.clone();
                            egui::ScrollArea::vertical().id_salt("allpw").max_height(220.0).show(ui, |ui| {
                                for (kind, name, pw) in rows.iter() {
                                    rtl_row(ui, 26.0, |ui| {
                                        if ui
                                            .add(egui::Button::new(RichText::new(ar("انسخ")).font(reg(10.5)).color(self.th.a)).frame(false))
                                            .clicked()
                                        {
                                            ui.ctx().copy_text(pw.clone());
                                        }
                                        ui.label(RichText::new(pw).font(bold(12.0)).color(AMBER));
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{}  {}",
                                                    if kind == "group" { "◆" } else { "▸" },
                                                    name
                                                ))
                                                .font(reg(10.5))
                                                .color(DIM),
                                            )
                                            .truncate(),
                                        );
                                    });
                                }
                            });
                        }
                    }
                    Dialog::GroupPw { gid, pw1, pw2, master, error } => {
                        let name = crate::model::group_name(&self.state, gid);
                        let has = self
                            .state
                            .groups
                            .iter()
                            .find(|g| &g.id == gid)
                            .map(|g| g.has_pw)
                            .unwrap_or(false);
                        ui.label(RichText::new(ar("باسورد الجروب")).font(bold(15.0)).color(TEXT));
                        ui.add_space(4.0);
                        ui.label(RichText::new(ar(&name)).font(reg(12.0)).color(self.th.a));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("كل فولدرات الجروب بتتفتح بالباسورد ده، والباسورد الأساسي بيفتحه برضه."))
                                .font(reg(11.0))
                                .color(DIM),
                        );
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(260.0).hint_text(ar("باسورد الجروب")).font(reg(14.0)));
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(260.0).hint_text(ar("تأكيد الباسورد")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("حفظ")).font(bold(13.0)).color(Color32::BLACK)).fill(self.th.a))
                                .clicked()
                                || enter(ui)
                            {
                                let (g, p1, p2, m) = (gid.clone(), pw1.clone(), pw2.clone(), master.clone());
                                if p1.len() < 4 {
                                    *error = "الباسورد لازم يكون 4 على الأقل".into();
                                } else if p1 != p2 {
                                    *error = "الباسوردين مش متطابقين".into();
                                } else {
                                    match self.set_group_pw(&g, &p1, &m) {
                                        Ok(()) => {
                                            self.toast(&ar("اتعمل باسورد للجروب"), GREEN);
                                            close = true;
                                        }
                                        Err(e) => *error = e,
                                    }
                                }
                            }
                            if has
                                && ui
                                    .button(RichText::new(ar("شيل الباسورد")).font(reg(12.0)).color(RED))
                                    .clicked()
                            {
                                let g = gid.clone();
                                self.clear_group_pw(&g);
                                self.toast(&ar("اتشال باسورد الجروب"), AMBER);
                                close = true;
                            }
                            if ui.button(RichText::new(ar("إلغاء")).font(reg(12.0))).clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::KeyFile { master, error, done } => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("ملف المفتاح")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(ar("ملف واحد يفتح كل حاجة، حتى لو الباسورد اتنسي. اكتب الباسورد الأساسي وأنا أعمله في فولدر SafeData."))
                                .font(reg(11.0))
                                .color(DIM),
                        );
                        ui.add_space(10.0);
                        ui.add(egui::TextEdit::singleline(master).password(true).desired_width(260.0).hint_text(ar("باسورد Safe الأساسي")).font(reg(14.0)));
                        if !error.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                        }
                        ui.add_space(10.0);
                        rtl_row(ui, 32.0, |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new(ar("اعمل الملف")).font(bold(12.5)).color(Color32::BLACK)).fill(AMBER))
                                .clicked()
                                || enter(ui)
                            {
                                let m = master.clone();
                                match self.export_key_file(&m) {
                                    Ok(p) => {
                                        *done = Some(p);
                                        *error = String::new();
                                        self.toast(&ar("اتعمل ملف المفتاح — احفظه في مكان آمن"), GREEN);
                                    }
                                    Err(e) => *error = e,
                                }
                            }
                            if ui.button(RichText::new(ar("إغلاق")).font(reg(12.0))).clicked() {
                                close = true;
                            }
                        });
                        if let Some(p) = done {
                            ui.add_space(10.0);
                            egui::Frame::default()
                                .fill(CARD)
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.add(egui::Label::new(RichText::new(p.as_str()).font(reg(11.5)).color(TEXT)).truncate());
                                    ui.add_space(4.0);
                                    rtl_row(ui, 24.0, |ui| {
                                        if ui.button(RichText::new(ar("انسخ المسار")).font(reg(11.0))).clicked() {
                                            ui.ctx().copy_text(p.clone());
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(ar("حطه على فلاشة أو في مكان آمن. اللي معاه الملف ده بيفتح كل حاجة."))
                                    .font(reg(10.5))
                                    .color(AMBER),
                            );
                        }
                    }
                    Dialog::KeyImport { path, pw1, pw2, error, opened } => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("افتح بملف مفتاح")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        if !*opened {
                            ui.label(
                                RichText::new(ar("حط مسار ملف المفتاح، أو اسحب الملف نفسه وارميه على البرنامج."))
                                    .font(reg(11.0))
                                    .color(DIM),
                            );
                            ui.add_space(10.0);
                            ui.add(
                                egui::TextEdit::singleline(path)
                                    .desired_width(300.0)
                                    .hint_text(ar("مثال: D:\\safe-key.txt"))
                                    .font(reg(12.5)),
                            );
                            if !error.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                            }
                            ui.add_space(10.0);
                            rtl_row(ui, 32.0, |ui| {
                                if ui
                                    .add(egui::Button::new(RichText::new(ar("افتح كل حاجة")).font(bold(12.5)).color(Color32::BLACK)).fill(AMBER))
                                    .clicked()
                                    || enter(ui)
                                {
                                    let p = path.clone();
                                    match self.import_key_file(&p) {
                                        Ok(()) => {
                                            *opened = true;
                                            *error = String::new();
                                            self.toast(&ar("اتفتح كل حاجة بملف المفتاح"), GREEN);
                                        }
                                        Err(e) => *error = e,
                                    }
                                }
                                if ui.button(RichText::new(ar("إلغاء")).font(reg(12.0))).clicked() {
                                    close = true;
                                }
                            });
                        } else {
                            ui.label(RichText::new(ar("اتفتح كل حاجة ✓ — تحب تحط باسورد جديد دلوقتي؟")).font(reg(12.0)).color(GREEN));
                            ui.add_space(8.0);
                            ui.add(egui::TextEdit::singleline(pw1).password(true).desired_width(260.0).hint_text(ar("الباسورد الجديد")).font(reg(14.0)));
                            ui.add_space(6.0);
                            ui.add(egui::TextEdit::singleline(pw2).password(true).desired_width(260.0).hint_text(ar("تأكيد الباسورد")).font(reg(14.0)));
                            if !error.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new(ar(error)).font(reg(12.0)).color(RED));
                            }
                            ui.add_space(10.0);
                            rtl_row(ui, 32.0, |ui| {
                                if ui
                                    .add(egui::Button::new(RichText::new(ar("غيّر الباسورد")).font(bold(12.5)).color(Color32::BLACK)).fill(self.th.a))
                                    .clicked()
                                    || enter(ui)
                                {
                                    let (p1, p2) = (pw1.clone(), pw2.clone());
                                    if p1.len() < 4 {
                                        *error = "الباسورد لازم يكون 4 على الأقل".into();
                                    } else if p1 != p2 {
                                        *error = "الباسوردين مش متطابقين".into();
                                    } else {
                                        match self.set_master_password_open(&p1) {
                                            Ok(()) => {
                                                self.toast(&ar("اتغير الباسورد"), GREEN);
                                                close = true;
                                            }
                                            Err(e) => *error = e,
                                        }
                                    }
                                }
                                if ui.button(RichText::new(ar("بعدين")).font(reg(12.0))).clicked() {
                                    close = true;
                                }
                            });
                        }
                    }
                    Dialog::Contact => {
                        ui.label(RichText::new("Ahmed Roza").font(bold(19.0)).color(TEXT));
                        ui.add_space(2.0);
                        ui.label(RichText::new(ar("صاحب Safe")).font(reg(11.5)).color(DIM));
                        ui.add_space(12.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Instagram  @ahmed_roza_").font(bold(13.0)).color(Color32::BLACK))
                                    .fill(self.th.a)
                                    .min_size(Vec2::new(230.0, 34.0)),
                            )
                            .clicked()
                        {
                            crate::win::open_path("https://www.instagram.com/ahmed_roza_/");
                            self.toast(&ar("فتحت الإنستجرام"), CYAN);
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(ar("أي اقتراح أو رأي في التطبيق، ابعتلي على الإنستجرام."))
                                .font(reg(11.0))
                                .color(DIM),
                        );
                        ui.add_space(12.0);
                        rtl_row(ui, 34.0, |ui| {
                            if ui.button(RichText::new(ar("قفل")).font(reg(12.0))).clicked() || enter(ui) {
                                close = true;
                            }
                        });
                    }
                    Dialog::Settings => {
                        rtl_row(ui, 24.0, |ui| {
                            ui.label(RichText::new(ar("الإعدادات")).font(bold(15.0)).color(TEXT));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if ui.button(RichText::new("×").size(12.0).color(DIM)).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(10.0);
                        // The settings list is long now: keep it inside a scroll area so the
                        // dialog never runs off the bottom of the window.
                        egui::ScrollArea::vertical().id_salt("settings").max_height(470.0).show(ui, |ui| {
                        // v2.2 controls first: the new stuff should be the first thing he sees.
                        ui.label(RichText::new(ar("الواجهة والقفل")).font(bold(13.0)).color(self.th.a));
                        ui.add_space(4.0);
                        // ---- idle auto-lock (idea 4) ----
                        let mut al = self.state.autolock;
                        if ui.checkbox(&mut al, RichText::new(ar("قفل تلقائي لو الجهاز اتساب من غير لمس")).font(reg(13.0))).changed() {
                            self.state.autolock = al;
                            self.save();
                        }
                        ui.label(
                            RichText::new(ar("بيقفل كل الفولدرات لوحده لو ملمستش الكيبورد أو الماوس. ده قرار جديد في النسخة دي."))
                                .font(reg(10.0))
                                .color(DIM),
                        );
                        let mut mins = self.state.autolock_min;
                        egui::ComboBox::from_id_salt("autolock_min")
                            .selected_text(ar(&format!("{} دقيقة", mins)))
                            .show_ui(ui, |ui| {
                                for m in [1u32, 2, 5, 10] {
                                    ui.selectable_value(&mut mins, m, ar(&format!("{} دقيقة", m)));
                                }
                            });
                        if mins != self.state.autolock_min {
                            self.state.autolock_min = mins;
                            self.save();
                        }
                        ui.add_space(8.0);

                        // ---- accent theme (idea 5) ----
                        ui.label(RichText::new(ar("لون الواجهة")).font(reg(12.5)).color(TEXT));
                        ui.add_space(4.0);
                        rtl_row(ui, 26.0, |ui| {
                            for t in crate::theme::THEMES.iter().rev() {
                                let sel = self.state.theme == t.key;
                                let b = egui::Button::new(
                                    RichText::new(ar(t.label))
                                        .font(bold(11.0))
                                        .color(if sel { Color32::BLACK } else { t.a }),
                                )
                                .fill(if sel { t.a } else { CARD })
                                .min_size(Vec2::new(56.0, 24.0));
                                if ui.add(b).clicked() {
                                    self.set_theme(t.key, ui.ctx());
                                }
                            }
                        });
                        ui.add_space(8.0);

                        // ---- quick lock word (idea 6, option A) ----
                        ui.label(RichText::new(ar("كلمة القفل السريع")).font(reg(12.5)).color(TEXT));
                        ui.label(
                            RichText::new(ar("تكتبها في الشاشة الرئيسية وتدوس Enter فيقفل كل حاجة فورًا. من غير أي هوك على الكيبورد."))
                                .font(reg(10.0))
                                .color(DIM),
                        );
                        rtl_row(ui, 30.0, |ui| {
                            if ui.button(RichText::new(ar("حفظ")).font(reg(11.5))).clicked() {
                                let w = self.quick_set.clone();
                                match self.set_quick_word(&w) {
                                    Ok(()) => {
                                        self.quick_set.clear();
                                        self.toast(&ar("اتعملت كلمة القفل السريع"), GREEN);
                                    }
                                    Err(e) => self.toast(&ar(&e), RED),
                                }
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.quick_set)
                                    .password(true)
                                    .desired_width(150.0)
                                    .hint_text(ar("كلمة جديدة"))
                                    .font(reg(12.5)),
                            );
                            if !self.state.quick_hash.is_empty() {
                                if ui.button(RichText::new(ar("شيل الكلمة")).font(reg(11.0)).color(RED)).clicked() {
                                    self.clear_quick_word();
                                    self.toast(&ar("اتشالت كلمة القفل السريع"), AMBER);
                                }
                            }
                        });
                        ui.add_space(8.0);

                        // ---- encrypted backup (idea 3) ----
                        rtl_row(ui, 30.0, |ui| {
                            if ui.button(RichText::new(ar("استرجاع من نسخة")).font(reg(12.0))).clicked() {
                                self.dialog = Some(Dialog::Restore { path: String::new(), master: String::new(), error: String::new(), confirm: false });
                            }
                            if ui.button(RichText::new(ar("نسخة احتياطية مشفرة")).font(reg(12.0))).clicked() {
                                self.dialog = Some(Dialog::Backup { master: String::new(), error: String::new(), done: None });
                            }
                        });
                        ui.add_space(8.0);
                        ui.add_space(6.0);
                        ui.label(RichText::new(ar("التشغيل والحماية")).font(bold(13.0)).color(self.th.a));
                        ui.add_space(4.0);
                        // note 9: Explorer right-click entry, on by default
                        let mut ctxm = self.state.ctx_menu;
                        if ui
                            .checkbox(&mut ctxm, RichText::new(ar("أضف «فتح بـ Safe» لقائمة كليك يمين في المستكشف")).font(reg(13.0)))
                            .changed()
                        {
                            self.state.ctx_menu = ctxm;
                            if let Err(e) = crate::win::register_context_menu(ctxm) {
                                self.toast(&format!("{} {}", ar("مشكلة في قائمة كليك يمين:"), e), RED);
                            }
                            self.save();
                        }
                        let mut autostart = self.state.start_with_windows;
                        if ui.checkbox(&mut autostart, RichText::new(ar("يشتغل مع تشغيل ويندوز")).font(reg(13.0))).changed() {
                            self.state.start_with_windows = autostart;
                            if let Err(e) = set_autostart(autostart, self.state.start_minimized) {
                                self.toast(&format!("{} {}", ar("مشكلة في التشغيل التلقائي:"), e), RED);
                            }
                            self.save();
                        }
                        let mut minimized = self.state.start_minimized;
                        if ui.checkbox(&mut minimized, RichText::new(ar("يفتح مخفي جنب الساعة")).font(reg(13.0))).changed() {
                            self.state.start_minimized = minimized;
                            if self.state.start_with_windows {
                                let _ = set_autostart(true, minimized);
                            }
                            self.save();
                        }
                        ui.add_space(6.0);
                        let mut prelock = self.state.prelock_check;
                        if ui.checkbox(&mut prelock, RichText::new(ar("ينبهني لو فيه ملفات مفتوحة قبل القفل")).font(reg(13.0))).changed() {
                            self.state.prelock_check = prelock;
                            self.save();
                        }
                        let mut trayic = self.state.tray_state_icon;
                        if ui.checkbox(&mut trayic, RichText::new(ar("أيقونة جنب الساعة تتغير حسب الحالة")).font(reg(13.0))).changed() {
                            self.state.tray_state_icon = trayic;
                            self.save();
                        }
                        let mut audit_on = self.state.audit_alerts;
                        if ui.checkbox(&mut audit_on, RichText::new(ar("نبّهني لو حد حاول يفتح فولدر مقفول")).font(reg(13.0))).changed() {
                            self.state.audit_alerts = audit_on;
                            self.save();
                            let op = crate::protect::Op {
                                kind: if audit_on { OpKind::AuditOn } else { OpKind::AuditOff },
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
                            self.run_ops_with(vec![op], false);
                        }
                        ui.label(RichText::new(ar("التتبع بيحتاج صلاحيات أدمن وبيغير سياسة التتبع في ويندوز")).font(reg(10.5)).color(DIM));
                        ui.add_space(8.0);


                        // ---- note 6: the key file ----
                        ui.label(RichText::new(ar("ملف المفتاح")).font(bold(13.0)).color(self.th.a));
                        ui.label(
                            RichText::new(ar("ملف واحد يفتح كل حاجة من غير ما تفتكر الباسورد، وتقدر تغيّر الباسورد بيه."))
                                .font(reg(10.0))
                                .color(DIM),
                        );
                        rtl_row(ui, 30.0, |ui| {
                            if ui.button(RichText::new(ar("افتح بملف مفتاح")).font(reg(12.0))).clicked() {
                                self.dialog = Some(Dialog::KeyImport { path: String::new(), pw1: String::new(), pw2: String::new(), error: String::new(), opened: false });
                            }
                            if ui.button(RichText::new(ar("صدّر ملف مفتاح")).font(reg(12.0))).clicked() {
                                self.dialog = Some(Dialog::KeyFile { master: String::new(), error: String::new(), done: None });
                            }
                        });
                        if auth::has_key_file(&self.auth) {
                            ui.label(RichText::new(ar("فيه ملف مفتاح متسجل على الجهاز ده ✓")).font(reg(10.5)).color(GREEN));
                        }
                        ui.add_space(8.0);

                        // ---- note 23: he can turn the "master or custom?" question off ----
                        let mut ask = self.state.ask_before_lock;
                        if ui
                            .checkbox(&mut ask, RichText::new(ar("يسألني قبل القفل: الباسورد الرئيسي ولا مخصص؟")).font(reg(13.0)))
                            .changed()
                        {
                            self.state.ask_before_lock = ask;
                            self.save();
                        }
                        // ---- note 26: window size ----
                        rtl_row(ui, 26.0, |ui| {
                            if ui.button(RichText::new(ar("رجّع الحجم الافتراضي")).font(reg(11.0))).clicked() {
                                let _ = std::fs::remove_file(model::data_dir().join("window.txt"));
                                self.toast(&ar("هيفتح 600×820 المرة الجاية"), CYAN);
                            }
                            ui.label(RichText::new(ar("النافذة بتفتح على آخر حجم سيبته")).font(reg(11.0)).color(DIM));
                        });
                        ui.add_space(8.0);

                        if ui.button(RichText::new(ar("تصدير باسوردات الفولدرات")).font(reg(13.0))).clicked() {
                            self.dialog = Some(Dialog::Export { master: String::new(), plain: false, confirm: false, error: String::new(), done: None });
                        }
                        ui.add_space(4.0);
                        if ui.button(RichText::new(ar("تغيير الباسورد")).font(reg(13.0))).clicked() {
                            self.dialog = Some(Dialog::Password { purpose: PwPurpose::ChangePw, input: String::new(), error: String::new(), shake_until: None });
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(ar("هوت كي القفل السريع: Ctrl+Alt+S")).font(reg(11.5)).color(DIM));
                        ui.label(RichText::new(ar("الخروج من قائمة الأيقونة جنب الساعة (بيسأل باسورد)")).font(reg(11.5)).color(DIM));
                        ui.add_space(6.0);
                        ui.label(RichText::new(format!("Safe v{}", crate::VERSION)).font(reg(10.0)).color(DIM.gamma_multiply(0.7)));
                        });
                    }
                }
            });
        if let Some(nd) = next_dialog {
            self.dialog = Some(nd);
        } else if close {
            self.dialog = None;
        } else if self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
        if submit_pw {
            self.submit_password();
        }
    }

    pub fn draw_toasts(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.toasts.retain(|t| now.duration_since(t.born).as_secs_f32() < 4.0);
        let mut y = ctx.screen_rect().bottom() - 16.0;
        for t in self.toasts.iter() {
            let age = now.duration_since(t.born).as_secs_f32();
            let alpha = if age > 3.2 { 1.0 - (age - 3.2) / 0.8 } else { 1.0 };
            let slide = (1.0 - (age * 6.0).min(1.0)) * 30.0;
            egui::Area::new(egui::Id::new(("toast", t.born)))
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -(ctx.screen_rect().bottom() - y) + slide))
                .show(ctx, |ui| {
                    egui::Frame::default()
                        .fill(PANEL.gamma_multiply(alpha))
                        .corner_radius(CornerRadius::same(10))
                        .stroke(Stroke::new(1.0, t.color.gamma_multiply(alpha)))
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            // Already shaped by the caller: shaping twice reverses mixed text.
                            ui.label(RichText::new(t.text.clone()).font(reg(12.5)).color(t.color.gamma_multiply(alpha)));
                        });
                });
            y -= 44.0;
        }
    }
}
