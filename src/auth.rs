// Password hashing (PBKDF2-HMAC-SHA256), recovery code, and wrong-attempt lockout.
// Stored in SafeData/auth.json next to the exe. Only hashes, never plain text.
use pbkdf2::pbkdf2_hmac_array;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;

use crate::model::{data_dir, log_event};
use crate::vault;

const ROUNDS: u32 = 120_000;
pub const MAX_TRIES: u32 = 5;
const LOCK_BASE_SECS: i64 = 60;
const LOCK_MAX_SECS: i64 = 15 * 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AuthStore {
    pub salt_hex: String,
    pub hash_hex: String,
    pub recovery_salt_hex: String,
    pub recovery_hash_hex: String,
    pub failed: u32,
    pub lock_rounds: u32,
    pub locked_until: i64, // unix seconds, 0 = not locked
    // v2: the recovery path gets its own attempt limit (it used to have none).
    #[serde(default)]
    pub recovery_failed: u32,
    #[serde(default)]
    pub recovery_rounds: u32,
    #[serde(default)]
    pub recovery_locked_until: i64,
    // note 6: the key file. The file holds a random token; the vault key is sealed under it here,
    // so the file opens everything and a master-password change does not invalidate it.
    #[serde(default)]
    pub keyfile_salt: String,
    #[serde(default)]
    pub keyfile_wrap: String,
}

fn auth_path() -> std::path::PathBuf {
    data_dir().join("auth.json")
}

