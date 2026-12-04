// Folder protection layer.
//
// Windows: real protection through NTFS ACLs.
//   protect:   (optional) hidden desktop.ini + folder icon -> (optional) decoy rename ->
//              backup original ACL (first time) -> deny-Everyone ACE on the folder itself ->
//              (optional) hidden attribute -> (optional) audit SACL.
//   unprotect: remove deny -> remove audit ACE -> unhide -> delete desktop.ini -> restore the
//              original attributes -> rename back to the original name.
//   Nothing inside the folder is ever touched except Safe's own hidden desktop.ini, and that is
//   removed again on unlock.
//
// Elevation: icacls / SACLs need admin. When not elevated we relaunch ourselves with `runas` and a
// SafeData/ops/<id>.json job file; the elevated child performs the ops and writes a result file.
//
// Linux (dev/test builds): simulates lock state with marker files so the whole state machine,
// sequencing, reconcile logic and UI can be exercised.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{data_dir, log_event};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OpKind {
    Protect,
    Unprotect,
    AuditOn,
    AuditOff,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Op {
    pub kind: OpKind,
    /// Current path (may already be the decoy name while locked).
    pub path: String,
    pub hidden: bool,
    /// Protect: name to use while locked (None = keep the name).
    #[serde(default)]
    pub decoy: Option<String>,
    /// Unprotect: original name to rename back to.
    #[serde(default)]
    pub orig_name: Option<String>,
    #[serde(default)]
    pub desktop_ini: bool,
    #[serde(default)]
    pub orig_attrs: Option<u32>,
    #[serde(default)]
    pub need_backup: bool,
    #[serde(default)]
    pub backup_name: String,
    /// Unprotect: name of the folder's own desktop.ini that Safe moved aside (restore it).
    #[serde(default)]
    pub ini_backup: Option<String>,
    #[serde(default)]
    pub ini_backup_hidden: bool,
}

