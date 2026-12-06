// Safe - UI (egui). Dark AMOLED + neon, Arabic (reshaped) interface.
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, FontId, Layout, CornerRadius, Stroke};

use crate::auth::{self, AuthStore, Check};
use crate::i18n::ar;
use crate::model::{self, AppState};
use crate::protect::{self, JobResult, Op, OpKind};
use crate::theme::{self, Theme};
use crate::vault::{self, ExportItem};
use crate::win::{Shell, ShellEvent};

// ---------- theme ----------
pub const BG: Color32 = Color32::from_rgb(5, 6, 10);
pub const PANEL: Color32 = Color32::from_rgb(13, 16, 24);
pub const CARD: Color32 = Color32::from_rgb(17, 21, 32);
pub const CYAN: Color32 = Color32::from_rgb(34, 211, 238);
pub const VIOLET: Color32 = Color32::from_rgb(167, 139, 250);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const RED: Color32 = Color32::from_rgb(255, 77, 109);
pub const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const TEXT: Color32 = Color32::from_rgb(226, 232, 240);
pub const DIM: Color32 = Color32::from_rgb(120, 130, 150);

/// Fixed-height right-to-left row (plain `with_layout` eats the whole panel height).
pub fn rtl_row<R>(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    ui.allocate_ui_with_layout(
        egui::Vec2::new(ui.available_width(), height),
        Layout::right_to_left(Align::Center),
        add,
    )
}

/// Apply the accent parts of the style that live in the egui style (selection + hover stroke).
/// Called once at startup and again when the theme changes - not per frame.
pub fn apply_theme(ctx: &egui::Context, th: Theme) {
    let mut style = (*ctx.style()).clone();
    style.visuals.selection.bg_fill = th.b.gamma_multiply(0.4);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, th.a);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, th.a);
    ctx.set_style(style);
}

// ---------- one-instance plumbing for Explorer's "فتح بـ Safe" (note 9) ----------

/// Total bytes of a folder tree (stats screen, note 15). Bounded depth, best effort.
pub fn dir_size(dir: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() => total += dir_size(&p),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

fn unlock_request_path() -> std::path::PathBuf {
    crate::model::data_dir().join("unlock_request.txt")
}

fn instance_path() -> std::path::PathBuf {
    crate::model::data_dir().join("instance.txt")
}

/// Ask the running copy (or the next start) to open the password dialog for `path`.
pub fn queue_unlock_request(path: &str) {
    let body = format!("{}\n{}", path.trim(), chrono::Local::now().timestamp());
    let _ = std::fs::write(unlock_request_path(), body);
}

/// True when another Safe is alive: it refreshes instance.txt every few seconds.
pub fn another_instance_running() -> bool {
    std::fs::metadata(instance_path())
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().map(|e| e.as_secs() < 12).unwrap_or(false))
        .unwrap_or(false)
}

/// Recursive directory copy, used to keep a `SafeData.bak-<stamp>` before a restore.
pub fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let src = e.path();
        let dst = to.join(e.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

pub fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    // note 11: a slower, smoother default so hovers and menus glide instead of snapping.
    style.animation_time = 0.16;
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = Color32::from_rgb(8, 10, 16);
    style.visuals.widgets.inactive.bg_fill = CARD;
    style.visuals.widgets.inactive.weak_bg_fill = CARD;
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(24, 30, 45);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(24, 30, 45);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(30, 38, 56);
    style.visuals.selection.bg_fill = VIOLET.gamma_multiply(0.4);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, CYAN);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(10);
    ctx.set_style(style);

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "kufi".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/NotoKufiArabic-Reg.ttf")).into(),
    );
    fonts.font_data.insert(
        "kufi-bold".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/NotoKufiArabic-Bold.ttf")).into(),
    );
    fonts.font_data.insert(
        "tajawal".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/Tajawal-Regular.ttf")).into(),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "kufi".to_owned());
    // The emoji fonts must be in the bold chain too, or every emoji drawn with `bold()` shows
    // as a box (that is how the lock glyph turned into a question mark in the v2.2 review).
    fonts.families.insert(
        egui::FontFamily::Name("tajawal-bold".into()),
        vec![
            "kufi-bold".to_owned(),
            "kufi".to_owned(),
            "tajawal".to_owned(),
            "NotoEmoji-Regular".to_owned(),
            "emoji-icon-font".to_owned(),
        ],
    );
    ctx.set_fonts(fonts);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("tajawal-bold".into()))
}
pub fn reg(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Proportional)
}

// ---------- dialogs ----------

#[derive(Clone, Debug, PartialEq)]
pub enum PwPurpose {
    Unlock(usize),
    /// Unlock every folder in a group (v2.2, idea 1).
    UnlockGroup(String),
    Remove(usize),
    Exit,
    ChangePw,
    ViewLog,
}

pub enum Dialog {
    Password { purpose: PwPurpose, input: String, error: String, shake_until: Option<Instant> },
    Recovery { code: String, pw1: String, pw2: String, error: String },
    ChangePw { old: String, pw1: String, pw2: String, error: String },
    AddFolder { input: String, error: String },
    Log,
    Attempts,
    Settings,
    /// Per-folder password (idea 8). `master` unlocks or creates the vault.
    FolderPw { idx: usize, pw1: String, pw2: String, master: String, error: String },
    /// Export all folder passwords (idea 8).
    Export { master: String, plain: bool, confirm: bool, error: String, done: Option<String> },
    /// Reveal one folder's own password for a few seconds (v2.1), gated by the master password.
    RevealPw { idx: usize, master: String, error: String },
    /// A freshly generated recovery code, shown once after a recovery reset (v2.1).
    NewCode { code: String },
    /// Pre-lock warning: files are open inside the folder (item 1).
    PreLock { hits: Vec<(String, String)>, ops: Vec<Op>, audit: bool, dont_ask: bool },
    // ---- v2.2 ----
    /// New group: name + accent colour (idea 1).
    GroupNew { name: String, color: String, error: String },
    /// Light stats screen (idea 7).
    Stats,
    /// Health check of every locked folder (idea 8).
    Health,
    /// Encrypted SafeData backup (idea 3).
    Backup { master: String, error: String, done: Option<String> },
    /// Restore from a backup file (idea 3).
    Restore { path: String, master: String, error: String, confirm: bool },
    /// Contact card: his name and Instagram (note 24).
    Contact,
    /// note 23: before a lock, the master password or a custom one for these folders?
    LockPw { idxs: Vec<usize>, custom: bool, pw1: String, pw2: String, master: String, error: String },
    /// note 22 + 23: every folder and group password, behind the master password.
    AllPw { master: String, error: String, items: Vec<(String, String, String)> },
    /// note 22: the shared password of one group.
    GroupPw { gid: String, pw1: String, pw2: String, master: String, error: String },
    /// note 6: make a key file (needs the master password to open the vault).
    KeyFile { master: String, error: String, done: Option<String> },
    /// note 6: open everything with a key file, then set a new master password with it.
    KeyImport { path: String, pw1: String, pw2: String, error: String, opened: bool },
}

/// One snapshot of the stats screen. Recomputed at most once a second while it is open.
#[derive(Clone, Default)]
pub struct StatsSnap {
    pub total: usize,
    pub locked: usize,
    pub attempts: usize,
    pub last_lock: String,
    pub last_unlock: String,
    pub avg_ms: u64,
    pub ram: u64,
    pub cpu_ms: u64,
    pub rows: Vec<(String, bool)>,
    // note 15: the extra numbers and the chart series
    pub unlocked: usize,
    pub own_pw: usize,
    pub groups: usize,
    pub data_bytes: u64,
    pub uptime_secs: u64,
    /// Attempts per day for the last 7 days, oldest first: (label, count).
    pub attempts_by_day: Vec<(String, usize)>,
}

pub struct Toast {
    pub text: String,
    pub color: Color32,
    pub born: Instant,
}

