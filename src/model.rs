// Data model + persistence. Everything lives in a "SafeData" folder next to the exe
// (SAFE_DATA_DIR overrides it for demos/screenshots).
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn d_true() -> bool { true }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FolderEntry {
    /// Path as it is right now (may be the decoy name while locked).
    pub path: String,
    /// Path as he added it (the real name). Empty on old files -> falls back to `path`.
    #[serde(default)]
    pub original_path: String,
    pub protected: bool,
    pub hidden: bool,
    pub added_at: String,
    /// Name of the saved-original-ACL file (in SafeData/acls) captured before the first protect.
    #[serde(default)]
    pub acl_backup: Option<String>,
    /// Folder attribute flags as they were before Safe touched them.
    #[serde(default)]
    pub orig_attrs: Option<u32>,
    /// Name to use while locked (None = no rename).
    #[serde(default)]
    pub decoy_name: Option<String>,
    /// True while Safe's hidden desktop.ini is inside the folder.
    #[serde(default)]
    pub desktop_ini: bool,
    /// Custom icon on the locked folder (idea 3, needs the hidden desktop.ini).
    #[serde(default = "d_true")]
    pub fake_icon: bool,
    /// Decoy name while locked (idea 3). Off by default: it breaks shortcuts to the old path.
    #[serde(default)]
    pub fake_name: bool,
    /// If the folder already had its own desktop.ini, Safe moves it aside to SafeData/ini/<name>
    /// and puts it back on unlock (his file, untouched).
    #[serde(default)]
    pub ini_backup: Option<String>,
    /// Whether that original desktop.ini was hidden+system (restored with the same attributes).
    #[serde(default)]
    pub ini_backup_hidden: bool,
    /// Per-folder password (v2). Hash for the unlock check + encrypted copy for export.
    #[serde(default)]
    pub has_own_pw: bool,
    #[serde(default)]
    pub pw_salt: String,
    #[serde(default)]
    pub pw_hash: String,
    #[serde(default)]
    pub pw_enc: String,
    #[serde(default)]
    pub pw_failed: u32,
    #[serde(default)]
    pub pw_locked_until: i64,
    #[serde(default)]
    pub pw_rounds: u32,
    /// Group this folder belongs to (v2.2, idea 1). None = no group.
    #[serde(default)]
    pub group_id: Option<String>,
}

/// A named, coloured group of folders that can be locked/unlocked as a unit (v2.2, idea 1).
/// Membership lives on the folder (`group_id`), so a folder can never be listed in two groups
/// or stay listed after it is removed - one source of truth, no cleanup pass.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Theme key from `theme::THEMES` ("cyan", "violet", ...).
    pub color: String,
    /// note 22: one shared password for the whole group (hash for the check, sealed copy for the
    /// "all passwords" screen). Empty = the group uses the master password.
    #[serde(default)]
    pub has_pw: bool,
    #[serde(default)]
    pub pw_salt: String,
    #[serde(default)]
    pub pw_hash: String,
    #[serde(default)]
    pub pw_enc: String,
}