pub fn load() -> AuthStore {
    fs::read_to_string(auth_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(a: &AuthStore) {
    let _ = fs::write(auth_path(), serde_json::to_string_pretty(a).unwrap());
}

pub fn is_set(a: &AuthStore) -> bool {
    !a.hash_hex.is_empty()
}

fn rand_hex(n: usize) -> String {
    let mut buf = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{:02x}", b)).collect()
}

fn hash_with_salt(secret: &str, salt_hex: &str) -> String {
    let salt = vault::hex_decode(salt_hex);
    let dk = pbkdf2_hmac_array::<Sha256, 32>(secret.as_bytes(), &salt, ROUNDS);
    dk.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Generate a recovery code like "RK-7F3A-92B1-0C4D-8E15". Shown once to the user.
/// v2: 64 bits (was 32), because the recovery path now also has an attempt limit.
pub fn new_recovery_code() -> String {
    let mut buf = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut buf);
    format!(
        "RK-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}",
        buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7]
    )
}

/// First-time setup: store password hash + recovery code hash.
pub fn set_password(a: &mut AuthStore, password: &str, recovery: &str) {
    a.salt_hex = rand_hex(16);
    a.hash_hex = hash_with_salt(password, &a.salt_hex);
    a.recovery_salt_hex = rand_hex(16);
    a.recovery_hash_hex = hash_with_salt(&recovery.trim().to_uppercase(), &a.recovery_salt_hex);
    a.failed = 0;
    a.lock_rounds = 0;
    a.locked_until = 0;
    a.recovery_failed = 0;
    a.recovery_rounds = 0;
    a.recovery_locked_until = 0;
}

pub fn change_password(a: &mut AuthStore, new_password: &str) {
    a.salt_hex = rand_hex(16);
    a.hash_hex = hash_with_salt(new_password, &a.salt_hex);
    a.failed = 0;
    a.locked_until = 0;
    // Persist right here: a caller that forgot this used to leave the old password working
    // until the next save, which read to him as "the password has a lag".
    save(a);
}

fn now() -> i64 {
    chrono::Local::now().timestamp()
}

/// Seconds remaining if currently locked out.
pub fn lockout_remaining(a: &AuthStore) -> i64 {
    (a.locked_until - now()).max(0)
}

pub fn recovery_lockout_remaining(a: &AuthStore) -> i64 {
    (a.recovery_locked_until - now()).max(0)
}

pub enum Check {
    Ok,
    Wrong { remaining_tries: u32 },
    Locked { seconds: i64 },
}

pub enum ResetResult {
    Ok,
    Wrong { remaining_tries: u32 },
    Locked { seconds: i64 },
}

pub fn lockout_secs(rounds: u32) -> i64 {
    (LOCK_BASE_SECS * (1i64 << (rounds.saturating_sub(1)).min(4))).min(LOCK_MAX_SECS)
}

/// Verify a password attempt. Applies + records lockout on failure.
pub fn check(a: &mut AuthStore, attempt: &str) -> Check {
    let rem = lockout_remaining(a);
    if rem > 0 {
        return Check::Locked { seconds: rem };
    }
    if hash_with_salt(attempt, &a.salt_hex) == a.hash_hex {
        if a.failed > 0 || a.locked_until > 0 {
            a.failed = 0;
            a.lock_rounds = 0;
            a.locked_until = 0;
            save(a);
        }
        return Check::Ok;
    }
    a.failed += 1;
    log_event("FAIL", "باسورد غلط");
    if a.failed >= MAX_TRIES {
        a.lock_rounds += 1;
        let secs = lockout_secs(a.lock_rounds);
        a.locked_until = now() + secs;
        a.failed = 0;
        log_event("LOCKOUT", &format!("قفل مؤقت {} ثانية بعد {} محاولة", secs, MAX_TRIES));
        save(a);
        return Check::Locked { seconds: secs };
    }
    let remaining = MAX_TRIES - a.failed;
    save(a);
    Check::Wrong { remaining_tries: remaining }
}

/// Check the master password without touching the lockout counters (used before an export,
/// where the caller already passed a password check).
pub fn verify_only(a: &AuthStore, attempt: &str) -> bool {
    !a.hash_hex.is_empty() && hash_with_salt(attempt, &a.salt_hex) == a.hash_hex
}

/// Verify a recovery code and count the attempt, without changing anything. Used by the v2.1
/// reset flow, which also has to re-wrap the vault key before the password changes.
pub fn check_recovery(a: &mut AuthStore, code: &str) -> ResetResult {
    let rem = recovery_lockout_remaining(a);
    if rem > 0 {
        return ResetResult::Locked { seconds: rem };
    }
    if hash_with_salt(&code.trim().to_uppercase(), &a.recovery_salt_hex) == a.recovery_hash_hex {
        a.recovery_failed = 0;
        save(a);
        return ResetResult::Ok;
    }
    a.recovery_failed += 1;
    log_event("FAIL", "كود استرجاع غلط");
    if a.recovery_failed >= MAX_TRIES {
        a.recovery_rounds += 1;
        let secs = lockout_secs(a.recovery_rounds);
        a.recovery_locked_until = now() + secs;
        a.recovery_failed = 0;
        log_event("LOCKOUT", &format!("قفل مؤقت {} ثانية على كود الاسترجاع", secs));
        save(a);
        return ResetResult::Locked { seconds: secs };
    }
    let remaining = MAX_TRIES - a.recovery_failed;
    save(a);
    ResetResult::Wrong { remaining_tries: remaining }
}

/// Replace the recovery code (the old one stops working immediately). Shown once to the user.
pub fn rotate_recovery(a: &mut AuthStore, new_code: &str) {
    a.recovery_salt_hex = rand_hex(16);
    a.recovery_hash_hex = hash_with_salt(&new_code.trim().to_uppercase(), &a.recovery_salt_hex);
    a.recovery_failed = 0;
    a.recovery_rounds = 0;
    a.recovery_locked_until = 0;
    save(a);
}

/// Reset the password using the recovery code (with its own attempt limit in v2).
pub fn reset_with_recovery(a: &mut AuthStore, code: &str, new_password: &str) -> ResetResult {
    let rem = recovery_lockout_remaining(a);
    if rem > 0 {
        return ResetResult::Locked { seconds: rem };
    }
    if hash_with_salt(&code.trim().to_uppercase(), &a.recovery_salt_hex) == a.recovery_hash_hex {
        change_password(a, new_password);
        a.lock_rounds = 0;
        a.recovery_failed = 0;
        a.recovery_rounds = 0;
        a.recovery_locked_until = 0;
        save(a);
        log_event("RECOVERY", "اتعمل إعادة تعيين للباسورد بكود الاسترجاع");
        return ResetResult::Ok;
    }
    a.recovery_failed += 1;
    log_event("FAIL", "كود استرجاع غلط");
    if a.recovery_failed >= MAX_TRIES {
        a.recovery_rounds += 1;
        let secs = lockout_secs(a.recovery_rounds);
        a.recovery_locked_until = now() + secs;
        a.recovery_failed = 0;
        log_event("LOCKOUT", &format!("قفل مؤقت {} ثانية على كود الاسترجاع", secs));
        save(a);
        return ResetResult::Locked { seconds: secs };
    }
    let remaining = MAX_TRIES - a.recovery_failed;
    save(a);
    ResetResult::Wrong { remaining_tries: remaining }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_roundtrip_and_wrong_rejected() {
        let mut a = AuthStore::default();
        set_password(&mut a, "hello123", "RK-AAAA-BBBB-CCCC-DDDD");
        assert!(is_set(&a));
        assert!(!a.hash_hex.contains("hello123"));
        assert_eq!(hash_with_salt("hello123", &a.salt_hex), a.hash_hex);
        assert_ne!(hash_with_salt("nope", &a.salt_hex), a.hash_hex);
        assert!(verify_only(&a, "hello123"));
        assert!(!verify_only(&a, "hello124"));
        assert_eq!(a.recovery_hash_hex.len(), 64);
        assert_eq!(
            hash_with_salt(&"rk-aaaa-bbbb-cccc-dddd".to_uppercase(), &a.recovery_salt_hex),
            a.recovery_hash_hex
        );
    }

    #[test]
    fn recovery_code_is_64_bits_and_well_formed() {
        let c = new_recovery_code();
        assert_eq!(c.len(), 22, "got {c}");
        assert!(c.starts_with("RK-"));
        let hex: String = c.chars().filter(|ch| *ch != '-').skip(2).collect();
        assert_eq!(hex.len(), 16);
        assert!(hex.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_ne!(new_recovery_code(), new_recovery_code());
    }

    #[test]
    fn recovery_attempts_are_limited() {
        let mut a = AuthStore::default();
        set_password(&mut a, "pw", "RK-1111-2222-3333-4444");
        for i in 1..MAX_TRIES {
            match reset_with_recovery(&mut a, "RK-0000-0000-0000-0000", "new") {
                ResetResult::Wrong { remaining_tries } => assert_eq!(remaining_tries, MAX_TRIES - i),
                _ => panic!("expected wrong"),
            }
        }
        match reset_with_recovery(&mut a, "RK-0000-0000-0000-0000", "new") {
            ResetResult::Locked { seconds } => assert!(seconds >= 60),
            _ => panic!("expected lockout after {MAX_TRIES} tries"),
        }
        // still locked, even with the right code
        match reset_with_recovery(&mut a, "RK-1111-2222-3333-4444", "new") {
            ResetResult::Locked { .. } => {}
            _ => panic!("expected locked"),
        }
    }

    #[test]
    fn check_recovery_then_rotate_invalidates_old_code() {
        let mut a = AuthStore::default();
        set_password(&mut a, "pw", "RK-AAAA-BBBB-CCCC-DDDD");
        assert!(matches!(check_recovery(&mut a, "rk-aaaa-bbbb-cccc-dddd"), ResetResult::Ok));
        assert!(matches!(check_recovery(&mut a, "RK-0000-0000-0000-0000"), ResetResult::Wrong { .. }));
        rotate_recovery(&mut a, "RK-1234-5678-9ABC-DEF0");
        assert!(matches!(check_recovery(&mut a, "RK-AAAA-BBBB-CCCC-DDDD"), ResetResult::Wrong { .. }));
        assert!(matches!(check_recovery(&mut a, "RK-1234-5678-9ABC-DEF0"), ResetResult::Ok));
    }

    #[test]
    fn recovery_resets_password() {
        let mut a = AuthStore::default();
        set_password(&mut a, "old", "RK-1111-2222-3333-4444");
        match reset_with_recovery(&mut a, "rk-1111-2222-3333-4444", "brand-new") {
            ResetResult::Ok => {}
            _ => panic!("expected ok"),
        }
        assert!(verify_only(&a, "brand-new"));
        assert!(!verify_only(&a, "old"));
        // the recovery code survives a password change
        assert!(matches!(reset_with_recovery(&mut a, "RK-1111-2222-3333-4444", "third"), ResetResult::Ok));
    }
}

/// note 6: build the text of a key file. The vault key is sealed under a random 32-byte token,
/// and only the file the user keeps carries that token.
pub fn make_key_file(a: &mut AuthStore, vault_key: &[u8; 32]) -> String {
    let token = rand_hex(32);
    let salt = rand_hex(16);
    let k = vault::derive_key(&token, &vault::hex_decode(&salt));
    let key_hex: String = vault_key.iter().map(|b| format!("{:02x}", b)).collect();
    let wrapped = vault::seal(&k, "safe-keyfile", &key_hex).unwrap_or_default();
    a.keyfile_salt = salt.clone();
    a.keyfile_wrap = wrapped.clone();
    save(a);
    format!(
        "{{\n  \"v\": 1,\n  \"app\": \"Safe\",\n  \"token\": \"{}\",\n  \"salt\": \"{}\",\n  \"wrapped\": \"{}\",\n  \"created\": \"{}\"\n}}\n",
        token,
        salt,
        wrapped,
        chrono::Local::now().format("%Y-%m-%d %H:%M")
    )
}

pub fn has_key_file(a: &AuthStore) -> bool {
    !a.keyfile_wrap.is_empty()
}

/// note 6: read a key file back and return the vault key it carries.
pub fn import_key_file(a: &mut AuthStore, text: &str) -> Result<[u8; 32], String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| "ده مش ملف مفتاح Safe".to_string())?;
    let token = v.get("token").and_then(|x| x.as_str()).ok_or("الملف ناقص")?;
    let salt = v.get("salt").and_then(|x| x.as_str()).ok_or("الملف ناقص")?;
    let wrapped = v.get("wrapped").and_then(|x| x.as_str()).ok_or("الملف ناقص")?;
    let k = vault::derive_key(token, &vault::hex_decode(salt));
    let key_hex = vault::open(&k, "safe-keyfile", wrapped).ok_or("ملف المفتاح مش صالح")?;
    let raw = vault::hex_decode(&key_hex);
    if raw.len() != 32 {
        return Err("ملف المفتاح مش صالح".into());
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&raw);
    a.keyfile_salt = salt.to_string();
    a.keyfile_wrap = wrapped.to_string();
    save(a);
    Ok(key)
}