pub struct SafeApp {
    pub state: AppState,
    pub auth: AuthStore,
    pub shell: Option<Shell>,
    pub dialog: Option<Dialog>,
    pub toasts: Vec<Toast>,
    pub needs_setup: bool,
    pub setup_pw1: String,
    pub setup_pw2: String,
    pub setup_error: String,
    pub recovery_code: Option<String>,
    pub ops_tx: Sender<JobResult>,
    pub ops_rx: Receiver<JobResult>,
    pub ops_running: bool,
    /// Ops requested while another job was still running. Nothing is dropped: they run in order
    /// as soon as the current job reports back (this is what made the panic button look dead).
    pub ops_queue: Vec<(Vec<Op>, bool)>,
    pub repair_needed: Vec<(String, bool)>,
    pub repair_rx: Option<Receiver<Vec<(String, bool, bool, bool)>>>,
    pub hidden_at_start: bool,
    pub shot: Option<ShotRequest>,
    pub start_time: Instant,
    // ---- v2 ----
    pub vault: Option<[u8; 32]>,
    pub window_visible: bool,
    pub anim: Option<(Instant, bool)>,
    pub prelock_rx: Option<Receiver<Vec<(String, String)>>>,
    pub pending_ops: Vec<Op>,
    pub pending_audit: bool,
    pub hold_start: Option<Instant>,
    pub attempts: Vec<String>,
    pub attempts_seen: usize,
    pub last_attempt_poll: Instant,
    /// Per-folder time of the last "someone tried to open this" toast (one per folder per 30s).
    pub attempt_toast: std::collections::HashMap<String, Instant>,
    /// Which folder's password is currently revealed on its card, and when that ends (v2.1).
    pub reveal: Option<(usize, Instant)>,
    pub reveal_text: String,
    // ---- v2.2 ----
    /// Accent theme, read once per frame from `state.theme` (idea 5).
    pub th: Theme,
    /// Quick-lock word box (idea 6, option A). The word itself is never stored.
    pub quick_input: String,
    /// The "set a new quick word" field in settings.
    pub quick_set: String,
    /// Health check results: (path, ok, problems text). Filled at startup and on demand.
    pub health: Vec<(String, bool)>,
    pub health_rows: Vec<(String, bool, String)>,
    pub health_rx: Option<Receiver<Vec<(String, bool, String)>>>,
    pub health_running: bool,
    /// Stats snapshot + when it was taken (idea 7).
    pub stats: Option<StatsSnap>,
    pub stats_at: Option<Instant>,
    /// Idle auto-lock bookkeeping (idea 4).
    pub last_idle_check: Instant,
    pub autolock_cool: Option<Instant>,
    /// When the running ops job started, so the stats screen can average lock time.
    pub ops_started: Option<Instant>,
    /// Explorer "فتح بـ Safe" plumbing: the last request we acted on, plus two cheap timers.
    /// Set when the unlock came from Explorer: open the folder as soon as it is unlocked.
    pub open_after_unlock: Option<String>,
    pub unlock_seen: String,
    pub last_req_poll: Instant,
    pub last_heartbeat: Instant,
    /// Last window size we saw, so note 26's "remember the size" only writes when it changes.
    pub win_size: (f32, f32),
}

#[derive(Clone)]
pub struct ShotRequest {
    pub name: String,
    pub out_dir: String,
}

/// note 26: the size the window was last left at (SafeData/window.txt).
pub fn load_window_size() -> Option<[f32; 2]> {
    let txt = std::fs::read_to_string(model::data_dir().join("window.txt")).ok()?;
    let mut it = txt.split(',').map(|v| v.trim().parse::<f32>().ok());
    let w = it.next()??;
    let h = it.next()??;
    if w >= 460.0 && h >= 560.0 && w <= 12000.0 && h <= 12000.0 {
        Some([w, h])
    } else {
        None
    }
}

pub fn save_window_size(w: f32, h: f32) {
    let _ = std::fs::write(model::data_dir().join("window.txt"), format!("{:.0},{:.0}", w, h));
}

impl SafeApp {
    pub fn new(cc: &eframe::CreationContext, minimized: bool, shot: Option<ShotRequest>, demo: bool) -> Self {
        configure_style(&cc.egui_ctx);
        if demo && std::env::var("SAFE_SHOT_NAME").map(|n| n != "setup").unwrap_or(true) {
            seed_demo_data();
        }
        let state = model::load_state();
        let th = theme::by_key(&state.theme);
        let auth = auth::load();
        let needs_setup = !auth::is_set(&auth);
        let (ops_tx, ops_rx) = channel();
        let shell = Shell::start_available();
        let attempts = model::read_attempts();
        let mut app = SafeApp {
            state,
            auth,
            shell,
            dialog: None,
            toasts: vec![],
            needs_setup,
            setup_pw1: String::new(),
            setup_pw2: String::new(),
            setup_error: String::new(),
            recovery_code: None,
            ops_tx,
            ops_rx,
            ops_running: false,
            ops_queue: vec![],
            repair_needed: vec![],
            repair_rx: None,
            hidden_at_start: minimized,
            shot,
            start_time: Instant::now(),
            vault: None,
            window_visible: !minimized,
            anim: None,
            prelock_rx: None,
            pending_ops: vec![],
            pending_audit: false,
            hold_start: None,
            attempts_seen: attempts.len(),
            attempts,
            last_attempt_poll: Instant::now(),
            attempt_toast: std::collections::HashMap::new(),
            reveal: None,
            reveal_text: String::new(),
            th,
            quick_input: String::new(),
            quick_set: String::new(),
            health: vec![],
            health_rows: vec![],
            health_rx: None,
            health_running: false,
            stats: None,
            stats_at: None,
            last_idle_check: Instant::now(),
            autolock_cool: None,
            ops_started: None,
            open_after_unlock: None,
            unlock_seen: String::new(),
            last_req_poll: Instant::now(),
            last_heartbeat: Instant::now() - Duration::from_secs(30),
            win_size: (0.0, 0.0),
        };
        app.start_reconcile();
        // note 9: keep Explorer's "فتح بـ Safe" entry in sync with the setting.
        let _ = crate::win::register_context_menu(app.state.ctx_menu);
        app
    }

    /// Dev/screenshot helper: open a named dialog immediately.
    pub fn preset_dialog(&mut self, name: &str) {
        match name {
            "password" => self.dialog = Some(Dialog::Password { purpose: PwPurpose::Unlock(0), input: String::new(), error: String::new(), shake_until: None }),
            "add" => self.dialog = Some(Dialog::AddFolder { input: String::new(), error: String::new() }),
            "log" => self.dialog = Some(Dialog::Log),
            "attempts" => self.dialog = Some(Dialog::Attempts),
            "settings" => self.dialog = Some(Dialog::Settings),
            "recovery" => self.dialog = Some(Dialog::Recovery { code: String::new(), pw1: String::new(), pw2: String::new(), error: String::new() }),
            "folderpw" => self.dialog = Some(Dialog::FolderPw { idx: 0, pw1: String::new(), pw2: String::new(), master: String::new(), error: String::new() }),
            "export" => self.dialog = Some(Dialog::Export { master: String::new(), plain: false, confirm: false, error: String::new(), done: None }),
            "reveal" => self.dialog = Some(Dialog::RevealPw { idx: 0, master: String::new(), error: String::new() }),
            "newcode" => self.dialog = Some(Dialog::NewCode { code: auth::new_recovery_code() }),
            "groups" => self.dialog = Some(Dialog::GroupNew { name: String::new(), color: "violet".into(), error: String::new() }),
            "stats" => self.dialog = Some(Dialog::Stats),
            "health" => {
                self.start_health_check();
                self.dialog = Some(Dialog::Health);
            }
            "backup" => self.dialog = Some(Dialog::Backup { master: String::new(), error: String::new(), done: None }),
            "restore" => self.dialog = Some(Dialog::Restore { path: String::new(), master: String::new(), error: String::new(), confirm: false }),
            "contact" => self.dialog = Some(Dialog::Contact),
            "lockpw" => self.dialog = Some(Dialog::LockPw { idxs: vec![0], custom: false, pw1: String::new(), pw2: String::new(), master: String::new(), error: String::new() }),
            "keyfile" => self.dialog = Some(Dialog::KeyFile { master: String::new(), error: String::new(), done: None }),
            "keyimport" => self.dialog = Some(Dialog::KeyImport { path: String::new(), pw1: String::new(), pw2: String::new(), error: String::new(), opened: false }),
            "allpw" => self.dialog = Some(Dialog::AllPw { master: String::new(), error: String::new(), items: vec![] }),
            "grouppw" => self.dialog = Some(Dialog::GroupPw { gid: self.state.groups.first().map(|g| g.id.clone()).unwrap_or_default(), pw1: String::new(), pw2: String::new(), master: String::new(), error: String::new() }),
            "prelock" => {
                let hits = vec![
                    ("C:\\Data\\Secret\\plan.docx".to_string(), "WINWORD.EXE".to_string()),
                    ("C:\\Data\\Secret\\budget.xlsx".to_string(), "EXCEL.EXE".to_string()),
                ];
                self.dialog = Some(Dialog::PreLock { hits, ops: vec![], audit: false, dont_ask: false });
            }
            _ => {}
        }
    }

    pub fn toast(&mut self, text: &str, color: Color32) {
        self.toasts.push(Toast { text: text.to_string(), color, born: Instant::now() });
    }

    pub fn save(&mut self) {
        if let Err(e) = model::save_state(&self.state) {
            self.toast(&format!("{} {}", ar("مشكلة في الحفظ:"), e), RED);
        }
    }

    pub fn locked_count(&self) -> usize {
        self.state.folders.iter().filter(|f| f.protected).count()
    }