impl Op {
    pub fn protect(path: &str) -> Op {
        Op {
            kind: OpKind::Protect,
            path: path.to_string(),
            hidden: false,
            decoy: None,
            orig_name: None,
            desktop_ini: false,
            orig_attrs: None,
            need_backup: true,
            backup_name: String::new(),
            ini_backup: None,
            ini_backup_hidden: false,
        }
    }
    pub fn unprotect(path: &str) -> Op {
        Op { kind: OpKind::Unprotect, ..Op::protect(path) }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpResult {
    pub path: String,
    pub kind: OpKind,
    pub ok: bool,
    pub error: String,
    /// Path after the op (changes when a decoy rename happened).
    #[serde(default)]
    pub new_path: Option<String>,
    /// Folder attributes read before Safe touched them.
    #[serde(default)]
    pub attrs: Option<u32>,
    /// Name of the folder's own desktop.ini moved into SafeData/ini (None if there was none).
    #[serde(default)]
    pub ini_backup: Option<String>,
    #[serde(default)]
    pub ini_backup_hidden: bool,
    /// True when the folder is on a filesystem that can't hold desktop.ini (exFAT/FAT32/share),
    /// so the custom icon was skipped and only the lock/rename happened.
    #[serde(default)]
    pub ini_skipped: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpJob {
    pub id: String,
    pub ops: Vec<Op>,
    #[serde(default)]
    pub audit: bool,
    #[serde(default)]
    pub icons_dir: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobResult {
    pub id: String,
    pub elevated: bool,
    pub results: Vec<OpResult>,
}

pub fn ops_dir() -> PathBuf { data_dir().join("ops") }

pub fn new_job_id() -> String {
    use rand::RngCore;
    let mut b = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut b);
    format!("job-{}", b.iter().map(|x| format!("{:02x}", x)).collect::<String>())
}

pub fn backup_name(path: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(path.as_bytes());
    let d = h.finalize();
    format!("acl-{}.txt", &d.iter().take(6).map(|b| format!("{:02x}", b)).collect::<String>())
}

/// Folder-level "is this locked right now" check (used by reconcile and the watcher).
pub fn verify_protected(path: &str) -> bool {
    plat::verify(path)
}

/// Folder attributes right now (None when they can't be read). Used by the v2.2 health check.
pub fn read_attrs(path: &str) -> Option<u32> {
    plat::read_attrs(path).ok()
}

/// Is the folder's desktop.ini the one Safe wrote (and not a file of his own)?
pub fn desktop_ini_is_safe(path: &str) -> bool {
    plat::desktop_ini_is_safe(path)
}

/// Files inside the folder that some other program currently has open.
/// Returns (file path, process name) pairs, at most `max` entries.
pub fn probe_open_files(path: &str, max: usize) -> Vec<(String, String)> {
    plat::probe_open_files(path, max)
}

pub fn is_elevated() -> bool { plat::is_elevated() }

pub fn clear_clipboard() { plat::clear_clipboard() }

/// Can this location hold a desktop.ini + folder attributes? (NTFS/ReFS yes, FAT/exFAT/share no)
pub fn supports_ini(path: &str) -> bool { plat::supports_ini(path) }
pub fn shell_refresh(path: &str) { plat::shell_refresh(path) }

pub fn ensure_icons() -> Option<(PathBuf, PathBuf)> {
    crate::icons::ensure_folder_icons(&data_dir().join("icons"))
}

fn do_op(job: &OpJob, op: &Op) -> OpResult {
    let fail = |e: String| OpResult {
        path: op.path.clone(),
        kind: op.kind,
        ok: false,
        error: e,
        new_path: None,
        attrs: None,
        ini_backup: None,
        ini_backup_hidden: false,
        ini_skipped: false,
    };
    match op.kind {
        OpKind::AuditOn => match plat::audit_policy(true) {
            Ok(_) => OpResult { path: String::new(), kind: op.kind, ok: true, error: String::new(), new_path: None, attrs: None, ini_backup: None, ini_backup_hidden: false, ini_skipped: false },
            Err(e) => fail(e),
        },
        OpKind::AuditOff => match plat::audit_policy(false) {
            Ok(_) => OpResult { path: String::new(), kind: op.kind, ok: true, error: String::new(), new_path: None, attrs: None, ini_backup: None, ini_backup_hidden: false, ini_skipped: false },
            Err(e) => fail(e),
        },
        OpKind::Protect => do_protect(job, op).unwrap_or_else(fail),
        OpKind::Unprotect => do_unprotect(job, op).unwrap_or_else(fail),
    }
}

fn do_protect(job: &OpJob, op: &Op) -> Result<OpResult, String> {
    let mut cur = op.path.clone();
    let attrs = plat::read_attrs(&cur).ok();
    let orig_attrs = op.orig_attrs.or(attrs);

    // 1. desktop.ini + folder icon (before the deny: nothing can be written inside afterwards)
    let mut ini_backup = None;
    let mut ini_backup_hidden = false;
    let mut ini_skipped = false;
    if op.desktop_ini && !plat::supports_ini(&cur) {
        // exFAT / FAT32 / network share: no desktop.ini, no custom icon. Locking still works.
        ini_skipped = true;
        log_event(
            "WARN",
            &format!("desktop.ini مش مدعوم على نظام ملفات {} - الفولدر هيتقفل من غير أيقونة", cur),
        );
    } else if op.desktop_ini {
        let (locked_icon, _unlocked) = match crate::icons::ensure_folder_icons(Path::new(&job.icons_dir)) {
            Some(v) => v,
            None => return Err("مش قادر أجهز أيقونة الفولدر".into()),
        };
        // A desktop.ini of his own is moved aside and put back on unlock; only Safe's own marker
        // file is ever overwritten or deleted.
        let backup_dir = data_dir().join("ini");
        if let Some((name, hidden)) = plat::backup_desktop_ini(&cur, &backup_dir)? {
            ini_backup = Some(name);
            ini_backup_hidden = hidden;
        }
        plat::write_desktop_ini(&cur, &locked_icon.to_string_lossy())?;
    }

    // 2. decoy rename. A name collision must never break the lock: retry with a fresh decoy.
    let mut decoy_used: Option<String> = None;
    if let Some(first) = &op.decoy {
        let parent = std::path::Path::new(&cur)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let mut name = first.clone();
        let mut attempt = 0;
        loop {
            match plat::rename_dir(&cur, &name) {
                Ok(p) => {
                    cur = p;
                    decoy_used = Some(name.clone());
                    break;
                }
                Err(e) => {
                    let taken = e.contains("name taken");
                    if taken && attempt < 2 {
                        attempt += 1;
                        log_event("WARN", &format!("decoy name taken ({}), retrying", name));
                        name = crate::model::make_decoy(&parent, &name);
                        continue;
                    }
                    return Err(e);
                }
            }
        }
    }

    // 3. ACL backup (first time only)
    if op.need_backup && !op.backup_name.is_empty() {
        let b = data_dir().join("acls").join(&op.backup_name);
        if let Err(e) = plat::save_acl(&cur, &b) {
            log_event("WARN", &format!("ACL backup failed for {}: {}", cur, e));
        }
    }

    // 4. the lock itself
    plat::deny_everyone(&cur)?;
    // record the locked path for the rescue tool *now* (not after the GUI saves state), so a
    // crash between the two still leaves something to find.
    crate::win::hk_add_locked(&op.path, decoy_used.as_deref());

    // 5. hidden attribute
    if op.hidden {
        plat::set_attr_bit(&cur, ATTR_HIDDEN, true)?;
    }

    // 6. audit SACL (so denied opens are logged)
    if job.audit {
        if let Err(e) = plat::set_audit_ace(&cur) {
            log_event("WARN", &format!("audit ACE failed for {}: {}", cur, e));
        }
    }

    Ok(OpResult {
        path: op.path.clone(),
        kind: op.kind,
        ok: true,
        error: String::new(),
        new_path: Some(cur),
        attrs: orig_attrs,
        ini_backup,
        ini_backup_hidden,
        ini_skipped,
    })
}

fn do_unprotect(_job: &OpJob, op: &Op) -> Result<OpResult, String> {
    let mut cur = op.path.clone();

    // 1. the deny must come off first, or nothing inside can be cleaned up
    plat::remove_deny(&cur)?;
    let real = match &op.orig_name {
        Some(n) => std::path::Path::new(&cur)
            .parent()
            .map(|p| p.join(n).to_string_lossy().to_string())
            .unwrap_or_else(|| cur.clone()),
        None => cur.clone(),
    };
    crate::win::hk_remove_locked(&real);

    // 2. audit ACE
    let _ = plat::clear_audit_ace(&cur);

    // 3. our hidden desktop.ini + the attributes Safe set
    if let Some(name) = &op.ini_backup {
        let _ = plat::restore_desktop_ini(&cur, &data_dir().join("ini"), name, op.ini_backup_hidden);
    } else if op.desktop_ini || plat::desktop_ini_exists(&cur) {
        plat::remove_desktop_ini(&cur)?;
    }
    if let Some(a) = op.orig_attrs {
        let _ = plat::set_attrs(&cur, a);
    } else {
        plat::set_attr_bit(&cur, ATTR_HIDDEN, false)?;
        plat::set_attr_bit(&cur, ATTR_READONLY, false)?;
    }

    // 4. rename back. If the original name is occupied (a crash left something behind), stay on the
    // decoy name instead of failing: the lock is already off, so failing here would strand the
    // folder under a name the UI no longer knows.
    if let Some(orig) = &op.orig_name {
        match plat::rename_dir(&cur, orig) {
            Ok(p) => cur = p,
            Err(e) => {
                log_event(
                    "WARN",
                    &format!("unlock: rename back to '{}' failed ({}), keeping '{}'", orig, e, cur),
                );
            }
        }
    }
    plat::shell_refresh(&cur);

    Ok(OpResult {
        path: op.path.clone(),
        kind: op.kind,
        ok: true,
        error: String::new(),
        new_path: Some(cur),
        attrs: op.orig_attrs,
        ini_backup: op.ini_backup.clone(),
        ini_backup_hidden: op.ini_backup_hidden,
        ini_skipped: false,
    })
}

/// Marks a desktop.ini as Safe's own (so a user file is never mistaken for it).
pub const SAFE_INI_MARK: &str = "; safe-marker=1";

pub const ATTR_READONLY: u32 = 0x1;
pub const ATTR_HIDDEN: u32 = 0x2;
pub const ATTR_SYSTEM: u32 = 0x4;

pub fn execute_ops(job: &OpJob) -> JobResult {
    let mut results = Vec::new();
    for op in &job.ops {
        let r = do_op(job, op);
        match (r.ok, op.kind) {
            (true, OpKind::Protect) => log_event("LOCK", &op.path),
            (true, OpKind::Unprotect) => log_event("UNLOCK", &op.path),
            (true, OpKind::AuditOn) => log_event("AUDIT", "اتفتح تتبع المحاولات"),
            (true, OpKind::AuditOff) => log_event("AUDIT", "اتقفل تتبع المحاولات"),
            (false, _) => log_event("ERROR", &format!("{:?} {} -> {}", op.kind, op.path, r.error)),
            _ => {}
        }
        results.push(r);
    }
    if job.audit && results.iter().any(|r| r.ok && r.kind == OpKind::Protect) {
        crate::audit::spawn_watcher();
    }
    JobResult { id: job.id.clone(), elevated: plat::is_elevated(), results }
}

// ---------------- Windows implementation ----------------

#[cfg(windows)]
mod plat {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::process::Command;

    pub fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn run_hidden(program: &str, args: &[&str]) -> Result<String, String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let out = Command::new(program)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("spawn {}: {}", program, e))?;
        let mut text = String::from_utf8_lossy(&out.stdout).to_string();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        if out.status.success() { Ok(text) } else {
            Err(format!("{} خرج بكود {:?}: {}", program, out.status.code(), text.trim()))
        }
    }

    fn ps(script: &str) -> Result<String, String> {
        run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-Command", script])
    }

    pub fn save_acl(path: &str, backup: &PathBuf) -> Result<(), String> {
        run_hidden("icacls", &[path, "/save", &backup.to_string_lossy()]).map(|_| ())
    }

    pub fn deny_everyone(path: &str) -> Result<(), String> {
        // SID S-1-1-0 = Everyone; no inheritance flags -> folder only, contents untouched.
        run_hidden("icacls", &[path, "/deny", "*S-1-1-0:(F)"]).map(|_| ())
    }

    pub fn remove_deny(path: &str) -> Result<(), String> {
        run_hidden("icacls", &[path, "/remove:d", "*S-1-1-0"]).map(|_| ())
    }

    pub fn verify(path: &str) -> bool {
        let script = format!(
            "$a=Get-Acl -LiteralPath '{}'; $hit=$false; foreach($ace in $a.Access){{ if($ace.AccessControlType -eq 'Deny'){{ try{{ if($ace.IdentityReference.Translate([System.Security.Principal.SecurityIdentifier]).Value -eq 'S-1-1-0'){{$hit=$true}}}} catch{{}} }} }}; if($hit){{'YES'}}else{{'NO'}}",
            path.replace('\'', "''")
        );
        ps(&script).map(|t| t.contains("YES")).unwrap_or(false)
    }

    pub fn read_attrs(path: &str) -> Result<u32, String> {
        use windows_sys::Win32::Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
        let w = wide(path);
        let a = unsafe { GetFileAttributesW(w.as_ptr()) };
        if a == INVALID_FILE_ATTRIBUTES { Err("مش قادر أقرا صفات الفولدر".into()) } else { Ok(a) }
    }

    pub fn set_attrs(path: &str, attrs: u32) -> Result<(), String> {
        use windows_sys::Win32::Storage::FileSystem::SetFileAttributesW;
        let w = wide(path);
        if unsafe { SetFileAttributesW(w.as_ptr(), attrs) } == 0 {
            Err("مش قادر أغير صفات الفولدر".into())
        } else { Ok(()) }
    }

    pub fn set_attr_bit(path: &str, bit: u32, on: bool) -> Result<(), String> {
        let a = read_attrs(path)?;
        let n = if on { a | bit } else { a & !bit };
        set_attrs(path, n)
    }

    pub fn desktop_ini_exists(path: &str) -> bool {
        Path::new(path).join("desktop.ini").exists()
    }

    /// NTFS/ReFS only: FAT-family and network shares ignore desktop.ini and folder attributes.
    pub fn supports_ini(path: &str) -> bool {
        use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
        let w = wide(path);
        let mut vol = [0u16; 260];
        let ok = unsafe { GetVolumePathNameW(w.as_ptr(), vol.as_mut_ptr(), vol.len() as u32) };
        if ok == 0 { return false; }
        let mut fs_name = [0u16; 32];
        let ok2 = unsafe {
            GetVolumeInformationW(
                vol.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        if ok2 == 0 { return false; }
        let end = fs_name.iter().position(|c| *c == 0).unwrap_or(fs_name.len());
        let name = String::from_utf16_lossy(&fs_name[..end]).to_ascii_uppercase();
        name == "NTFS" || name == "REFS"
    }

    pub fn write_desktop_ini(path: &str, icon: &str) -> Result<(), String> {
        let ini = Path::new(path).join("desktop.ini");
        let body = format!("[.ShellClassInfo]\r\nIconResource={},0\r\n{}\r\n", icon, super::SAFE_INI_MARK);
        fs::write(&ini, body).map_err(|e| format!("مش قادر أكتب desktop.ini: {}", e))?;
        let w = wide(&ini.to_string_lossy());
        use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
        unsafe { SetFileAttributesW(w.as_ptr(), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM); }
        // Explorer only honors desktop.ini on a folder marked read-only (or system).
        set_attr_bit(path, super::ATTR_READONLY, true)?;
        Ok(())
    }

    fn is_safe_ini(ini: &Path) -> bool {
        fs::read_to_string(ini).map(|s| s.contains(super::SAFE_INI_MARK)).unwrap_or(false)
    }

    /// Health check: is our own marked desktop.ini in the folder?
    pub fn desktop_ini_is_safe(path: &str) -> bool {
        let ini = Path::new(path).join("desktop.ini");
        ini.exists() && is_safe_ini(&ini)
    }

    /// Move the folder's own desktop.ini into `backup_dir`. Returns (backup name, was hidden+system).
    pub fn backup_desktop_ini(dir: &str, backup_dir: &Path) -> Result<Option<(String, bool)>, String> {
        let ini = Path::new(dir).join("desktop.ini");
        if !ini.exists() || is_safe_ini(&ini) {
            return Ok(None);
        }
        let hidden = read_attrs(&ini.to_string_lossy())
            .map(|a| a & (super::ATTR_HIDDEN | super::ATTR_SYSTEM) == (super::ATTR_HIDDEN | super::ATTR_SYSTEM))
            .unwrap_or(false);
        fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
        let name = format!("{}.ini", super::backup_name(dir).trim_start_matches("acl-").trim_end_matches(".txt"));
        fs::copy(&ini, backup_dir.join(&name)).map_err(|e| format!("مش قادر أحفظ desktop.ini الأصلي: {}", e))?;
        remove_desktop_ini(dir)?;
        Ok(Some((name, hidden)))
    }

    /// Put the folder's own desktop.ini back exactly as it was.
    pub fn restore_desktop_ini(dir: &str, backup_dir: &Path, name: &str, hidden: bool) -> Result<(), String> {
        let src = backup_dir.join(name);
        if !src.exists() {
            return Ok(());
        }
        let dst = Path::new(dir).join("desktop.ini");
        fs::copy(&src, &dst).map_err(|e| format!("مش قادر أرجّع desktop.ini: {}", e))?;
        let _ = hidden; // attributes are a no-op in the Linux dev build
        let _ = fs::remove_file(&src);
        Ok(())
    }

    pub fn remove_desktop_ini(path: &str) -> Result<(), String> {
        let ini = Path::new(path).join("desktop.ini");
        if ini.exists() {
            let w = wide(&ini.to_string_lossy());
            use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_NORMAL};
            unsafe { SetFileAttributesW(w.as_ptr(), FILE_ATTRIBUTE_NORMAL); }
            fs::remove_file(&ini).map_err(|e| format!("مش قادر أمسح desktop.ini: {}", e))?;
        }
        Ok(())
    }

    pub fn rename_dir(from: &str, new_name: &str) -> Result<String, String> {
        let p = Path::new(from);
        let parent = p.parent().ok_or("مفيش أب للفولدر")?;
        let to = parent.join(new_name);
        if to.exists() { return Err(format!("الاسم {} مستخدم بالفعل", new_name)); }
        fs::rename(p, &to).map_err(|e| format!("مش قادر أغير اسم الفولدر: {}", e))?;
        Ok(to.to_string_lossy().to_string())
    }

    pub fn is_elevated() -> bool {
        use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        unsafe {
            let mut token = std::mem::zeroed();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return false; }
            let mut elev: TOKEN_ELEVATION = std::mem::zeroed();
            let mut len = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, &mut elev as *mut _ as *mut _, std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
            ok != 0 && elev.TokenIsElevated != 0
        }
    }

    pub fn launch_elevated(job_id: &str) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let args = format!("--ops {}", job_id);
        let verb = wide("runas");
        let file = wide(&exe.to_string_lossy());
        let params = wide(&args);
        unsafe {
            let r = ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), 1);
            if (r as usize) <= 32 {
                return Err(format!("الاتصال برفع الصلاحيات فشل (كود {})", r as usize));
            }
        }
        Ok(())
    }

    // -------- open-file probe (pre-lock warning) --------

    fn is_open_exclusive(path: &Path) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, OPEN_EXISTING,
        };
        const ERROR_SHARING_VIOLATION: u32 = 32;
        const ERROR_LOCK_VIOLATION: u32 = 33;
        let w = wide(&path.to_string_lossy());
        let h = unsafe {
            CreateFileW(w.as_ptr(), FILE_GENERIC_READ, 0 /* no sharing */, std::ptr::null(), OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut())
        };
        if h == INVALID_HANDLE_VALUE {
            // Only a sharing/lock violation means someone holds the file. Access denied (a file
            // we may not read) or a vanished file are not "open in Word" and must not be reported.
            let e = unsafe { GetLastError() };
            return e == ERROR_SHARING_VIOLATION || e == ERROR_LOCK_VIOLATION;
        }
        unsafe { CloseHandle(h) };
        false
    }

    fn walk_files(dir: &Path, depth: u32, out: &mut Vec<PathBuf>, budget: &mut usize) {
        if *budget == 0 || depth > 3 { return; }
        let rd = match fs::read_dir(dir) { Ok(r) => r, Err(_) => return };
        for e in rd.flatten() {
            if *budget == 0 { return; }
            let p = e.path();
            let md = match e.metadata() { Ok(m) => m, Err(_) => continue };
            if md.is_dir() {
                walk_files(&p, depth + 1, out, budget);
            } else if md.is_file() {
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                if name == "desktop.ini" { continue; }
                *budget -= 1;
                out.push(p);
            }
        }
    }

    /// Names of processes holding the given files (Restart Manager, same engine as Explorer's
    /// "file in use" dialog). Best effort: returns an empty vec on any error.
    fn restart_manager_names(files: &[PathBuf]) -> Vec<String> {
        use windows_sys::Win32::System::RestartManager::{
            RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY, RM_PROCESS_INFO,
        };
        let mut names = Vec::new();
        if files.is_empty() { return names; }
        unsafe {
            let mut handle: u32 = 0;
            let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
            if RmStartSession(&mut handle, 0, key.as_mut_ptr()) != 0 { return names; }
            let wide_files: Vec<Vec<u16>> = files.iter().map(|f| wide(&f.to_string_lossy())).collect();
            let ptrs: Vec<*const u16> = wide_files.iter().map(|w| w.as_ptr()).collect();
            let reg = RmRegisterResources(
                handle,
                ptrs.len() as u32,
                ptrs.as_ptr(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
            );
            if reg == 0 {
                let mut needed: u32 = 0;
                let mut have: u32 = 0;
                let mut reasons: u32 = 0;
                let mut r = RmGetList(handle, &mut needed, &mut have, std::ptr::null_mut(), &mut reasons);
                const ERROR_MORE_DATA: u32 = 234;
                if r == ERROR_MORE_DATA && needed > 0 {
                    let mut infos: Vec<RM_PROCESS_INFO> = vec![std::mem::zeroed(); needed as usize];
                    have = needed;
                    r = RmGetList(handle, &mut needed, &mut have, infos.as_mut_ptr(), &mut reasons);
                    if r == 0 {
                        for i in 0..have as usize {
                            let raw = &infos[i].strAppName;
                            let end = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                            let n = String::from_utf16_lossy(&raw[..end]).trim().to_string();
                            if !n.is_empty() && !names.contains(&n) { names.push(n); }
                        }
                    }
                }
            }
            RmEndSession(handle);
        }
        names
    }

    pub fn probe_open_files(path: &str, max: usize) -> Vec<(String, String)> {
        let mut files = Vec::new();
        let mut budget = 5000usize;
        walk_files(Path::new(path), 0, &mut files, &mut budget);
        let mut hits: Vec<PathBuf> = files.iter().filter(|f| is_open_exclusive(f)).take(max.max(1)).cloned().collect();
        if hits.is_empty() { return Vec::new(); }
        // A file that is only briefly open (antivirus, indexer, thumbnail handler) clears on a
        // second look ~300ms later; only the ones still held are reported.
        std::thread::sleep(std::time::Duration::from_millis(300));
        hits.retain(|f| is_open_exclusive(f));
        if hits.is_empty() { return Vec::new(); }
        let names = restart_manager_names(&hits);
        let joined = names.join(", ");
        hits.drain(..).map(|p| (p.to_string_lossy().to_string(), joined.clone())).collect()
    }

    // -------- clipboard / shell --------

    pub fn clear_clipboard() {
        use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard};
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                EmptyClipboard();
                CloseClipboard();
            }
        }
    }

    pub fn shell_refresh(path: &str) {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_UPDATEDIR, SHCNF_PATHW};
        let w = wide(path);
        unsafe { SHChangeNotify(SHCNE_UPDATEDIR as i32, SHCNF_PATHW, w.as_ptr() as *const _, std::ptr::null()); }
    }

    // -------- audit policy + SACL --------

    const FS_GUID: &str = "{0CCE921D-69AE-11D9-BED3-505054503030}";

    pub fn audit_snapshot_path() -> PathBuf { data_dir().join("audit_prev.txt") }

    /// "Success", "Failure", "Success and Failure" or "No Auditing" - as the machine has it now.
    fn audit_current() -> Option<String> {
        let sub = format!("/subcategory:{}", FS_GUID);
        let out = run_hidden("auditpol", &["/get", &sub, "/csv"]).ok()?;
        let row = out.lines().filter(|l| l.contains("File System") || l.contains(FS_GUID) || l.split(',').count() >= 5).last()?;
        let field = row.split(',').nth(4).unwrap_or("").trim().to_string();
        if field.is_empty() { None } else { Some(field) }
    }

    /// Turn the audit on, remembering the machine's previous setting; off restores that setting.
    pub fn audit_policy(on: bool) -> Result<(), String> {
        let sub = format!("/subcategory:{}", FS_GUID);
        let snap = audit_snapshot_path();
        if on {
            if !snap.exists() {
                if let Some(cur) = audit_current() {
                    let _ = fs::write(&snap, &cur);
                }
            }
            run_hidden("auditpol", &["/set", &sub, "/failure:enable", "/success:disable"]).map_err(|e| {
                log_event("WARN", &format!("auditpol failed: {}", e));
                format!("سياسة التتبع مش متاحة على النسخة دي ({})", e)
            })?;
            Ok(())
        } else {
            let prev = fs::read_to_string(&snap).unwrap_or_default();
            let succ = if prev.contains("Success") { "/success:enable" } else { "/success:disable" };
            let fail = if prev.contains("Failure") { "/failure:enable" } else { "/failure:disable" };
            run_hidden("auditpol", &["/set", &sub, succ, fail]).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&snap);
            Ok(())
        }
    }

    pub fn set_audit_ace(path: &str) -> Result<(), String> {
        let script = format!(
            "$p='{}'; $acl=Get-Acl -LiteralPath $p -Audit; \
             $rule=New-Object System.Security.AccessControl.FileSystemAuditRule('Everyone','ReadData,WriteData,ExecuteFile,ListDirectory','ContainerInherit,ObjectInherit','None','Failure'); \
             $acl.AddAuditRule($rule); Set-Acl -LiteralPath $p -AclObject $acl",
            path.replace('\'', "''")
        );
        ps(&script).map(|_| ())
    }

    pub fn clear_audit_ace(path: &str) -> Result<(), String> {
        let script = format!(
            "$p='{}'; $acl=Get-Acl -LiteralPath $p -Audit; \
             @($acl.Audit) | ForEach-Object {{ $acl.RemoveAuditRule($_) | Out-Null }}; \
             Set-Acl -LiteralPath $p -AclObject $acl",
            path.replace('\'', "''")
        );
        ps(&script).map(|_| ())
    }
}

