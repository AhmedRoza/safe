// Password vault: per-folder passwords + export (v2).
//
// Nothing here is a plaintext store on its own: the master password is only ever a PBKDF2 hash
// (auth.rs). A random 32-byte vault key is kept in state.json wrapped under a key derived from the
// master password, and per-folder passwords are stored twice - a PBKDF2 hash for the fast unlock
// check, and an AES-256-GCM copy under the vault key so an export is possible.
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use pbkdf2::pbkdf2_hmac_array;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroize;

pub const ROUNDS: u32 = 120_000;
const NONCE: usize = 12;
const KEY: usize = 32;

pub fn hex_encode(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b { s.push_str(&format!("{:02x}", x)); }
    s
}

pub fn hex_decode(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    (0..s.len() / 2)
        .filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok())
        .collect()
}

pub fn rand_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    b
}

pub fn derive_key(secret: &str, salt: &[u8]) -> [u8; KEY] {
    pbkdf2_hmac_array::<Sha256, KEY>(secret.as_bytes(), salt, ROUNDS)
}

fn cipher(key: &[u8]) -> Option<Aes256Gcm> { Aes256Gcm::new_from_slice(key).ok() }

/// Encrypt `plain` with `key`; returns hex(nonce || ciphertext). `aad` binds the blob to its use.
pub fn seal(key: &[u8], aad: &str, plain: &str) -> Option<String> {
    let c = cipher(key)?;
    let nonce = rand_bytes(NONCE);
    let ct = c.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain.as_bytes(), aad: aad.as_bytes() }).ok()?;
    let mut blob = nonce;
    blob.extend_from_slice(&ct);
    Some(hex_encode(&blob))
}

pub fn open(key: &[u8], aad: &str, blob_hex: &str) -> Option<String> {
    let blob = hex_decode(blob_hex);
    if blob.len() <= NONCE { return None; }
    let c = cipher(key)?;
    let (nonce, ct) = blob.split_at(NONCE);
    let mut pt = c.decrypt(Nonce::from_slice(nonce), Payload { msg: ct, aad: aad.as_bytes() }).ok()?;
    let s = String::from_utf8(pt.clone()).ok();
    pt.zeroize();
    s
}

// ---------- vault key (wrapped under the master password) ----------

pub struct Wrapped {
    pub salt_hex: String,
    pub blob_hex: String,
}

/// Create a fresh vault key and its wrapped copy. Returns (wrapped, key).
pub fn new_vault(master: &str) -> (Wrapped, [u8; KEY]) {
    let salt = rand_bytes(16);
    let mut key = [0u8; KEY];
    key.copy_from_slice(&rand_bytes(KEY));
    let kek = derive_key(master, &salt);
    let blob = seal(&kek, "safe-vault-key", &hex_encode(&key)).unwrap_or_default();
    (Wrapped { salt_hex: hex_encode(&salt), blob_hex: blob }, key)
}

pub fn unwrap_vault(master: &str, w: &Wrapped) -> Option<[u8; KEY]> {
    let salt = hex_decode(&w.salt_hex);
    if salt.is_empty() { return None; }
    let kek = derive_key(master, &salt);
    let hex = open(&kek, "safe-vault-key", &w.blob_hex)?;
    let raw = hex_decode(&hex);
    if raw.len() != KEY { return None; }
    let mut key = [0u8; KEY];
    key.copy_from_slice(&raw);
    Some(key)
}

/// Re-wrap the same vault key under a new master password (password change).
pub fn rewrap(master_new: &str, key: &[u8; KEY]) -> Wrapped {
    let salt = rand_bytes(16);
    let kek = derive_key(master_new, &salt);
    let blob = seal(&kek, "safe-vault-key", &hex_encode(key)).unwrap_or_default();
    Wrapped { salt_hex: hex_encode(&salt), blob_hex: blob }
}

// ---------- per-folder passwords ----------

/// Fast verification pair (salt, hash) for the unlock dialog.
pub fn hash_secret(secret: &str) -> (String, String) {
    let salt = rand_bytes(16);
    let h = derive_key(secret, &salt);
    (hex_encode(&salt), hex_encode(&h))
}

pub fn verify_secret(secret: &str, salt_hex: &str, hash_hex: &str) -> bool {
    let salt = hex_decode(salt_hex);
    if salt.is_empty() || hash_hex.is_empty() { return false; }
    let h = derive_key(secret, &salt);
    let a = hex_encode(&h);
    if a.len() != hash_hex.len() { return false; }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(hash_hex.bytes()) { diff |= x ^ y; }
    diff == 0
}

/// Encrypted copy for export (AAD = folder path, so blobs can't be swapped between folders).
pub fn seal_folder_pw(vault_key: &[u8; KEY], path: &str, pw: &str) -> String {
    seal(vault_key, &format!("folder:{}", path), pw).unwrap_or_default()
}