    /// Startup check, lock-biased: a folder whose ACL says locked is adopted as locked (never a
    /// passwordless unlock); only a *missing* lock is offered for repair.
    fn start_reconcile(&mut self) {
        let (tx, rx) = channel();
        self.repair_rx = Some(rx);
        let folders = self.state.folders.clone();
        std::thread::spawn(move || {
            let mut out = vec![];
            for f in &folders {
                if !model::folder_exists(&f.path) {
                    continue;
                }
                let denied = protect::verify_protected(&f.path);
                // The same pass also answers "is every locked folder really locked?" (idea 8),
                // so the startup check costs no extra ACL read.
                let healthy = model::folder_health(f).ok();
                out.push((f.path.clone(), denied, f.protected, healthy));
            }
            let _ = tx.send(out);
        });
    }

    pub fn run_ops(&mut self, ops: Vec<Op>) {
        self.run_ops_with(ops, self.state.audit_alerts);
    }

    pub fn run_ops_with(&mut self, ops: Vec<Op>, audit: bool) {
        if ops.is_empty() {
            return;
        }
        if self.ops_running {
            self.ops_queue.push((ops, audit));
            return;
        }
        self.ops_running = true;
        self.ops_started = Some(Instant::now());
        let tx = self.ops_tx.clone();
        std::thread::spawn(move || {
            let res = protect::run_ops_with(ops, audit);
            match res {
                Ok(r) => {
                    let _ = tx.send(r);
                }
                Err(e) => {
                    let _ = tx.send(JobResult {
                        id: String::new(),
                        elevated: false,
                        results: vec![protect::OpResult {
                            path: String::new(),
                            kind: OpKind::Protect,
                            ok: false,
                            error: e,
                            new_path: None,
                            attrs: None,
                            ini_backup: None,
                            ini_backup_hidden: false,
                            ini_skipped: false,
                        }],
                    });
                }
            }
        });
    }

    // ---------- op builders ----------

    pub fn protect_op(&self, idx: usize) -> Op {
        let f = &self.state.folders[idx];
        let mut op = Op::protect(&f.path);
        op.hidden = f.hidden;
        op.desktop_ini = f.fake_icon;
        op.orig_attrs = f.orig_attrs;
        if f.fake_name {
            let p = std::path::Path::new(&f.path);
            let parent = p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."));
            let orig = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            op.decoy = Some(f.decoy_name.clone().unwrap_or_else(|| model::make_decoy(&parent, &orig)));
        }
        op.need_backup = f.acl_backup.is_none();
        op.backup_name = f.acl_backup.clone().unwrap_or_else(|| protect::backup_name(f.real_path()));
        op
    }

    pub fn unprotect_op(&self, idx: usize) -> Op {
        let f = &self.state.folders[idx];
        let mut op = Op::unprotect(&f.path);
        op.desktop_ini = f.desktop_ini || f.fake_icon;
        op.orig_attrs = f.orig_attrs;
        op.ini_backup = f.ini_backup.clone();
        op.ini_backup_hidden = f.ini_backup_hidden;
        if f.decoy_name.is_some() || f.fake_name {
            op.orig_name = std::path::Path::new(f.real_path())
                .file_name()
                .map(|n| n.to_string_lossy().to_string());
        }
        op
    }

    /// Lock one folder. `force` skips the open-files check and the password prompt
    /// (panic button, hotkey, tray, auto-lock).
    pub fn lock_idx(&mut self, idx: usize, force: bool) {
        if self.state.folders[idx].protected {
            return;
        }
        self.begin_lock(vec![idx], force);
    }

    /// note 23: before locking, ask whether these folders use the master password or a custom one.
    /// Every non-interactive path (panic, hotkey, tray, auto-lock) passes `force = true` and is
    /// never asked, so nothing gets slower or blocks in an emergency.
    pub fn begin_lock(&mut self, idxs: Vec<usize>, force: bool) {
        let idxs: Vec<usize> = idxs
            .into_iter()
            .filter(|i| *i < self.state.folders.len() && !self.state.folders[*i].protected)
            .collect();
        if idxs.is_empty() {
            return;
        }
        if !force && self.state.ask_before_lock {
            self.dialog = Some(Dialog::LockPw {
                idxs,
                custom: false,
                pw1: String::new(),
                pw2: String::new(),
                master: String::new(),
                error: String::new(),
            });
            return;
        }
        self.run_lock_ops(&idxs);
    }

    /// Build and run the lock job for a set of folders (after any password work is done).
    pub fn run_lock_ops(&mut self, idxs: &[usize]) {
        let ops: Vec<Op> = idxs
            .iter()
            .filter(|i| **i < self.state.folders.len() && !self.state.folders[**i].protected)
            .map(|i| self.protect_op(*i))
            .collect();
        if ops.is_empty() {
            return;
        }
        if self.state.prelock_check {
            self.start_prelock(ops);
        } else {
            self.run_ops(ops);
        }
    }

    pub fn lock_all(&mut self, force: bool) {
        let ops: Vec<Op> = (0..self.state.folders.len())
            .filter(|i| !self.state.folders[*i].protected && model::folder_exists(&self.state.folders[*i].path))
            .map(|i| self.protect_op(i))
            .collect();
        if ops.is_empty() {
            // Three different situations used to read as "everything is already locked".
            let msg = if self.state.folders.is_empty() {
                "مفيش فولدرات في البرنامج — ضيف فولدر الأول"
            } else if self.state.folders.iter().all(|f| f.protected) {
                "كل الفولدرات مقفولة أصلاً"
            } else {
                "الفولدرات اللي في القايمة مش موجودة على الجهاز"
            };
            self.toast(&ar(msg), CYAN);
            return;
        }
        model::log_event("LOCKALL", "قفل الكل");
        let idxs: Vec<usize> = (0..self.state.folders.len())
            .filter(|i| !self.state.folders[*i].protected && model::folder_exists(&self.state.folders[*i].path))
            .collect();
        if force {
            if !self.state.prelock_check {
                self.run_ops(ops);
            } else {
                self.start_prelock(ops);
            }
        } else {
            self.begin_lock(idxs, false);
        }
    }

    /// Lock every folder in a group as one job (v2.2, idea 1): one pre-lock check for the whole
    /// group and one UAC prompt, not one per folder.
    pub fn lock_group(&mut self, gid: &str, force: bool) {
        let idxs: Vec<usize> = model::folders_in_group(&self.state, gid)
            .into_iter()
            .filter(|i| !self.state.folders[*i].protected && model::folder_exists(&self.state.folders[*i].path))
            .collect();
        if idxs.is_empty() {
            self.toast(&ar("كل فولدرات الجروب مقفولة أصلاً"), CYAN);
            return;
        }
        let ops: Vec<Op> = idxs.iter().map(|i| self.protect_op(*i)).collect();
        let name = model::group_name(&self.state, gid);
        model::log_event("GROUPLOCK", &format!("{} ({} فولدر)", name, ops.len()));
        if force {
            if !self.state.prelock_check {
                self.run_ops(ops);
            } else {
                self.start_prelock(ops);
            }
        } else {
            self.begin_lock(idxs, false);
        }
    }

    /// Unlock every locked folder in a group (one password, then all of them).
    pub fn unlock_group(&mut self, gid: &str) {
        let idxs: Vec<usize> = model::folders_in_group(&self.state, gid)
            .into_iter()
            .filter(|i| self.state.folders[*i].protected)
            .collect();
        if idxs.is_empty() {
            self.toast(&ar("مفيش فولدرات مقفولة في الجروب ده"), CYAN);
            return;
        }
        let ops: Vec<Op> = idxs.iter().map(|i| self.unprotect_op(*i)).collect();
        let name = model::group_name(&self.state, gid);
        model::log_event("GROUPUNLOCK", &format!("{} ({} فولدر)", name, ops.len()));
        self.run_ops(ops);
    }

    /// Quick-lock word (v2.2, idea 6 option A): typed inside the window, never a global hook.
    /// A wrong word only clears the box and logs a failed attempt; it never locks by accident.
    pub fn quick_lock(&mut self, ctx: &egui::Context) {
        use zeroize::Zeroize;
        let mut word = std::mem::take(&mut self.quick_input);
        if word.trim().is_empty() || self.state.quick_hash.is_empty() {
            word.zeroize();
            return;
        }
        let ok = vault::verify_secret(word.trim(), &self.state.quick_salt, &self.state.quick_hash);
        word.zeroize();
        if ok {
            model::log_event("QUICKLOCK", "قفل سريع بالكلمة");
            self.do_panic(ctx);
        } else {
            model::log_event("QUICKFAIL", "كلمة القفل السريع غلط");
            self.toast(&ar("الكلمة غلط — مفيش حاجة اتقفلت"), RED);
        }
    }

    pub fn set_quick_word(&mut self, word: &str) -> Result<(), String> {
        let w = word.trim();
        if w.chars().count() < 3 {
            return Err("الكلمة لازم تكون 3 حروف على الأقل".into());
        }
        let (salt, hash) = vault::hash_secret(w);
        self.state.quick_salt = salt;
        self.state.quick_hash = hash;
        self.save();
        model::log_event("QUICKWORD", "اتعملت كلمة القفل السريع");
        Ok(())
    }

