// "Someone tried to open a locked folder" - detection + alerting (v2, item 2).
//
// Windows does not tell an app that another process got ACCESS_DENIED. The real mechanism is
// filesystem auditing: a SACL on the folder (set by the elevated ops helper) plus the machine's
// "Audit File System" policy, then reading Security event 4663. Reading the Security log needs
// admin, so a small elevated watcher (this same exe, --watch) does it and appends one line per
// attempt to SafeData/attempts.log. The unelevated GUI only reads that file.
use crate::model;

/// Is the feature on and is anything actually locked? (the watcher stops itself otherwise)
pub fn watcher_should_run() -> bool {
    let st = model::load_state();
    st.audit_alerts && st.folders.iter().any(|f| f.protected)
}

pub fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Format one attempt line: "<stamp> ATTEMPT <object> | <process> | <user>"
pub fn format_attempt(object: &str, process: &str, user: &str) -> String {
    let p = if process.is_empty() { "-" } else { process };
    let u = if user.is_empty() { "-" } else { user };
    format!("{} ATTEMPT {} | {} | {}", now_stamp(), object, p, u)
}

/// Pull one <Data Name="X">value</Data> out of a rendered event XML string.
pub fn xml_field(xml: &str, name: &str) -> String {
    let needle = format!("Name=\"{}\">", name);
    let start = match xml.find(&needle) {
        Some(i) => i + needle.len(),
        None => return String::new(),
    };
    let rest = &xml[start..];
    match rest.find("</Data>") {
        Some(end) => rest[..end].trim().to_string(),
        None => String::new(),
    }
}

/// Turn a 4663 event XML into an attempt line (None if it has no object name).
pub fn attempt_from_xml(xml: &str) -> Option<String> {
    let object = xml_field(xml, "ObjectName");
    if object.is_empty() {
        return None;
    }
    Some(format_attempt(&object, &xml_field(xml, "ProcessName"), &xml_field(xml, "SubjectUserName")))
}

/// Spawn the elevated watcher (called from the elevated ops helper, so no new UAC prompt).
pub fn spawn_watcher() {
    #[cfg(windows)]
    {
        if let Ok(exe) = std::env::current_exe() {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x00000008;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let _ = std::process::Command::new(exe)
                .arg("--watch")
                .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

/// Watcher entry point (`safe.exe --watch`). Runs elevated; exits by itself when nothing is locked
/// or the setting is turned off.
#[cfg(windows)]
pub fn run_watcher() -> i32 {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::EventLog::{EvtRender, EvtSubscribe, EvtSubscribeToFutureEvents};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    static LAST: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn cb(_action: i32, _ctx: *const core::ffi::c_void, event: isize) -> u32 {
        // Render the event to XML, then pull the fields we care about.
        let mut used: u32 = 0;
        let mut props: u32 = 0;
        let ok = EvtRender(0, event, 1 /* EvtRenderEventXml */, 0, std::ptr::null_mut(), &mut used, &mut props);
        if ok == 0 && used == 0 {
            return 1;
        }
        let mut buf: Vec<u16> = vec![0; (used as usize / 2) + 2];
        let ok2 = EvtRender(
            0,
            event,
            1,
            (buf.len() * 2) as u32,
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut used,
            &mut props,
        );
        if ok2 == 0 {
            return 1;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        let xml = String::from_utf16_lossy(&buf[..end]);
        if let Some(line) = attempt_from_xml(&xml) {
            // rate-limit: one line per object per 5 seconds
            let key = line.split(" ATTEMPT ").nth(1).unwrap_or("").split(" | ").next().unwrap_or("").to_string();
            if let Ok(mut last) = LAST.lock() {
                let now = Instant::now();
                if let Some((_, t)) = last.iter().find(|(k, _)| *k == key) {
                    if now.duration_since(*t) < Duration::from_secs(5) {
                        return 0;
                    }
                }
                last.retain(|(k, _)| *k != key);
                last.push((key, now));
                if last.len() > 64 {
                    last.remove(0);
                }
            }
            model::append_attempt(&line);
        }
        0
    }

    // single instance
    let name = wide("Global\\SafeAttemptWatcher");
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if h.is_null() {
        return 1;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return 0;
    }

    let channel = wide("Security");
    let query = wide("*[System[(EventID=4663)]]");
    let sub = unsafe {
        EvtSubscribe(
            0,
            std::ptr::null_mut(),
            channel.as_ptr(),
            query.as_ptr(),
            0,
            std::ptr::null(),
            Some(cb),
            EvtSubscribeToFutureEvents,
        )
    };
    if sub == 0 {
        model::log_event("WARN", "الاشتراك في سجل الأحداث فشل (لازم صلاحيات أدمن)");
        return 2;
    }
    model::log_event("WATCH", "بدأ تتبع محاولات الفتح");

    let mut quiet = 0;
    loop {
        std::thread::sleep(Duration::from_secs(5));
        if watcher_should_run() {
            quiet = 0;
        } else {
            quiet += 1;
            if quiet >= 2 {
                break;
            }
        }
    }
    model::log_event("WATCH", "وقف تتبع محاولات الفتح");
    0
}

#[cfg(not(windows))]
pub fn run_watcher() -> i32 {
    // Nothing to watch in the Linux dev build.
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<Event><System><EventID>4663</EventID></System><EventData>
        <Data Name="SubjectUserName">AHMED-PC\ahmed</Data>
        <Data Name="ObjectName">C:\Data\Secret</Data>
        <Data Name="ProcessName">C:\Windows\explorer.exe</Data>
        <Data Name="AccessMask">0x1</Data>
    </EventData></Event>"#;

    #[test]
    fn fields_are_extracted() {
        assert_eq!(xml_field(SAMPLE, "ObjectName"), "C:\\Data\\Secret");
        assert_eq!(xml_field(SAMPLE, "ProcessName"), "C:\\Windows\\explorer.exe");
        assert_eq!(xml_field(SAMPLE, "SubjectUserName"), "AHMED-PC\\ahmed");
        assert_eq!(xml_field(SAMPLE, "Missing"), "");
    }

    #[test]
    fn attempt_line_is_formed() {
        let line = attempt_from_xml(SAMPLE).unwrap();
        assert!(line.contains("ATTEMPT C:\\Data\\Secret | C:\\Windows\\explorer.exe | AHMED-PC\\ahmed"));
        assert!(line.len() > 20);
    }

    #[test]
    fn event_without_object_is_ignored() {
        let xml = r#"<Event><EventData><Data Name="ProcessName">x</Data></EventData></Event>"#;
        assert!(attempt_from_xml(xml).is_none());
    }

    #[test]
    fn format_fills_blanks() {
        let l = format_attempt("C:\\A", "", "");
        assert!(l.contains("| - | -"));
    }
}