impl FolderEntry {
    pub fn real_path(&self) -> &str {
        if self.original_path.is_empty() { &self.path } else { &self.original_path }
    }
    pub fn new(path: String) -> Self {
        FolderEntry {
            original_path: path.clone(),
            path,
            protected: false,
            hidden: false,
            added_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            acl_backup: None,
            orig_attrs: None,
            decoy_name: None,
            desktop_ini: false,
            fake_icon: true,
            fake_name: false,
            ini_backup: None,
            ini_backup_hidden: false,
            has_own_pw: false,
            pw_salt: String::new(),
            pw_hash: String::new(),
            pw_enc: String::new(),
            pw_failed: 0,
            pw_locked_until: 0,
            pw_rounds: 0,
            group_id: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppState {
    pub folders: Vec<FolderEntry>,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub password_set: bool,
    /// Warn before locking when files inside are open (v2).
    #[serde(default = "d_true")]
    pub prelock_check: bool,
    /// Ask each time (false = he ticked "don't ask again").
    #[serde(default = "d_true")]
    pub prelock_ask: bool,
    /// Tray icon reflects locked / unlocked state (v2).
    #[serde(default = "d_true")]
    pub tray_state_icon: bool,
    /// Alert + log when someone tries to open a locked folder (needs audit policy).
    #[serde(default)]
    pub audit_alerts: bool,
    /// Vault key wrapped under the master password (hex salt + hex blob).
    #[serde(default)]
    pub vault_salt: String,
    #[serde(default)]
    pub vault_wrapped: String,
    /// The same vault key wrapped under a key derived from the recovery code (v2.1), so a recovery
    /// reset can re-wrap it under the new password instead of orphaning every folder password.
    #[serde(default)]
    pub vault_rec_salt: String,
    #[serde(default)]
    pub vault_rec_wrapped: String,
    /// Unix seconds of the newest attempt line already shown.
    #[serde(default)]
    pub attempts_seen: i64,
    // ---- v2.2 ----
    /// Accent theme key (idea 5).
    #[serde(default = "d_theme")]
    pub theme: String,
    /// Idle auto-lock (idea 4). ON by default - he approved it in v2.2 after rejecting it once.
    #[serde(default = "d_true")]
    pub autolock: bool,
    /// note 23: ask "master or a custom password?" before locking (he can turn the question off).
    #[serde(default = "d_true")]
    pub ask_before_lock: bool,
    /// Idle minutes before the auto-lock fires (1/2/5/10).
    #[serde(default = "d_autolock_min")]
    pub autolock_min: u32,
    /// Quick-lock word (idea 6, option A): PBKDF2 salt + hash, never the word itself.
    #[serde(default)]
    pub quick_salt: String,
    #[serde(default)]
    pub quick_hash: String,
    /// Folder groups (idea 1).
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Stats screen (idea 7): last lock/unlock stamps and lock timing.
    #[serde(default)]
    pub last_lock_at: String,
    #[serde(default)]
    pub last_unlock_at: String,
    #[serde(default)]
    pub lock_ms_total: u64,
    #[serde(default)]
    pub lock_count: u64,
    /// note 9: "فتح بـ Safe" in Explorer's right-click menu (HKCU, no admin).
    #[serde(default = "d_true")]
    pub ctx_menu: bool,
}

fn d_theme() -> String { "cyan".to_string() }
fn d_autolock_min() -> u32 { 2 }

impl Default for AppState {
    fn default() -> Self {
        AppState {
            folders: Vec::new(),
            start_with_windows: false,
            start_minimized: true,
            password_set: false,
            prelock_check: true,
            prelock_ask: true,
            tray_state_icon: true,
            audit_alerts: false,
            ask_before_lock: true,
            vault_salt: String::new(),
            vault_wrapped: String::new(),
            vault_rec_salt: String::new(),
            vault_rec_wrapped: String::new(),
            attempts_seen: 0,
            theme: d_theme(),
            autolock: true,
            autolock_min: d_autolock_min(),
            quick_salt: String::new(),
            quick_hash: String::new(),
            groups: Vec::new(),
            last_lock_at: String::new(),
            last_unlock_at: String::new(),
            lock_ms_total: 0,
            lock_count: 0,
            ctx_menu: true,
        }
    }
}

// ---------- groups (v2.2, idea 1) ----------

pub fn new_group_id() -> String {
    use rand::RngCore;
    let mut b = [0u8; 5];
    rand::thread_rng().fill_bytes(&mut b);
    format!("g-{}", b.iter().map(|x| format!("{:02x}", x)).collect::<String>())
}

pub fn group_by_id<'a>(st: &'a AppState, id: &str) -> Option<&'a Group> {
    st.groups.iter().find(|g| g.id == id)
}

pub fn group_name(st: &AppState, id: &str) -> String {
    group_by_id(st, id).map(|g| g.name.clone()).unwrap_or_default()
}

/// Folders in a group, as indices into `st.folders`.
pub fn folders_in_group(st: &AppState, id: &str) -> Vec<usize> {
    st.folders
        .iter()
        .enumerate()
        .filter(|(_, f)| f.group_id.as_deref() == Some(id))
        .map(|(i, _)| i)
        .collect()
}

/// Create a group. The name must be non-empty and unique (case-insensitive).
pub fn add_group(st: &mut AppState, name: &str, color: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("الاسم فاضي".into());
    }
    if st.groups.iter().any(|g| g.name.eq_ignore_ascii_case(name)) {
        return Err("فيه جروب بنفس الاسم".into());
    }
    let id = new_group_id();
    st.groups.push(Group {
        id: id.clone(),
        name: name.to_string(),
        color: color.to_string(),
        has_pw: false,
        pw_salt: String::new(),
        pw_hash: String::new(),
        pw_enc: String::new(),
    });
    Ok(id)
}