    pub fn clear_quick_word(&mut self) {
        self.state.quick_salt.clear();
        self.state.quick_hash.clear();
        self.quick_input.clear();
        self.save();
        model::log_event("QUICKWORD", "اتشالت كلمة القفل السريع");
    }

    /// Switch the accent theme (idea 5). Cheap: one struct copy + one style tweak.
    pub fn set_theme(&mut self, key: &str, ctx: &egui::Context) {
        self.state.theme = key.to_string();
        self.th = theme::by_key(key);
        apply_theme(ctx, self.th);
        self.save();
    }

    /// Health check (idea 8): verify every folder really is locked, off the UI thread.
    pub fn start_health_check(&mut self) {
        if self.health_running {
            return;
        }
        self.health_running = true;
        let folders = self.state.folders.clone();
        let (tx, rx) = channel();
        self.health_rx = Some(rx);
        std::thread::spawn(move || {
            let mut rows = vec![];
            for f in &folders {
                if !f.protected {
                    continue;
                }
                let h = model::folder_health(f);
                let problems = if h.ok() { String::new() } else { h.problems().join(" + ") };
                rows.push((f.real_path().to_string(), h.ok(), problems));
            }
            let _ = tx.send(rows);
        });
    }

    /// Lock-only repair: relock the folders the health check flagged. Never unlocks anything.
    pub fn repair_flagged(&mut self) {
        let bad: Vec<String> = self
            .health_rows
            .iter()
            .filter(|(_, ok, _)| !ok)
            .map(|(p, _, _)| p.clone())
            .collect();
        let idxs: Vec<usize> = bad
            .iter()
            .filter_map(|p| {
                self.state
                    .folders
                    .iter()
                    .position(|f| f.real_path().eq_ignore_ascii_case(p) || f.path.eq_ignore_ascii_case(p))
            })
            .collect();
        if idxs.is_empty() {
            return;
        }
        let ops: Vec<Op> = idxs.iter().map(|i| self.protect_op(*i)).collect();
        model::log_event("HEALREPAIR", &format!("{} فولدر", ops.len()));
        self.run_ops(ops);
    }