pub fn open_folder_pw(vault_key: &[u8; KEY], path: &str, blob: &str) -> Option<String> {
    open(vault_key, &format!("folder:{}", path), blob)
}

/// Group password (note 22). AAD = group id, so a blob cannot be moved between groups.
pub fn seal_group_pw(vault_key: &[u8; KEY], gid: &str, pw: &str) -> String {
    seal(vault_key, &format!("group:{}", gid), pw).unwrap_or_default()
}

pub fn open_group_pw(vault_key: &[u8; KEY], gid: &str, blob: &str) -> Option<String> {
    open(vault_key, &format!("group:{}", gid), blob)
}

// ---------- export / import ----------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExportItem {
    pub path: String,
    pub password: String,
}

#[derive(Serialize, Deserialize)]
struct EncExport {
    v: u32,
    salt: String,
    blob: String,
}

/// Encrypted export: JSON holding one AEAD blob under a key derived from `master`.
pub fn export_encrypted(items: &[ExportItem], master: &str) -> String {
    let payload = serde_json::to_string(items).unwrap_or_else(|_| "[]".into());
    let salt = rand_bytes(16);
    let kek = derive_key(master, &salt);
    let blob = seal(&kek, "safe-export", &payload).unwrap_or_default();
    serde_json::to_string_pretty(&EncExport { v: 2, salt: hex_encode(&salt), blob }).unwrap_or_default()
}

pub fn import_encrypted(text: &str, master: &str) -> Option<Vec<ExportItem>> {
    let e: EncExport = serde_json::from_str(text).ok()?;
    let kek = derive_key(master, &hex_decode(&e.salt));
    let payload = open(&kek, "safe-export", &e.blob)?;
    serde_json::from_str(&payload).ok()
}

// ---------- full SafeData backup (v2.2, idea 3) ----------

#[derive(Serialize, Deserialize)]
struct BackupEntry {
    name: String,
    hex: String,
}

#[derive(Serialize, Deserialize)]
struct BackupFile {
    v: u32,
    salt: String,
    blob: String,
}

/// One encrypted file holding everything needed to restore: state.json, auth.json, the ACL
/// backups, the desktop.ini backups and the icons. AES-256-GCM under a key derived from the
/// master password, so the backup is exactly as strong as that password - and it holds the
/// wrapped vault key, so folder passwords survive a restore.
pub fn backup_seal(files: &[(String, Vec<u8>)], master: &str) -> String {
    let entries: Vec<BackupEntry> = files
        .iter()
        .map(|(name, bytes)| BackupEntry { name: name.clone(), hex: hex_encode(bytes) })
        .collect();
    let payload = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".into());
    let salt = rand_bytes(16);
    let kek = derive_key(master, &salt);
    let blob = seal(&kek, "safe-backup", &payload).unwrap_or_default();
    serde_json::to_string_pretty(&BackupFile { v: 1, salt: hex_encode(&salt), blob }).unwrap_or_default()
}

pub fn backup_open(text: &str, master: &str) -> Option<Vec<(String, Vec<u8>)>> {
    let b: BackupFile = serde_json::from_str(text).ok()?;
    if b.v != 1 { return None; }
    let kek = derive_key(master, &hex_decode(&b.salt));
    let payload = open(&kek, "safe-backup", &b.blob)?;
    let entries: Vec<BackupEntry> = serde_json::from_str(&payload).ok()?;
    let mut out = Vec::with_capacity(entries.len());
    for e in entries {
        out.push((e.name, hex_decode(&e.hex)));
    }
    Some(out)
}

/// A restore only ever writes these relative names inside SafeData. Anything absolute, with a
/// drive letter, with `..`, or with a backslash is refused, so a tampered backup file cannot
/// drop a file somewhere else on the disk.
pub fn safe_backup_name(name: &str) -> Option<String> {
    let n = name.replace('\\', "/");
    if n.is_empty() || n.len() > 260 || n.starts_with('/') || n.contains(':') {
        return None;
    }
    for part in n.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        if !part.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' || c == ' ') {
            return None;
        }
    }
    Some(n)
}