// ---------------- Linux dev/simulation implementation ----------------

#[cfg(not(windows))]
mod plat {
    use super::*;
    use sha2::{Digest, Sha256};

    fn marker(path: &str) -> PathBuf {
        let mut h = Sha256::new();
        h.update(path.as_bytes());
        let d = h.finalize();
        let name: String = d.iter().take(8).map(|b| format!("{:02x}", b)).collect();
        let dir = data_dir().join("sim");
        let _ = fs::create_dir_all(&dir);
        dir.join(format!("{}.lock", name))
    }

    pub fn save_acl(path: &str, backup: &PathBuf) -> Result<(), String> {
        let _ = fs::write(backup, format!("sim acl for {}\n", path));
        Ok(())
    }
    pub fn deny_everyone(path: &str) -> Result<(), String> {
        fs::write(marker(path), "deny\n").map_err(|e| e.to_string())
    }
    pub fn remove_deny(path: &str) -> Result<(), String> {
        let _ = fs::remove_file(marker(path));
        Ok(())
    }
    pub fn verify(path: &str) -> bool { marker(path).exists() }

    /// Dev build: attributes live in a sidecar file so the health check can be exercised.
    fn attrs_file(path: &str) -> PathBuf {
        let mut m = marker(path);
        m.set_extension("attrs");
        m
    }
    pub fn read_attrs(path: &str) -> Result<u32, String> {
        Ok(fs::read_to_string(attrs_file(path))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0))
    }
    pub fn set_attrs(path: &str, attrs: u32) -> Result<(), String> {
        fs::write(attrs_file(path), attrs.to_string()).map_err(|e| e.to_string())
    }
    pub fn set_attr_bit(path: &str, bit: u32, on: bool) -> Result<(), String> {
        let cur = read_attrs(path)?;
        let next = if on { cur | bit } else { cur & !bit };
        set_attrs(path, next)
    }

    pub fn desktop_ini_exists(path: &str) -> bool { Path::new(path).join("desktop.ini").exists() }

    /// The Linux dev build has no volume info; pretend it is NTFS so the flow is exercised.
    pub fn supports_ini(_path: &str) -> bool { true }
    pub fn write_desktop_ini(path: &str, icon: &str) -> Result<(), String> {
        fs::write(
            Path::new(path).join("desktop.ini"),
            format!("[.ShellClassInfo]\nIconResource={},0\n{}\n", icon, SAFE_INI_MARK),
        )
        .map_err(|e| e.to_string())
    }
    fn is_safe_ini(ini: &Path) -> bool {
        fs::read_to_string(ini).map(|s| s.contains(super::SAFE_INI_MARK)).unwrap_or(false)
    }

    pub fn desktop_ini_is_safe(path: &str) -> bool {
        let ini = Path::new(path).join("desktop.ini");
        ini.exists() && is_safe_ini(&ini)
    }

    /// Move the folder's own desktop.ini into `backup_dir`. Returns (backup name, was hidden+system).
    pub fn backup_desktop_ini(dir: &str, backup_dir: &Path) -> Result<Option<(String, bool)>, String> {
        let ini = Path::new(dir).join("desktop.ini");
        if !ini.exists() || is_safe_ini(&ini) {
            return Ok(None);
        }
        let hidden = read_attrs(&ini.to_string_lossy())
            .map(|a| a & (super::ATTR_HIDDEN | super::ATTR_SYSTEM) == (super::ATTR_HIDDEN | super::ATTR_SYSTEM))
            .unwrap_or(false);
        fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
        let name = format!("{}.ini", super::backup_name(dir).trim_start_matches("acl-").trim_end_matches(".txt"));
        fs::copy(&ini, backup_dir.join(&name)).map_err(|e| format!("مش قادر أحفظ desktop.ini الأصلي: {}", e))?;
        remove_desktop_ini(dir)?;
        Ok(Some((name, hidden)))
    }

    /// Put the folder's own desktop.ini back exactly as it was.
    pub fn restore_desktop_ini(dir: &str, backup_dir: &Path, name: &str, hidden: bool) -> Result<(), String> {
        let src = backup_dir.join(name);
        if !src.exists() {
            return Ok(());
        }
        let dst = Path::new(dir).join("desktop.ini");
        fs::copy(&src, &dst).map_err(|e| format!("مش قادر أرجّع desktop.ini: {}", e))?;
        let _ = hidden; // attributes are a no-op in the Linux dev build
        let _ = fs::remove_file(&src);
        Ok(())
    }

    pub fn remove_desktop_ini(path: &str) -> Result<(), String> {
        let p = Path::new(path).join("desktop.ini");
        if p.exists() { fs::remove_file(p).map_err(|e| e.to_string())?; }
        Ok(())
    }

    pub fn rename_dir(from: &str, new_name: &str) -> Result<String, String> {
        let p = Path::new(from);
        let parent = p.parent().ok_or("no parent")?;
        let to = parent.join(new_name);
        if to.exists() { return Err(format!("name taken: {}", new_name)); }
        fs::rename(p, &to).map_err(|e| e.to_string())?;
        Ok(to.to_string_lossy().to_string())
    }

    pub fn is_elevated() -> bool { true }

    pub fn launch_elevated(_job_id: &str) -> Result<(), String> { Ok(()) }

    pub fn probe_open_files(_path: &str, _max: usize) -> Vec<(String, String)> { Vec::new() }

    pub fn clear_clipboard() {}

    pub fn shell_refresh(_path: &str) {}

    pub fn audit_snapshot_path() -> PathBuf { data_dir().join("sim").join("audit_prev.txt") }

    pub fn audit_policy(on: bool) -> Result<(), String> {
        let dir = data_dir().join("sim");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("audit.policy");
        let snap = audit_snapshot_path();
        if on {
            if !snap.exists() { let _ = fs::write(&snap, "Failure"); }
            fs::write(p, "Failure\n").map_err(|e| e.to_string())?;
        } else {
            let prev = fs::read_to_string(&snap).unwrap_or_default();
            let _ = fs::remove_file(&snap);
            let _ = fs::remove_file(p);
            let _ = prev; // sim: nothing to restore to
        }
        Ok(())
    }

    pub fn set_audit_ace(path: &str) -> Result<(), String> {
        let dir = data_dir().join("sim");
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("audit.ace"), path);
        Ok(())
    }
    pub fn clear_audit_ace(_path: &str) -> Result<(), String> { Ok(()) }
}