/// Remove a group. This NEVER unlocks anything: the folders simply lose their group.
pub fn remove_group(st: &mut AppState, id: &str) {
    st.groups.retain(|g| g.id != id);
    for f in st.folders.iter_mut() {
        if f.group_id.as_deref() == Some(id) {
            f.group_id = None;
        }
    }
}

/// Put a folder in a group (None = take it out). An unknown group id is ignored.
pub fn set_folder_group(st: &mut AppState, idx: usize, group: Option<String>) {
    if let Some(g) = &group {
        if group_by_id(st, g).is_none() {
            return;
        }
    }
    if let Some(f) = st.folders.get_mut(idx) {
        f.group_id = group;
    }
}

// ---------- health check (v2.2, idea 8) ----------

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Health {
    /// The deny ACE is on the folder right now.
    pub deny: bool,
    /// The hidden attribute matches what the state recorded.
    pub hidden: bool,
    /// Safe's own hidden desktop.ini is in place (or no icon was asked for).
    pub ini: bool,
    /// The on-disk name matches the recorded decoy name.
    pub name: bool,
}

impl Health {
    pub fn ok(&self) -> bool {
        self.deny && self.hidden && self.ini && self.name
    }
    /// Which parts are off, for the log / the dialog.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut v = vec![];
        if !self.deny { v.push("القفل (الصلاحيات)"); }
        if !self.hidden { v.push("الإخفاء"); }
        if !self.ini { v.push("الأيقونة"); }
        if !self.name { v.push("الاسم"); }
        v
    }
}

/// Check one folder against what the state file says it should look like. Lock-only on the
/// repair side: this never offers to unlock anything.
pub fn folder_health(f: &FolderEntry) -> Health {
    if !folder_exists(&f.path) {
        return Health::default();
    }
    let deny = crate::protect::verify_protected(&f.path);
    let attrs = crate::protect::read_attrs(&f.path).unwrap_or(0);
    const ATTR_HIDDEN: u32 = 0x2;
    let hidden = if f.hidden { attrs & ATTR_HIDDEN != 0 } else { true };
    let ini = if f.fake_icon && crate::protect::supports_ini(&f.path) {
        crate::protect::desktop_ini_is_safe(&f.path)
    } else {
        true
    };
    let name = match &f.decoy_name {
        Some(d) => Path::new(&f.path)
            .file_name()
            .map(|n| n.to_string_lossy().eq_ignore_ascii_case(d))
            .unwrap_or(false),
        None => true,
    };
    Health { deny, hidden, ini, name }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    let d = match std::env::var("SAFE_DATA_DIR") {
        Ok(s) if !s.trim().is_empty() => PathBuf::from(s),
        _ => exe_dir().join("SafeData"),
    };
    let _ = fs::create_dir_all(d.join("acls"));
    let _ = fs::create_dir_all(d.join("ops"));
    let _ = fs::create_dir_all(d.join("icons"));
    d
}

pub fn state_path() -> PathBuf { data_dir().join("state.json") }

pub fn load_state() -> AppState {
    let p = state_path();
    match fs::read_to_string(&p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => AppState::default(),
    }
}

pub fn save_state(st: &AppState) -> std::io::Result<()> {
    let p = state_path();
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(st)?)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

pub fn normalize_path(p: &str) -> String {
    let t = p.trim().trim_matches('"');
    #[cfg(windows)]
    {
        let t = t.replace('/', "\\");
        let t = t.trim_end_matches('\\').to_string();
        if t.len() == 2 && t.ends_with(':') { format!("{}\\", t) } else { t }
    }
    #[cfg(not(windows))]
    {
        // Dev builds run on Linux: keep native separators so paths stay usable.
        t.trim_end_matches('/').to_string()
    }
}