    /// Stats snapshot (idea 7): plain numbers, computed on demand, no history database.
    pub fn refresh_stats(&mut self) {
        if let Some(t) = self.stats_at {
            if t.elapsed() < Duration::from_secs(1) && self.stats.is_some() {
                return;
            }
        }
        self.stats_at = Some(Instant::now());
        let (ram, cpu_ms) = crate::win::self_stats();
        // note 15: attempts per day for the last week, read straight from attempts.log
        let mut by_day: Vec<(String, usize)> = Vec::new();
        let today = chrono::Local::now().date_naive();
        for back in (0..7).rev() {
            let d = today - chrono::Duration::days(back);
            by_day.push((d.format("%d/%m").to_string(), 0));
        }
        for line in model::read_attempts() {
            let stamp = line.get(0..10).unwrap_or("");
            if let Ok(d) = chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d") {
                let diff = (today - d).num_days();
                if (0..7).contains(&diff) {
                    let idx = 6 - diff as usize;
                    if let Some(slot) = by_day.get_mut(idx) {
                        slot.1 += 1;
                    }
                }
            }
        }
        let data_bytes = dir_size(&model::data_dir());
        let avg = if self.state.lock_count > 0 { self.state.lock_ms_total / self.state.lock_count } else { 0 };
        self.stats = Some(StatsSnap {
            total: self.state.folders.len(),
            locked: self.locked_count(),
            attempts: self.attempts.len(),
            last_lock: self.state.last_lock_at.clone(),
            last_unlock: self.state.last_unlock_at.clone(),
            avg_ms: avg,
            ram,
            cpu_ms,
            rows: self.state.folders.iter().map(|f| (f.real_path().to_string(), f.protected)).collect(),
            unlocked: self.state.folders.iter().filter(|f| !f.protected).count(),
            own_pw: self.state.folders.iter().filter(|f| f.has_own_pw).count(),
            groups: self.state.groups.len(),
            data_bytes,
            uptime_secs: self.start_time.elapsed().as_secs(),
            attempts_by_day: by_day,
        });
    }

    // ---------- encrypted SafeData backup (v2.2, idea 3) ----------

    /// Everything a restore needs, as (relative name, bytes).
    fn backup_files() -> Vec<(String, Vec<u8>)> {
        let data = model::data_dir();
        let mut out: Vec<(String, Vec<u8>)> = vec![];
        for name in ["state.json", "auth.json"] {
            if let Ok(b) = std::fs::read(data.join(name)) {
                out.push((name.to_string(), b));
            }
        }
        for sub in ["acls", "ini", "icons"] {
            if let Ok(rd) = std::fs::read_dir(data.join(sub)) {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.is_file() {
                        continue;
                    }
                    let fname = match p.file_name().map(|n| n.to_string_lossy().to_string()) {
                        Some(n) => n,
                        None => continue,
                    };
                    if let Ok(b) = std::fs::read(&p) {
                        out.push((format!("{}/{}", sub, fname), b));
                    }
                }
            }
        }
        out
    }

    pub fn write_backup(&mut self, master: &str) -> Result<(usize, String), String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        let files = Self::backup_files();
        if files.is_empty() {
            return Err("مفيش بيانات تحفظ".into());
        }
        let text = vault::backup_seal(&files, master);
        let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M").to_string();
        let default = format!("Safe-backup-{}.safebak", stamp);
        let path = crate::win::pick_save_file(&default, "Safe backup|*.safebak")
            .unwrap_or_else(|| model::data_dir().join(&default).to_string_lossy().to_string());
        std::fs::write(&path, text).map_err(|e| format!("مش قادر أكتب الملف: {}", e))?;
        model::log_event("BACKUP", &path);
        Ok((files.len(), path))
    }

    /// Restore from a backup file. The current SafeData is copied to SafeData.bak-<stamp> first,
    /// and the backup's own master password is required. Folders locked now stay locked.
    pub fn restore_backup(&mut self, text: &str, master: &str) -> Result<(usize, String), String> {
        let files = vault::backup_open(text, master)
            .ok_or("الباسورد غلط أو الملف تالف أو مش من Safe")?;
        if files.is_empty() {
            return Err("الملف فاضي".into());
        }
        let data = model::data_dir();
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let bak = data
            .parent()
            .map(|p| p.join(format!("SafeData.bak-{}", stamp)))
            .unwrap_or_else(|| data.with_extension(format!("bak-{}", stamp)));
        copy_dir(&data, &bak).map_err(|e| format!("مش قادر أعمل نسخة من البيانات الحالية: {}", e))?;
        let mut written = 0;
        for (name, bytes) in &files {
            let rel = match vault::safe_backup_name(name) {
                Some(r) => r,
                None => return Err(format!("اسم ملف غريب في النسخة: {}", name)),
            };
            let dst = data.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&dst, bytes).map_err(|e| format!("مش قادر أكتب {}: {}", name, e))?;
            written += 1;
        }
        // Reload everything from the restored files.
        self.state = model::load_state();
        self.auth = auth::load();
        self.vault = None;
        self.clear_reveal();
        self.th = theme::by_key(&self.state.theme);
        self.needs_setup = !auth::is_set(&self.auth);
        self.attempts = model::read_attempts();
        self.attempts_seen = self.attempts.len();
        self.repair_needed.clear();
        self.health.clear();
        self.health_rows.clear();
        self.stats = None;
        model::log_event("RESTORE", &bak.to_string_lossy());
        Ok((written, bak.to_string_lossy().to_string()))
    }

    /// Probe for open files, then lock straight away or open the warning dialog.
    fn start_prelock(&mut self, ops: Vec<Op>) {
        let paths: Vec<String> = ops.iter().map(|o| o.path.clone()).collect();
        let (tx, rx) = channel();
        self.prelock_rx = Some(rx);
        self.pending_ops = ops;
        std::thread::spawn(move || {
            let mut hits = Vec::new();
            for p in paths {
                for h in protect::probe_open_files(&p, 25) {
                    hits.push(h);
                }
            }
            let _ = tx.send(hits);
        });
    }

    /// "Execute safely" (idea 7): lock everything now, hide the window, clear the clipboard.
    pub fn do_panic(&mut self, ctx: &egui::Context) {
        model::log_event("PANIC", "تنفيذ آمن: قفل الكل + إخفاء + تفريغ الكليبورد");
        let pending = self.state
            .folders
            .iter()
            .filter(|f| !f.protected && model::folder_exists(&f.path))
            .count();
        self.lock_all(true);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.window_visible = false;
        protect::clear_clipboard();
        if pending == 0 {
            self.toast(&ar("الشاشة اتخفت والكليبورد اتفضى — مفيش فولدرات مفتوحة تقفلها"), AMBER);
        } else {
            self.toast(&ar("اتقفل كله، والشاشة اتخفت، والكليبورد اتفضى"), GREEN);
        }
    }

    // ---------- passwords ----------

    /// Try to unlock folder `idx` with `input` (its own password, or the master password).
    pub fn try_unlock(&mut self, idx: usize, input: &str) -> Result<(), String> {
        let now = chrono::Local::now().timestamp();
        let f = self.state.folders[idx].clone();
        if f.pw_locked_until > now {
            return Err(format!("{} {} {}", ar("مقفول مؤقتًا. استنى"), f.pw_locked_until - now, ar("ثانية")));
        }
        if f.has_own_pw && vault::verify_secret(input, &f.pw_salt, &f.pw_hash) {
            self.reset_folder_fails(idx);
            let op = self.unprotect_op(idx);
            self.run_ops(vec![op]);
            return Ok(());
        }
        match auth::check(&mut self.auth, input) {
            Check::Ok => {
                self.reset_folder_fails(idx);
                let op = self.unprotect_op(idx);
                self.run_ops(vec![op]);
                Ok(())
            }
            Check::Wrong { remaining_tries } => {
                if f.has_own_pw {
                    self.count_folder_fail(idx);
                }
                Err(format!("{} {}", ar("باسورد غلط. فاضل"), ar(&format!("{} محاولة", remaining_tries))))
            }
            Check::Locked { seconds } => Err(format!("{} {} {}", ar("اتقفل مؤقتًا. استنى"), seconds, ar("ثانية"))),
        }
    }

    fn count_folder_fail(&mut self, idx: usize) {
        let now = chrono::Local::now().timestamp();
        let f = &mut self.state.folders[idx];
        f.pw_failed += 1;
        if f.pw_failed >= auth::MAX_TRIES {
            f.pw_rounds += 1;
            let secs = auth::lockout_secs(f.pw_rounds);
            f.pw_locked_until = now + secs;
            f.pw_failed = 0;
            model::log_event("LOCKOUT", &format!("قفل مؤقت {} ثانية على باسورد الفولدر", secs));
        }
        self.save();
    }

    fn reset_folder_fails(&mut self, idx: usize) {
        let f = &mut self.state.folders[idx];
        f.pw_failed = 0;
        f.pw_rounds = 0;
        f.pw_locked_until = 0;
        self.save();
    }

    /// Make sure a vault key exists (created on first use, including upgrades from v1).
    pub fn ensure_vault(&mut self, master: &str) -> Option<[u8; 32]> {
        if let Some(k) = self.vault {
            return Some(k);
        }
        if !self.state.vault_wrapped.is_empty() {
            let w = vault::Wrapped { salt_hex: self.state.vault_salt.clone(), blob_hex: self.state.vault_wrapped.clone() };
            let k = vault::unwrap_vault(master, &w)?;
            self.vault = Some(k);
            return Some(k);
        }
        let (w, k) = vault::new_vault(master);
        self.state.vault_salt = w.salt_hex;
        self.state.vault_wrapped = w.blob_hex;
        self.vault = Some(k);
        self.save();
        Some(k)
    }

    /// note 6: write a key file in SafeData and return its path.
    pub fn export_key_file(&mut self, master: &str) -> Result<String, String> {
        let key = self.ensure_vault(master).ok_or("باسورد Safe الأساسي غلط")?;
        let text = auth::make_key_file(&mut self.auth, &key);
        let p = model::data_dir().join("safe-key.txt");
        std::fs::write(&p, text).map_err(|e| format!("مش قادر أكتب الملف: {}", e))?;
        model::log_event("KEYFILE", "اتصدّر ملف مفتاح");
        Ok(p.to_string_lossy().to_string())
    }

    /// note 6: a key file opens everything at once.
    pub fn import_key_file(&mut self, path: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(path.trim()).map_err(|_| "مش لاقي الملف ده".to_string())?;
        let key = auth::import_key_file(&mut self.auth, &text)?;
        self.vault = Some(key);
        model::log_event("KEYFILE", "اتفتح كل حاجة بملف مفتاح");
        Ok(())
    }

    /// note 6: set a new master password while the vault is open (no old password needed).
    pub fn set_master_password_open(&mut self, new_pw: &str) -> Result<(), String> {
        if self.vault.is_none() {
            return Err("الخزنة مقفولة".into());
        }
        auth::change_password(&mut self.auth, new_pw);
        self.rewrap_vault(new_pw);
        model::log_event("PASS", "تغيير الباسورد بملف مفتاح");
        Ok(())
    }

    /// Set (or replace) a folder's own password.
    pub fn set_folder_pw(&mut self, idx: usize, pw: &str, master: &str) -> Result<(), String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        let key = self.ensure_vault(master).ok_or("مش قادر أفتح الخزنة")?;
        let real = self.state.folders[idx].real_path().to_string();
        let (salt, hash) = vault::hash_secret(pw);
        let enc = vault::seal_folder_pw(&key, &real, pw);
        let f = &mut self.state.folders[idx];
        f.has_own_pw = true;
        f.pw_salt = salt;
        f.pw_hash = hash;
        f.pw_enc = enc;
        f.pw_failed = 0;
        f.pw_rounds = 0;
        f.pw_locked_until = 0;
        self.save();
        model::log_event("FOLDERPW", &real);
        Ok(())
    }

    /// note 22: set (or replace) a group's shared password.
    pub fn set_group_pw(&mut self, gid: &str, pw: &str, master: &str) -> Result<(), String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        if !self.state.groups.iter().any(|g| g.id == gid) {
            return Err("الجروب مش موجود".into());
        }
        let key = self.ensure_vault(master).ok_or("مش قادر أفتح الخزنة")?;
        let (salt, hash) = vault::hash_secret(pw);
        let enc = vault::seal_group_pw(&key, gid, pw);
        if let Some(g) = self.state.groups.iter_mut().find(|g| g.id == gid) {
            g.has_pw = true;
            g.pw_salt = salt;
            g.pw_hash = hash;
            g.pw_enc = enc;
        }
        self.save();
        model::log_event("GROUPPW", gid);
        Ok(())
    }

    pub fn clear_group_pw(&mut self, gid: &str) {
        if let Some(g) = self.state.groups.iter_mut().find(|g| g.id == gid) {
            g.has_pw = false;
            g.pw_salt.clear();
            g.pw_hash.clear();
            g.pw_enc.clear();
        }
        self.save();
    }

    /// note 22: a group unlock accepts the group password or the master password.
    pub fn try_unlock_group(&mut self, gid: &str, input: &str) -> Result<(), String> {
        let g = self.state.groups.iter().find(|g| g.id == gid).cloned();
        if let Some(g) = &g {
            if g.has_pw && vault::verify_secret(input, &g.pw_salt, &g.pw_hash) {
                self.unlock_group(gid);
                return Ok(());
            }
        }
        match auth::check(&mut self.auth, input) {
            Check::Ok => {
                self.unlock_group(gid);
                Ok(())
            }
            Check::Wrong { remaining_tries } => Err(format!(
                "{} {}",
                ar("باسورد غلط. فاضل"),
                ar(&format!("{} محاولة", remaining_tries))
            )),
            Check::Locked { seconds } => {
                Err(format!("{} {} {}", ar("اتقفل مؤقتًا. استنى"), seconds, ar("ثانية")))
            }
        }
    }

    /// note 23: every folder and group password, in one list behind the master password.
    pub fn all_passwords(&mut self, master: &str) -> Result<Vec<(String, String, String)>, String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        let key = self.ensure_vault(master).ok_or("مش قادر أفتح الخزنة")?;
        let mut out: Vec<(String, String, String)> = Vec::new();
        for g in &self.state.groups {
            if g.has_pw && !g.pw_enc.is_empty() {
                if let Some(pw) = vault::open_group_pw(&key, &g.id, &g.pw_enc) {
                    out.push(("group".to_string(), g.name.clone(), pw));
                }
            }
        }
        for f in &self.state.folders {
            if f.has_own_pw && !f.pw_enc.is_empty() {
                if let Some(pw) = vault::open_folder_pw(&key, f.real_path(), &f.pw_enc) {
                    out.push(("folder".to_string(), f.real_path().to_string(), pw));
                }
            }
        }
        Ok(out)
    }

    pub fn clear_folder_pw(&mut self, idx: usize) {
        let f = &mut self.state.folders[idx];
        f.has_own_pw = false;
        f.pw_salt.clear();
        f.pw_hash.clear();
        f.pw_enc.clear();
        f.pw_failed = 0;
        f.pw_rounds = 0;
        f.pw_locked_until = 0;
        self.save();
    }

    /// Keep the vault openable after a master-password change (re-wrap the same key).
    pub fn rewrap_vault(&mut self, master_new: &str) {
        if let Some(k) = self.vault {
            let w = vault::rewrap(master_new, &k);
            self.state.vault_salt = w.salt_hex;
            self.state.vault_wrapped = w.blob_hex;
            self.save();
        } else if !self.state.vault_wrapped.is_empty() {
            model::log_event("WARN", "vault key was locked during a password change");
        }
    }

    /// Wrap the vault key a second time under the recovery code (v2.1), so a recovery reset can
    /// re-wrap it under the new password instead of orphaning every folder password.
    pub fn wrap_vault_under_code(&mut self, code: &str) {
        let key = match self.vault {
            Some(k) => k,
            None => return,
        };
        let w = vault::rewrap(code.trim().to_uppercase().as_str(), &key);
        self.state.vault_rec_salt = w.salt_hex;
        self.state.vault_rec_wrapped = w.blob_hex;
        self.save();
    }

    /// Hide a revealed password right away and wipe the plaintext from memory.
    pub fn clear_reveal(&mut self) {
        use zeroize::Zeroize;
        if !self.reveal_text.is_empty() {
            self.reveal_text.zeroize();
            self.reveal_text.clear();
        }
        self.reveal = None;
    }

    /// Reveal one folder's own password (v2.1). Needs the master password; shows for a few seconds.
    pub fn reveal_folder_pw(&mut self, idx: usize, master: &str) -> Result<(), String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        let (has, enc, real) = {
            let f = &self.state.folders[idx];
            (f.has_own_pw, f.pw_enc.clone(), f.real_path().to_string())
        };
        if !has {
            return Err("الفولدر ده مالوش باسورد خاص، بيستخدم الباسورد الأساسي".into());
        }
        if enc.is_empty() {
            return Err("باسورد الفولدر ده متخزن كـ hash بس، مش ممكن يظهر".into());
        }
        let key = self.ensure_vault(master).ok_or("مش قادر أفتح الخزنة")?;
        let pw = vault::open_folder_pw(&key, &real, &enc).ok_or("مش قادر أفك تشفير الباسورد")?;
        self.clear_reveal();
        self.reveal_text = pw;
        self.reveal = Some((idx, Instant::now()));
        model::log_event("REVEAL", &real);
        Ok(())
    }

    /// Recovery reset with the vault re-wrapped under the new password and a brand-new code (v2.1).
    pub fn recovery_reset(&mut self, code: &str, new_pw: &str) -> Result<String, String> {
        match auth::check_recovery(&mut self.auth, code) {
            auth::ResetResult::Ok => {}
            auth::ResetResult::Wrong { remaining_tries } => {
                return Err(format!("{} {}", ar("كود الاسترجاع غلط. فاضل"), ar(&format!("{} محاولة", remaining_tries))));
            }
            auth::ResetResult::Locked { seconds } => {
                return Err(format!("{} {} {}", ar("مقفول مؤقتًا. استنى"), seconds, ar("ثانية")));
            }
        }
        let old_key = if self.state.vault_rec_wrapped.is_empty() {
            None
        } else {
            let w = vault::Wrapped {
                salt_hex: self.state.vault_rec_salt.clone(),
                blob_hex: self.state.vault_rec_wrapped.clone(),
            };
            vault::unwrap_vault(&code.trim().to_uppercase(), &w)
        };
        auth::change_password(&mut self.auth, new_pw);
        let new_code = auth::new_recovery_code();
        auth::rotate_recovery(&mut self.auth, &new_code);
        match old_key {
            Some(k) => {
                let w = vault::rewrap(new_pw, &k);
                self.state.vault_salt = w.salt_hex;
                self.state.vault_wrapped = w.blob_hex;
                self.vault = Some(k);
                self.wrap_vault_under_code(&new_code);
            }
            None => {
                self.vault = None;
                self.state.vault_rec_salt.clear();
                self.state.vault_rec_wrapped.clear();
                self.save();
                model::log_event("WARN", "recovery reset: vault was not wrapped under a code, folder passwords cannot be revealed");
            }
        }
        model::log_event("RECOVERY", "إعادة تعيين الباسورد بكود الاسترجاع + كود جديد");
        Ok(new_code)
    }

    /// All folder passwords, decrypted for an export.
    pub fn export_items(&mut self, master: &str) -> Result<Vec<ExportItem>, String> {
        if !auth::verify_only(&self.auth, master) {
            return Err("باسورد Safe الأساسي غلط".into());
        }
        let key = self.ensure_vault(master).ok_or("مش قادر أفتح الخزنة")?;
        let mut out = Vec::new();
        for f in &self.state.folders {
            if !f.has_own_pw || f.pw_enc.is_empty() {
                continue;
            }
            let real = f.real_path().to_string();
            if let Some(pw) = vault::open_folder_pw(&key, &real, &f.pw_enc) {
                out.push(ExportItem { path: real, password: pw });
            }
        }
        Ok(out)
    }

    pub fn write_export(&mut self, master: &str, plain: bool) -> Result<(usize, String), String> {
        let items = self.export_items(master)?;
        if items.is_empty() {
            return Err("مفيش فولدرات ليها باسورد خاص".into());
        }
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        let content = if plain { vault::export_plain(&items, &stamp) } else { vault::export_encrypted(&items, master) };
        let default = if plain { "Safe-passwords.txt".to_string() } else { "Safe-passwords.safe".to_string() };
        let filter = if plain { "نص|*.txt" } else { "Safe|*.safe" };
        let path = crate::win::pick_save_file(&default, filter)
            .unwrap_or_else(|| model::data_dir().join(&default).to_string_lossy().to_string());
        std::fs::write(&path, content).map_err(|e| format!("مش قادر أكتب الملف: {}", e))?;
        model::log_event("EXPORT", &format!("{} items -> {}", items.len(), path));
        Ok((items.len(), path))
    }
}