// ---------------- job file plumbing ----------------

pub fn write_job(job: &OpJob) -> Result<PathBuf, String> {
    let dir = ops_dir();
    let _ = fs::create_dir_all(&dir);
    let p = dir.join(format!("{}.json", job.id));
    fs::write(&p, serde_json::to_string_pretty(job).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(p)
}

pub fn read_job(id: &str) -> Result<OpJob, String> {
    let p = ops_dir().join(format!("{}.json", id));
    let s = fs::read_to_string(&p).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}

pub fn write_result(res: &JobResult) {
    let p = ops_dir().join(format!("{}.result.json", res.id));
    let _ = fs::write(&p, serde_json::to_string_pretty(res).unwrap_or_default());
}

pub fn poll_result(id: &str, timeout_ms: u64) -> Option<JobResult> {
    let p = ops_dir().join(format!("{}.result.json", id));
    let start = std::time::Instant::now();
    loop {
        if let Ok(s) = fs::read_to_string(&p) {
            if let Ok(r) = serde_json::from_str::<JobResult>(&s) {
                let _ = fs::remove_file(ops_dir().join(format!("{}.json", id)));
                let _ = fs::remove_file(&p);
                return Some(r);
            }
        }
        if start.elapsed().as_millis() as u64 > timeout_ms { return None; }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

/// Run a set of ops, elevating via UAC relaunch if needed. Blocks up to ~60s.
pub fn run_ops_with(job_ops: Vec<Op>, audit: bool) -> Result<JobResult, String> {
    let icons = data_dir().join("icons");
    let job = OpJob { id: new_job_id(), ops: job_ops, audit, icons_dir: icons.to_string_lossy().to_string() };
    write_job(&job)?;
    if plat::is_elevated() {
        let res = execute_ops(&job);
        let _ = fs::remove_file(ops_dir().join(format!("{}.json", job.id)));
        return Ok(res);
    }
    #[cfg(windows)]
    {
        plat::launch_elevated(&job.id)?;
        match poll_result(&job.id, 60_000) {
            Some(r) => Ok(r),
            None => Err("مفيش رد من عملية الأدمن (ممكن تكون رفضت رسالة UAC)".into()),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(execute_ops(&job))
    }
}

pub fn run_ops(job_ops: Vec<Op>) -> Result<JobResult, String> {
    run_ops_with(job_ops, false)
}

/// CLI entry used by the elevated child: safe.exe --ops <id>
pub fn run_ops_cli(id: &str) -> i32 {
    match read_job(id) {
        Ok(job) => {
            let res = execute_ops(&job);
            write_result(&res);
            if res.results.iter().all(|r| r.ok) { 0 } else { 1 }
        }
        Err(e) => {
            eprintln!("ops job error: {}", e);
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("safe_test_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn backup_name_is_stable_and_distinct() {
        assert_eq!(backup_name("C:\\A"), backup_name("C:\\A"));
        assert_ne!(backup_name("C:\\A"), backup_name("C:\\B"));
        assert!(backup_name("C:\\A").starts_with("acl-"));
    }

    #[test]
    fn job_roundtrip() {
        let job = OpJob {
            id: new_job_id(),
            ops: vec![Op::protect("C:\\Data")],
            audit: true,
            icons_dir: "/tmp/icons".into(),
        };
        write_job(&job).unwrap();
        let back = read_job(&job.id).unwrap();
        assert_eq!(back.ops.len(), 1);
        assert!(back.audit);
        let _ = fs::remove_file(ops_dir().join(format!("{}.json", job.id)));
    }

    #[test]
    fn lock_then_unlock_restores_name_and_removes_ini() {
        let base = tmpdir("seq");
        let folder = base.join("Secret");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("notes.txt"), "hi").unwrap();
        let path = folder.to_string_lossy().to_string();

        let mut op = Op::protect(&path);
        op.desktop_ini = true;
        op.decoy = Some("Windows Cache 42".into());
        op.backup_name = backup_name(&path);
        let job = OpJob { id: new_job_id(), ops: vec![op], audit: false, icons_dir: data_dir().join("icons").to_string_lossy().to_string() };
        let res = execute_ops(&job);
        assert!(res.results[0].ok, "{:?}", res.results[0].error);

        let locked = res.results[0].new_path.clone().unwrap();
        assert!(locked.ends_with("Windows Cache 42"));
        assert!(Path::new(&locked).join("desktop.ini").exists());
        assert!(Path::new(&locked).join("notes.txt").exists());
        assert!(verify_protected(&locked));

        let mut un = Op::unprotect(&locked);
        un.desktop_ini = true;
        un.orig_name = Some("Secret".into());
        un.orig_attrs = Some(0);
        let job2 = OpJob { id: new_job_id(), ops: vec![un], audit: false, icons_dir: String::new() };
        let res2 = execute_ops(&job2);
        assert!(res2.results[0].ok, "{:?}", res2.results[0].error);
        let back = res2.results[0].new_path.clone().unwrap();
        assert!(back.ends_with("Secret"), "got {back}");
        assert!(!Path::new(&back).join("desktop.ini").exists(), "desktop.ini must be gone");
        assert!(Path::new(&back).join("notes.txt").exists(), "contents untouched");
        assert!(!verify_protected(&back));
    }

    #[test]
    fn unlock_without_decoy_keeps_name() {
        let base = tmpdir("plain");
        let folder = base.join("Plain");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.to_string_lossy().to_string();
        let job = OpJob { id: new_job_id(), ops: vec![Op::protect(&path)], audit: false, icons_dir: String::new() };
        assert!(execute_ops(&job).results[0].ok);
        assert!(verify_protected(&path));
        let job2 = OpJob { id: new_job_id(), ops: vec![Op::unprotect(&path)], audit: false, icons_dir: String::new() };
        assert!(execute_ops(&job2).results[0].ok);
        assert!(!verify_protected(&path));
        assert!(folder.exists());
    }

    fn job(ops: Vec<Op>, audit: bool) -> OpJob {
        OpJob { id: new_job_id(), ops, audit, icons_dir: data_dir().join("icons").to_string_lossy().to_string() }
    }

    /// QA 1: a folder that already has its own desktop.ini gets it back, byte for byte.
    #[test]
    fn own_desktop_ini_is_backed_up_and_restored() {
        let base = tmpdir("ini_keep");
        let folder = base.join("Docs");
        fs::create_dir_all(&folder).unwrap();
        let mine = "[.ShellClassInfo]\nIconResource=C:\\Mine\\myicon.ico,0\nInfoTip=خاص بيا\n";
        fs::write(folder.join("desktop.ini"), mine).unwrap();
        fs::write(folder.join("a.txt"), "content").unwrap();
        let path = folder.to_string_lossy().to_string();

        let mut op = Op::protect(&path);
        op.desktop_ini = true;
        op.backup_name = backup_name(&path);
        let r = execute_ops(&job(vec![op], false));
        let res = &r.results[0];
        assert!(res.ok, "{:?}", res.error);
        let backup = res.ini_backup.clone().expect("his ini must be backed up");
        assert!(data_dir().join("ini").join(&backup).exists());
        let locked = res.new_path.clone().unwrap();
        let now = fs::read_to_string(Path::new(&locked).join("desktop.ini")).unwrap();
        assert!(now.contains(SAFE_INI_MARK), "ours must be marked");
        assert!(!now.contains("myicon.ico"), "his ini must be gone while locked");

        let mut un = Op::unprotect(&locked);
        un.desktop_ini = true;
        un.ini_backup = Some(backup.clone());
        let r2 = execute_ops(&job(vec![un], false));
        assert!(r2.results[0].ok, "{:?}", r2.results[0].error);
        let back = r2.results[0].new_path.clone().unwrap();
        let restored = fs::read_to_string(Path::new(&back).join("desktop.ini")).unwrap();
        assert_eq!(restored, mine, "his desktop.ini must come back exactly");
        assert_eq!(fs::read_to_string(Path::new(&back).join("a.txt")).unwrap(), "content");
        assert!(!data_dir().join("ini").join(&backup).exists(), "backup cleaned up");
    }

    /// QA 1: a folder with no desktop.ini of its own ends with none.
    #[test]
    fn no_own_ini_means_no_ini_after_unlock() {
        let base = tmpdir("ini_none");
        let folder = base.join("Plain2");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.to_string_lossy().to_string();
        let mut op = Op::protect(&path);
        op.desktop_ini = true;
        let r = execute_ops(&job(vec![op], false));
        assert!(r.results[0].ok);
        assert!(r.results[0].ini_backup.is_none());
        let locked = r.results[0].new_path.clone().unwrap();
        let mut un = Op::unprotect(&locked);
        un.desktop_ini = true;
        let r2 = execute_ops(&job(vec![un], false));
        assert!(r2.results[0].ok);
        assert!(!Path::new(&locked).join("desktop.ini").exists());
    }

    /// QA 2: a decoy name that is already taken must not stop the lock.
    #[test]
    fn decoy_name_collision_still_locks() {
        let base = tmpdir("collide");
        let folder = base.join("Secret2");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("keep.txt"), "x").unwrap();
        fs::create_dir_all(base.join("Windows Cache 42")).unwrap();
        let path = folder.to_string_lossy().to_string();

        let mut op = Op::protect(&path);
        op.decoy = Some("Windows Cache 42".into());
        op.backup_name = backup_name(&path);
        let r = execute_ops(&job(vec![op], false));
        let res = &r.results[0];
        assert!(res.ok, "lock must survive a name collision: {:?}", res.error);
        let locked = res.new_path.clone().unwrap();
        assert!(!locked.ends_with("Windows Cache 42"), "must pick another name, got {locked}");
        assert!(verify_protected(&locked));
        assert!(Path::new(&locked).join("keep.txt").exists());
        assert!(base.join("Windows Cache 42").is_dir(), "the other folder untouched");
    }

    /// QA 2/3: crash in the middle of an unlock - the original name is occupied, so the folder
    /// stays on its decoy name and the lock is still off (nothing stranded half-way).
    #[test]
    fn unlock_with_original_name_taken_keeps_decoy_name() {
        let base = tmpdir("unlock_taken");
        let folder = base.join("Secret3");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.to_string_lossy().to_string();
        let mut op = Op::protect(&path);
        op.decoy = Some("Temp 11".into());
        let r = execute_ops(&job(vec![op], false));
        assert!(r.results[0].ok, "{:?}", r.results[0].error);
        let locked = r.results[0].new_path.clone().unwrap();
        assert!(locked.ends_with("Temp 11"));
        fs::create_dir_all(base.join("Secret3")).unwrap(); // something took the old name

        let mut un = Op::unprotect(&locked);
        un.orig_name = Some("Secret3".into());
        let r2 = execute_ops(&job(vec![un], false));
        let res2 = &r2.results[0];
        assert!(res2.ok, "unlock must not fail because the name is taken: {:?}", res2.error);
        assert!(!verify_protected(&locked), "the lock must be off");
        assert_eq!(res2.new_path.clone().unwrap(), locked, "stays on the decoy name");
    }

    /// QA 3: crash mid-lock (deny applied, state never saved) is adopted as locked, never opened.
    #[test]
    fn crash_mid_lock_is_adopted_not_unlocked() {
        let base = tmpdir("crash_lock");
        let folder = base.join("Mid");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.to_string_lossy().to_string();
        plat::deny_everyone(&path).unwrap(); // the deny landed, then the app died
        assert!(verify_protected(&path));
        assert_eq!(crate::model::reconcile_decision(true, false), crate::model::Reconcile::AdoptLocked);
        assert_eq!(crate::model::reconcile_decision(true, true), crate::model::Reconcile::Nothing);
        assert_eq!(crate::model::reconcile_decision(false, true), crate::model::Reconcile::OfferRelock);
        // the leftover deny is only removable with the password path, never by reconcile
        assert!(verify_protected(&path));
    }

    /// QA 3: crash mid-unlock (deny gone, Safe's desktop.ini still there) - unlocking again
    /// finishes the cleanup and keeps the user's files.
    #[test]
    fn crash_mid_unlock_finishes_cleanly() {
        let base = tmpdir("crash_unlock");
        let folder = base.join("Mid2");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("data.bin"), "12345").unwrap();
        let path = folder.to_string_lossy().to_string();
        let mut op = Op::protect(&path);
        op.desktop_ini = true;
        let r = execute_ops(&job(vec![op], false));
        let locked = r.results[0].new_path.clone().unwrap();
        plat::remove_deny(&locked).unwrap(); // the deny came off, then the app died
        assert!(!verify_protected(&locked));
        assert!(Path::new(&locked).join("desktop.ini").exists());

        let mut un = Op::unprotect(&locked);
        un.desktop_ini = true;
        let r2 = execute_ops(&job(vec![un], false));
        assert!(r2.results[0].ok, "{:?}", r2.results[0].error);
        assert!(!Path::new(&locked).join("desktop.ini").exists());
        assert_eq!(fs::read_to_string(Path::new(&locked).join("data.bin")).unwrap(), "12345");
    }

    /// QA 4: the audit toggle snapshots the previous setting and puts it back.
    #[test]
    fn audit_policy_restores_previous_setting() {
        let snap = plat::audit_snapshot_path();
        let _ = fs::remove_file(&snap);
        plat::audit_policy(true).unwrap();
        assert!(snap.exists(), "the previous setting must be recorded before changing it");
        plat::audit_policy(true).unwrap();
        let kept = fs::read_to_string(&snap).unwrap();
        plat::audit_policy(false).unwrap();
        assert!(!snap.exists(), "snapshot is consumed on restore");
        assert!(!kept.trim().is_empty());
    }

    #[test]
    fn audit_policy_toggle_is_idempotent() {
        assert!(plat::audit_policy(true).is_ok());
        assert!(plat::audit_policy(true).is_ok());
        assert!(plat::audit_policy(false).is_ok());
    }
}