/// What the startup check should do about a folder, given what the ACL says and what the state
/// file recorded. Lock-biased on purpose: a leftover lock is never removed without a password.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reconcile {
    /// ACL says locked, state says open: adopt it as locked (no passwordless unlock, ever).
    AdoptLocked,
    /// State says locked, ACL is open: offer to lock it again (never auto-unlock).
    OfferRelock,
    /// Nothing to do.
    Nothing,
}

pub fn reconcile_decision(denied: bool, recorded: bool) -> Reconcile {
    match (denied, recorded) {
        (true, false) => Reconcile::AdoptLocked,
        (false, true) => Reconcile::OfferRelock,
        _ => Reconcile::Nothing,
    }
}

pub fn folder_exists(p: &str) -> bool {
    Path::new(p).is_dir()
}

pub fn add_folder(st: &mut AppState, path: &str) -> Result<usize, String> {
    let path = normalize_path(path);
    if !folder_exists(&path) {
        return Err("missing".into());
    }
    let same = |a: &str| a.eq_ignore_ascii_case(&path);
    if st.folders.iter().any(|f| same(f.real_path()) || same(&f.path)) {
        return Err("duplicate".into());
    }
    st.folders.push(FolderEntry::new(path));
    Ok(st.folders.len() - 1)
}

/// Append a line to the events log (beside the app, inside SafeData).
pub fn log_event(kind: &str, detail: &str) {
    let line = format!(
        "[{}] {} {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        kind,
        detail
    );
    let p = data_dir().join("log.txt");
    let _ = fs::OpenOptions::new().create(true).append(true).open(&p).map(|mut f| {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    });
}

pub fn read_log() -> String {
    fs::read_to_string(data_dir().join("log.txt")).unwrap_or_default()
}

// ---------- attempts log (written by the elevated watcher, read by the UI) ----------

pub fn attempts_path() -> PathBuf { data_dir().join("attempts.log") }

pub fn read_attempts() -> Vec<String> {
    let s = fs::read_to_string(attempts_path()).unwrap_or_default();
    s.lines().map(|l| l.to_string()).collect()
}

pub fn append_attempt(line: &str) {
    let p = attempts_path();
    let _ = fs::OpenOptions::new().create(true).append(true).open(&p).map(|mut f| {
        use std::io::Write;
        let _ = f.write_all(format!("{}\n", line).as_bytes());
    });
}

/// Decoy names used when a folder is locked (idea 3).
const DECOYS: [&str; 8] = [
    "Windows Cache",
    "System Backups",
    "Media Cache",
    "Old Files",
    "Temp Data",
    "App Data Store",
    "Shared Cache",
    "Downloads Archive",
];