fn seed_demo_data() {
    let demo_a = std::env::temp_dir().join("SafeDemo").join("SecretFiles");
    let demo_b = std::env::temp_dir().join("SafeDemo").join("Projects");
    let _ = std::fs::create_dir_all(&demo_a);
    let _ = std::fs::create_dir_all(&demo_b);
    let _ = std::fs::write(demo_a.join("plan.docx"), b"demo");
    let mut st = model::AppState::default();
    let mut fa = model::FolderEntry::new(demo_a.to_string_lossy().to_string());
    fa.protected = true;
    fa.hidden = true;
    fa.acl_backup = Some("x".into());
    fa.has_own_pw = true;
    fa.pw_salt = "00".into();
    fa.pw_hash = "00".into();
    fa.pw_enc = "00".into();
    let mut fb = model::FolderEntry::new(demo_b.to_string_lossy().to_string());
    fb.protected = false;
    st.folders = vec![fa, fb];
    // v2.2 demo state: a group, a quick-lock word, and a lock timing for the stats screen
    let gid = model::add_group(&mut st, "شغل", "violet").unwrap_or_default();
    model::set_folder_group(&mut st, 0, Some(gid.clone()));
    model::set_folder_group(&mut st, 1, Some(gid));
    let (qs, qh) = vault::hash_secret("قفل");
    st.quick_salt = qs;
    st.quick_hash = qh;
    st.last_lock_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    st.last_unlock_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    st.lock_ms_total = 1840;
    st.lock_count = 2;
    // screenshot helper: one extra shot with the violet accent so the theme is visible
    if std::env::var("SAFE_SHOT_NAME").map(|n| n.contains("violet")).unwrap_or(false) {
        st.theme = "violet".to_string();
    }
    st.start_with_windows = true;
    st.start_minimized = true;
    st.password_set = true;
    st.audit_alerts = true;
    let _ = model::save_state(&st);
    let mut a = AuthStore::default();
    auth::set_password(&mut a, "demo1234", &auth::new_recovery_code());
    auth::save(&a);
    model::log_event("FAIL", "باسورد غلط");
    model::log_event("LOCK", &demo_a.to_string_lossy());
    model::append_attempt(&crate::audit::format_attempt(
        &demo_a.join("plan.docx").to_string_lossy(),
        "C:\\Windows\\explorer.exe",
        "AHMED-PC\\ahmed",
    ));
    #[cfg(not(windows))]
    {
        let mut op = Op::protect(&demo_a.to_string_lossy());
        op.hidden = true;
        op.desktop_ini = true;
        let _ = protect::run_ops(vec![op]);
    }
}

// Trait wrapper so `Shell` (a struct per-platform) can be started uniformly.
trait ShellStart {
    fn start_available() -> Option<Shell>;
}
impl ShellStart for Shell {
    fn start_available() -> Option<Shell> {
        crate::win::start()
    }
}