/// Plain export he can read (behind a warning). Never contains the master password.
pub fn export_plain(items: &[ExportItem], stamp: &str) -> String {
    let mut s = String::new();
    s.push_str("Safe - كلمات سر الفولدرات\n");
    s.push_str(&format!("تاريخ التصدير: {}\n", stamp));
    s.push_str("ملحوظة: الملف ده مقروء لأي حد يلاقيه. متحطوش على الجهاز نفسه.\n");
    s.push_str("الباسورد الأساسي مش موجود هنا (مخزن كـ hash ومش قابل للاستخراج).\n");
    s.push_str("----------------------------------------------------------\n");
    for it in items {
        s.push_str(&format!("{}\n    {}\n", it.path, it.password));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let b = rand_bytes(20);
        assert_eq!(hex_decode(&hex_encode(&b)), b);
        assert!(hex_decode("zz").is_empty());
    }

    #[test]
    fn vault_wrap_roundtrip_and_wrong_master() {
        let (w, key) = new_vault("master-1234");
        let got = unwrap_vault("master-1234", &w).expect("unwrap");
        assert_eq!(got, key);
        assert!(unwrap_vault("wrong", &w).is_none());
        let mut bad = w.blob_hex.clone();
        let repl = if bad.starts_with("00") { "11" } else { "00" };
        bad.replace_range(0..2, repl);
        assert!(unwrap_vault("master-1234", &Wrapped { salt_hex: w.salt_hex.clone(), blob_hex: bad }).is_none());
    }

    #[test]
    fn rewrap_keeps_key_under_new_master() {
        let (_w, key) = new_vault("old-pass");
        let w2 = rewrap("new-pass", &key);
        assert_eq!(unwrap_vault("new-pass", &w2).unwrap(), key);
        assert!(unwrap_vault("old-pass", &w2).is_none());
    }

    #[test]
    fn folder_password_hash_and_seal() {
        let (salt, hash) = hash_secret("folder-pw");
        assert!(verify_secret("folder-pw", &salt, &hash));
        assert!(!verify_secret("folder-pW", &salt, &hash));
        assert!(!verify_secret("folder-pw", "", &hash));

        let (_w, key) = new_vault("master");
        let blob = seal_folder_pw(&key, "C:\\Data\\Secret", "folder-pw");
        assert_eq!(open_folder_pw(&key, "C:\\Data\\Secret", &blob).unwrap(), "folder-pw");
        assert!(open_folder_pw(&key, "C:\\Data\\Other", &blob).is_none());
    }

    #[test]
    fn vault_wrapped_under_recovery_code_roundtrip() {
        let (_w, key) = new_vault("master-pass");
        let code = "RK-1111-2222-3333-4444";
        let rec = rewrap(code, &key);
        assert_eq!(unwrap_vault(code, &rec).unwrap(), key);
        assert!(unwrap_vault("RK-9999-9999-9999-9999", &rec).is_none());
        let blob = seal_folder_pw(&key, "C:/Data/X", "folder-pw");
        let w2 = rewrap("new-master", &key);
        let k2 = unwrap_vault("new-master", &w2).unwrap();
        assert_eq!(open_folder_pw(&k2, "C:/Data/X", &blob).unwrap(), "folder-pw");
    }

    #[test]
    fn export_encrypted_roundtrip() {
        let items = vec![
            ExportItem { path: "C:\\A".into(), password: "pw-a".into() },
            ExportItem { path: "C:\\B".into(), password: "pw-b".into() },
        ];
        let text = export_encrypted(&items, "master-1");
        assert!(!text.contains("pw-a"), "ciphertext must not leak the password");
        let back = import_encrypted(&text, "master-1").expect("import");
        assert_eq!(back, items);
        assert!(import_encrypted(&text, "nope").is_none());
    }

    #[test]
    fn backup_roundtrip_and_wrong_password() {
        let files = vec![
            ("state.json".to_string(), b"{\"a\":1}".to_vec()),
            ("acls/acl-abc.txt".to_string(), vec![0u8, 1, 2, 255]),
        ];
        let text = backup_seal(&files, "master-9");
        assert!(!text.contains("acl-abc"), "the file names must be inside the ciphertext");
        let back = backup_open(&text, "master-9").expect("open");
        assert_eq!(back, files);
        assert!(backup_open(&text, "master-8").is_none());
        assert!(backup_open("not json", "master-9").is_none());
    }

    #[test]
    fn backup_names_cannot_escape_safedata() {
        assert_eq!(safe_backup_name("state.json").unwrap(), "state.json");
        assert_eq!(safe_backup_name("acls\\acl-1.txt").unwrap(), "acls/acl-1.txt");
        assert!(safe_backup_name("../evil.exe").is_none());
        assert!(safe_backup_name("acls/../../evil").is_none());
        assert!(safe_backup_name("C:/Windows/evil.dll").is_none());
        assert!(safe_backup_name("/etc/passwd").is_none());
        assert!(safe_backup_name("a//b").is_none());
        assert!(safe_backup_name("").is_none());
        assert!(safe_backup_name("x\u{0}y").is_none());
    }

    #[test]
    fn plain_export_has_paths_but_no_master() {
        let items = vec![ExportItem { path: "C:\\A".into(), password: "pw-a".into() }];
        let s = export_plain(&items, "2026-12-04");
        assert!(s.contains("C:\\A") && s.contains("pw-a"));
        assert!(s.contains("2026-12-04"));
    }
}