/// Pick a decoy name that does not collide inside `parent`.
pub fn make_decoy(parent: &Path, avoid: &str) -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    for _ in 0..40 {
        let base = DECOYS[rng.gen_range(0..DECOYS.len())];
        let cand = format!("{} {:02}", base, rng.gen_range(10..99));
        if cand.eq_ignore_ascii_case(avoid) { continue; }
        if !parent.join(&cand).exists() { return cand; }
    }
    format!("Cache {:04}", rng.gen_range(1000..9999))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_quotes_and_slashes() {
        assert_eq!(normalize_path("  \"x\"  "), "x");
        #[cfg(windows)]
        {
            assert_eq!(normalize_path("\"C:\\Data\\Secret\\\""), "C:\\Data\\Secret");
            assert_eq!(normalize_path("  C:\\Data/  "), "C:\\Data");
            assert_eq!(normalize_path("C:/a/b/"), "C:\\a\\b");
        }
        #[cfg(not(windows))]
        {
            assert_eq!(normalize_path("/tmp/a/b/"), "/tmp/a/b");
        }
    }

    #[test]
    fn add_folder_rejects_missing_and_dupes() {
        let dir = std::env::temp_dir().join("safe_test_add");
        let _ = fs::create_dir_all(&dir);
        let mut st = AppState::default();
        let p = dir.to_string_lossy().to_string();
        assert_eq!(add_folder(&mut st, &p).unwrap(), 0);
        assert_eq!(add_folder(&mut st, &p).unwrap_err(), "duplicate");
        assert_eq!(add_folder(&mut st, "C:\\nope\\nope").unwrap_err(), "missing");
        assert_eq!(st.folders[0].real_path(), p);
    }

    #[test]
    fn old_v1_state_loads_with_defaults() {
        let old = r#"{"folders":[{"path":"C:\\X","protected":true,"hidden":false,
            "added_at":"2026-11-29 00:05","acl_backup":null}],
            "start_with_windows":true,"start_minimized":true,"password_set":true}"#;
        let st: AppState = serde_json::from_str(old).unwrap();
        assert_eq!(st.folders.len(), 1);
        assert!(st.folders[0].protected);
        assert_eq!(st.folders[0].real_path(), "C:\\X");
        assert!(st.prelock_check && st.tray_state_icon && st.prelock_ask);
        assert!(st.folders[0].fake_icon && !st.folders[0].fake_name);
        assert!(!st.audit_alerts);
        assert_eq!(st.folders[0].pw_hash, "");
    }

    #[test]
    fn decoy_names_do_not_collide() {
        let dir = std::env::temp_dir().join("safe_test_decoy");
        let _ = fs::create_dir_all(&dir);
        let a = make_decoy(&dir, "Secret");
        let b = make_decoy(&dir, "Secret");
        assert_ne!(a, b);
        assert!(!a.eq_ignore_ascii_case("Secret"));
    }

    #[test]
    fn groups_are_single_source_of_truth() {
        let mut st = AppState::default();
        st.folders.push(FolderEntry::new("C:\\A".into()));
        st.folders.push(FolderEntry::new("C:\\B".into()));
        let id = add_group(&mut st, "شغل", "violet").unwrap();
        assert!(add_group(&mut st, "شغل", "cyan").is_err());
        assert!(add_group(&mut st, "  ", "cyan").is_err());
        set_folder_group(&mut st, 0, Some(id.clone()));
        set_folder_group(&mut st, 1, Some(id.clone()));
        assert_eq!(folders_in_group(&st, &id), vec![0, 1]);
        // removing the group keeps the folders, only the grouping goes
        remove_group(&mut st, &id);
        assert!(st.groups.is_empty());
        assert_eq!(st.folders.len(), 2);
        assert!(st.folders[0].group_id.is_none());
        // an unknown group id is ignored instead of leaving a dangling reference
        set_folder_group(&mut st, 0, Some("g-nope".into()));
        assert!(st.folders[0].group_id.is_none());
    }

    #[test]
    fn v22_state_defaults_and_old_file_loads() {
        let st = AppState::default();
        assert_eq!(st.theme, "cyan");
        assert!(st.autolock, "auto-lock is on by default in v2.2");
        assert_eq!(st.autolock_min, 2);
        assert!(st.quick_hash.is_empty());
        assert!(st.groups.is_empty());

        let old = r#"{"folders":[],"start_with_windows":false,"start_minimized":true,"password_set":true}"#;
        let st: AppState = serde_json::from_str(old).unwrap();
        assert_eq!(st.theme, "cyan");
        assert!(st.autolock && st.autolock_min == 2);
    }

    #[test]
    fn health_problems_are_named() {
        let h = Health { deny: false, hidden: true, ini: false, name: true };
        assert!(!h.ok());
        assert_eq!(h.problems().len(), 2);
        assert!(Health { deny: true, hidden: true, ini: true, name: true }.ok());
    }

    #[test]
    fn roundtrip_state() {
        let mut st = AppState::default();
        st.folders.push(FolderEntry::new("C:\\A".into()));
        st.folders[0].has_own_pw = true;
        st.vault_salt = "aa".into();
        let s = serde_json::to_string(&st).unwrap();
        let back: AppState = serde_json::from_str(&s).unwrap();
        assert_eq!(back.folders[0].has_own_pw, true);
        assert_eq!(back.vault_salt, "aa");
    }
}