impl eframe::App for SafeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Repaint budget (item 5): 16ms only while the lock animation runs, 30fps when the window
        // is on screen, once a second while hidden in the tray (v1 asked for 30fps always).
        if self.anim.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.window_visible {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }

        // accent theme is a cheap lookup; keep it in sync with the saved key
        self.th = theme::by_key(&self.state.theme);

        // note 26: remember the window size the user left it at (only writes when it changes).
        let rect = ctx.screen_rect();
        let (ww, wh) = (rect.width(), rect.height());
        if ww > 200.0 && wh > 200.0 {
            if (ww - self.win_size.0).abs() > 2.0 || (wh - self.win_size.1).abs() > 2.0 {
                if self.win_size.0 > 0.0 {
                    save_window_size(ww, wh);
                }
                self.win_size = (ww, wh);
            }
        }

        // shell events (tray menu, global hotkey)
        if let Some(shell) = &self.shell {
            for ev in shell.poll() {
                match ev {
                    ShellEvent::ShowWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        self.window_visible = true;
                    }
                    ShellEvent::LockAll => self.lock_all(true),
                    ShellEvent::Panic => self.do_panic(ctx),
                    ShellEvent::ExitRequested => self.request_exit(),
                    ShellEvent::UnlockFromTray(i) => {
                        // Never a password box in the tray popup: show the window with that
                        // folder's unlock dialog ready (idea 2).
                        if i < self.state.folders.len() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                            self.window_visible = true;
                            self.dialog = Some(Dialog::Password {
                                purpose: PwPurpose::Unlock(i),
                                input: String::new(),
                                error: String::new(),
                                shake_until: None,
                            });
                        }
                    }
                }
            }
        }

        // tray icon reflects locked / unlocked (item 3)
        if self.state.tray_state_icon {
            let locked = self.locked_count();
            let total = self.state.folders.len();
            if let Some(shell) = &mut self.shell {
                shell.set_state(locked, total);
            }
        }
        {
            let list: Vec<(String, bool)> = self
                .state
                .folders
                .iter()
                .map(|f| (f.real_path().to_string(), f.protected))
                .collect();
            if let Some(shell) = &mut self.shell {
                shell.set_folders(&list);
            }
        }

        // pre-lock probe result
        if let Some(rx) = &self.prelock_rx {
            if let Ok(hits) = rx.try_recv() {
                self.prelock_rx = None;
                let ops = std::mem::take(&mut self.pending_ops);
                let audit = self.state.audit_alerts;
                if hits.is_empty() {
                    model::log_event("PRELOCK", "مفيش ملفات مفتوحة، القفل مباشرة");
                } else {
                    let sample: Vec<String> = hits.iter().take(5).map(|(f, _)| f.clone()).collect();
                    let procs: Vec<String> = hits
                        .iter()
                        .map(|(_, p)| p.clone())
                        .filter(|p| !p.is_empty())
                        .collect();
                    model::log_event(
                        "PRELOCK",
                        &format!("{} ملف مفتوح | {} | {}", hits.len(), sample.join(" , "), procs.join(", ")),
                    );
                }
                if hits.is_empty() {
                    self.run_ops_with(ops, audit);
                } else if self.state.prelock_ask {
                    self.dialog = Some(Dialog::PreLock { hits, ops, audit, dont_ask: false });
                } else {
                    self.run_ops_with(ops, audit);
                }
            }
        }

        // op results
        while let Ok(res) = self.ops_rx.try_recv() {
            self.ops_running = false;
            let mut ok_lock = 0;
            let mut ok_unlock = 0;
            let mut skipped_icon = false;
            for r in &res.results {
                if r.path.is_empty() && !r.ok {
                    self.toast(&r.error, RED);
                    continue;
                }
                if r.ok {
                    let new_path = r.new_path.clone();
                    let attrs = r.attrs;
                    if let Some(f) = self.state.folders.iter_mut().find(|f| f.path == r.path) {
                        match r.kind {
                            OpKind::Protect => {
                                f.protected = true;
                                if f.acl_backup.is_none() {
                                    f.acl_backup = Some(protect::backup_name(f.real_path()));
                                }
                                if let Some(np) = &new_path {
                                    if !np.eq_ignore_ascii_case(&f.path) {
                                        f.decoy_name = std::path::Path::new(np)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string());
                                        f.path = np.clone();
                                    }
                                }
                                if r.ini_skipped {
                                    skipped_icon = true;
                                }
                                f.desktop_ini = f.fake_icon;
                                f.ini_backup = r.ini_backup.clone();
                                f.ini_backup_hidden = r.ini_backup_hidden;
                                if f.orig_attrs.is_none() {
                                    f.orig_attrs = attrs;
                                }
                                ok_lock += 1;
                            }
                            OpKind::Unprotect => {
                                f.protected = false;
                                f.hidden = false;
                                if let Some(np) = &new_path {
                                    f.path = np.clone();
                                }
                                f.decoy_name = None;
                                f.desktop_ini = false;
                                f.ini_backup = None;
                                f.ini_backup_hidden = false;
                                ok_unlock += 1;
                            }
                            OpKind::AuditOn | OpKind::AuditOff => {}
                        }
                    }
                } else {
                    self.toast(&format!("{} {}: {}", ar("فشل"), r.path, r.error), RED);
                }
            }
            if skipped_icon {
                self.toast(&ar("الفولدر ده على نظام ملفات مش بيدعم الأيقونة، اتقفل من غير أيقونة"), AMBER);
            }
            if ok_lock + ok_unlock > 0 {
                let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                if ok_lock > 0 {
                    self.state.last_lock_at = stamp.clone();
                    if let Some(t0) = self.ops_started.take() {
                        self.state.lock_ms_total = self.state.lock_ms_total.saturating_add(t0.elapsed().as_millis() as u64);
                        self.state.lock_count = self.state.lock_count.saturating_add(1);
                    }
                }
                if ok_unlock > 0 {
                    self.state.last_unlock_at = stamp.clone();
                }
                self.save();
            }
            self.ops_started = None;
            if ok_lock > 0 {
                self.anim = Some((Instant::now(), true));
                if ok_lock > 1 {
                    self.toast(&format!("{} {}", ar("اتقفل"), ar(&format!("{} فولدر", ok_lock))), GREEN);
                } else {
                    self.toast(&ar("الفولدر اتقفل"), GREEN);
                }
            }
            if ok_unlock > 0 {
                self.anim = Some((Instant::now(), false));
                self.toast(&ar("الفولدر اتفتح"), CYAN);
                if let Some(p) = self.open_after_unlock.take() {
                    crate::win::open_path(&p);
                }
            }
            // anything that was asked for while this job ran goes next, in order
            if !self.ops_queue.is_empty() {
                let (next, audit) = self.ops_queue.remove(0);
                self.run_ops_with(next, audit);
            }
        }

        // reconcile results (lock-biased)
        if let Some(rx) = &self.repair_rx {
            if let Ok(report) = rx.try_recv() {
                let mut needed = vec![];
                let mut adopted = 0;
                let mut health = vec![];
                for (path, denied, recorded, healthy) in report {
                    match model::reconcile_decision(denied, recorded) {
                        model::Reconcile::AdoptLocked => {
                            if let Some(f) = self.state.folders.iter_mut().find(|f| f.path == path) {
                                f.protected = true;
                                adopted += 1;
                            }
                            health.push((path.clone(), healthy));
                        }
                        model::Reconcile::OfferRelock => {
                            health.push((path.clone(), false));
                            needed.push((path, denied));
                        }
                        model::Reconcile::Nothing => {
                            if recorded {
                                health.push((path, healthy));
                            }
                        }
                    }
                }
                self.health = health;
                self.repair_needed = needed;
                self.repair_rx = None;
                if adopted > 0 {
                    self.save();
                    model::log_event("ADOPT", &format!("{} فولدر كان مقفول واتثبت مقفول", adopted));
                    self.toast(&format!("{} {}", ar("لقيت"), ar(&format!("{} فولدر مقفول وثبتته مقفول", adopted))), AMBER);
                }
                if !self.repair_needed.is_empty() {
                    model::log_event("REPAIR", &format!("فيه {} فولدر محتاج إصلاح", self.repair_needed.len()));
                }
            }
        }

        // health check results (idea 8)
        if let Some(rx) = &self.health_rx {
            if let Ok(rows) = rx.try_recv() {
                self.health_rx = None;
                self.health_running = false;
                let bad = rows.iter().filter(|(_, ok, _)| !ok).count();
                self.health = rows.iter().map(|(p, ok, _)| (p.clone(), *ok)).collect();
                self.health_rows = rows;
                if bad > 0 {
                    model::log_event("HEALTH", &format!("{} فولدر محتاج إصلاح", bad));
                    self.toast(&format!("{} {}", ar("فحص الصحة:"), ar(&format!("{} فولدر محتاج إصلاح", bad))), AMBER);
                } else {
                    self.toast(&ar("فحص الصحة: كل الفولدرات المقفولة سليمة"), GREEN);
                }
            }
        }

        // idle auto-lock (idea 4). One cheap GetLastInputInfo call per second, no thread.
        // Never fires while a dialog is open, during a job, or when started hidden.
        if self.state.autolock && self.window_visible && self.dialog.is_none() && !self.ops_running {
            if self.last_idle_check.elapsed() > Duration::from_millis(1000) {
                self.last_idle_check = Instant::now();
                let idle = crate::win::idle_seconds();
                let limit = (self.state.autolock_min.max(1) as u64) * 60;
                let cooled = self
                    .autolock_cool
                    .map(|t| t.elapsed() > Duration::from_secs(60))
                    .unwrap_or(true);
                let any_open = self
                    .state
                    .folders
                    .iter()
                    .any(|f| !f.protected && model::folder_exists(&f.path));
                if idle >= limit && any_open && cooled {
                    self.autolock_cool = Some(Instant::now());
                    model::log_event("AUTOLOCK", &format!("قفل تلقائي بعد {} دقيقة بدون لمس الجهاز", self.state.autolock_min));
                    self.toast(&ar("قفل تلقائي: الجهاز كان سايب"), AMBER);
                    self.lock_all(true);
                }
            }
        }

        // Explorer "فتح بـ Safe" (note 9): heartbeat so a second launch knows we are alive,
        // and a cheap poll of the request file.
        if self.last_heartbeat.elapsed() > Duration::from_secs(3) {
            self.last_heartbeat = Instant::now();
            let _ = std::fs::write(instance_path(), format!("{}", std::process::id()));
        }
        if self.last_req_poll.elapsed() > Duration::from_millis(700) {
            self.last_req_poll = Instant::now();
            if let Ok(body) = std::fs::read_to_string(unlock_request_path()) {
                if !body.is_empty() && body != self.unlock_seen {
                    self.unlock_seen = body.clone();
                    let path = body.lines().next().unwrap_or("").trim().to_string();
                    if !path.is_empty() {
                        self.open_unlock_request(&path, ctx);
                    }
                }
            }
        }

        // stats screen refresh, at most once a second while it is open (idea 7)
        if matches!(self.dialog, Some(Dialog::Stats)) {
            self.refresh_stats();
        }

        // attempts: someone tried to open a locked folder
        if self.last_attempt_poll.elapsed() > Duration::from_secs(if self.window_visible { 3 } else { 20 }) {
            self.last_attempt_poll = Instant::now();
            let all = model::read_attempts();
            if all.len() > self.attempts_seen {
                let fresh: Vec<String> = all[self.attempts_seen.min(all.len())..].to_vec();
                self.attempts_seen = all.len();
                self.state.attempts_seen = self.attempts_seen as i64;
                self.attempts = all;
                // Rate limit: one toast per folder per 30s, so a retry loop can't spam him.
                let now = Instant::now();
                let mut show: Vec<String> = vec![];
                for line in &fresh {
                    let object = line
                        .split(" ATTEMPT ")
                        .nth(1)
                        .unwrap_or(line.as_str())
                        .split(" | ")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let key = if object.is_empty() { "-".to_string() } else { object };
                    let due = self
                        .attempt_toast
                        .get(&key)
                        .map(|t| now.duration_since(*t) >= Duration::from_secs(30))
                        .unwrap_or(true);
                    if due {
                        self.attempt_toast.insert(key, now);
                        show.push(line.clone());
                    }
                }
                if !show.is_empty() {
                    self.toast(
                        &format!("{} {}", ar("حد حاول يفتح فولدر مقفول:"), ar(&format!("{} محاولة", show.len()))),
                        RED,
                    );
                    if let Some(shell) = &mut self.shell {
                        shell.ping_alert();
                    }
                }
            }
        }

        if self.hidden_at_start {
            self.hidden_at_start = false;
            if self.shot.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.window_visible = false;
            }
        }

        // window close button -> hide to tray instead of quitting
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.shot.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.window_visible = false;
                self.toast(&ar("Safe شغال جنب الساعة"), CYAN);
            }
        }

        self.draw_ui(ctx);

        if let Some((t0, _)) = self.anim {
            if t0.elapsed() > Duration::from_millis(760) {
                self.anim = None;
            }
        }

        // a revealed folder password disappears after a few seconds, and as soon as the window hides
        if let Some((_, t0)) = self.reveal {
            if t0.elapsed() > Duration::from_secs(10) || !self.window_visible {
                self.clear_reveal();
            }
        }

        // screenshot harness
        if let Some(shot) = &self.shot {
            if self.start_time.elapsed() > Duration::from_millis(1800) {
                let name = shot.name.clone();
                let dir = shot.out_dir.clone();
                self.shot = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                let _ = (name, dir);
            }
        }
        let mut saved_path: Option<String> = None;
        ctx.input(|i| {
            for e in &i.events {
                if let egui::Event::Screenshot { image, .. } = e {
                    let dir = std::env::var("SAFE_SHOT_DIR").unwrap_or_else(|_| "/shots".into());
                    let _ = std::fs::create_dir_all(&dir);
                    let p = format!("{}/{}.png", dir, std::env::var("SAFE_SHOT_NAME").unwrap_or_else(|_| "shot".into()));
                    let img = image.clone();
                    if let Ok(f) = std::fs::File::create(&p) {
                        let mut w = std::io::BufWriter::new(f);
                        let rgba = image::RgbaImage::from_raw(
                            img.width() as u32,
                            img.height() as u32,
                            img.as_raw().to_vec(),
                        );
                        if let Some(rgba) = rgba {
                            use std::io::Write;
                            let _ = image::DynamicImage::ImageRgba8(rgba).write_to(&mut w, image::ImageFormat::Png);
                            let _ = w.flush();
                        }
                    }
                    saved_path = Some(p);
                }
            }
        });
        if let Some(p) = saved_path {
            println!("screenshot saved: {}", p);
            std::process::exit(0);
        }
    }
}

impl SafeApp {
    /// A folder was right-clicked in Explorer: bring the window up with its password box ready.
    pub fn open_unlock_request(&mut self, path: &str, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.window_visible = true;
        let hit = self
            .state
            .folders
            .iter()
            .position(|f| f.path.eq_ignore_ascii_case(path) || f.real_path().eq_ignore_ascii_case(path));
        match hit {
            Some(i) => {
                if self.state.folders[i].protected {
                    self.open_after_unlock = Some(self.state.folders[i].real_path().to_string());
                    self.dialog = Some(Dialog::Password {
                        purpose: PwPurpose::Unlock(i),
                        input: String::new(),
                        error: String::new(),
                        shake_until: None,
                    });
                } else {
                    self.toast(&ar("الفولدر ده مفتوح أصلاً"), CYAN);
                }
            }
            None => self.toast(&ar("الفولدر ده مش في قائمة Safe — ضيفه الأول"), AMBER),
        }
    }

    pub fn request_exit(&mut self) {
        self.dialog = Some(Dialog::Password { purpose: PwPurpose::Exit, input: String::new(), error: String::new(), shake_until: None });
    }

    pub fn handle_password_success(&mut self, purpose: PwPurpose) {
        match purpose {
            PwPurpose::Unlock(i) => {
                let op = self.unprotect_op(i);
                self.run_ops(vec![op]);
            }
            PwPurpose::UnlockGroup(gid) => {
                self.unlock_group(&gid);
            }
            PwPurpose::Remove(i) => {
                let p = self.state.folders[i].real_path().to_string();
                self.state.folders.remove(i);
                self.save();
                self.toast(&format!("{} {}", ar("اتشال من القايمة:"), p), DIM);
            }
            PwPurpose::Exit => {
                model::log_event("EXIT", "خروج من التطبيق");
                std::process::exit(0);
            }
            PwPurpose::ChangePw => {
                self.dialog = Some(Dialog::ChangePw { old: String::new(), pw1: String::new(), pw2: String::new(), error: String::new() });
                return;
            }
            PwPurpose::ViewLog => {
                self.dialog = Some(Dialog::Log);
                return;
            }
        }
        self.dialog = None;
    }

    pub fn submit_password(&mut self) {
        let (purpose, attempt) = match &self.dialog {
            Some(Dialog::Password { purpose, input, .. }) => (purpose.clone(), input.clone()),
            _ => return,
        };
        if let PwPurpose::UnlockGroup(gid) = purpose.clone() {
            match self.try_unlock_group(&gid, &attempt) {
                Ok(()) => self.dialog = None,
                Err(msg) => {
                    if let Some(Dialog::Password { error, input, shake_until, .. }) = &mut self.dialog {
                        *error = msg;
                        input.clear();
                        *shake_until = Some(Instant::now() + Duration::from_millis(400));
                    }
                }
            }
            return;
        }
        if let PwPurpose::Unlock(i) = purpose {
            match self.try_unlock(i, &attempt) {
                Ok(()) => self.dialog = None,
                Err(msg) => {
                    if let Some(Dialog::Password { error, input, shake_until, .. }) = &mut self.dialog {
                        *error = msg;
                        input.clear();
                        *shake_until = Some(Instant::now() + Duration::from_millis(400));
                    }
                }
            }
            return;
        }
        match auth::check(&mut self.auth, &attempt) {
            Check::Ok => self.handle_password_success(purpose),
            Check::Wrong { remaining_tries } => {
                if let Some(Dialog::Password { error, input, shake_until, .. }) = &mut self.dialog {
                    *error = format!("{} {}", ar("باسورد غلط. فاضل"), ar(&format!("{} محاولة", remaining_tries)));
                    input.clear();
                    *shake_until = Some(Instant::now() + Duration::from_millis(400));
                }
            }
            Check::Locked { seconds } => {
                if let Some(Dialog::Password { error, input, .. }) = &mut self.dialog {
                    *error = format!("{} {} {}", ar("اتقفل مؤقتًا. استنى"), seconds, ar("ثانية"));
                    input.clear();
                }
            }
        }
    }
}
