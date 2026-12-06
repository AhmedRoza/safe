// Windows shell integration: tray icon (state-aware, with a locked-folder submenu), global hotkey,
// autostart, folder pickers, idle time, process stats, and the HKLM locked-folder list the rescue
// tool reads.
// On other platforms these are no-ops so the UI can be developed and tested there.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShellEvent {
    ShowWindow,
    LockAll,
    ExitRequested,
    Panic, // "Execute safely" from the tray
    /// Open one folder from the tray submenu (index into the folder list at rebuild time).
    UnlockFromTray(usize),
}

#[cfg(windows)]
mod imp {
    use super::*;
    use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::menu::MenuEvent;
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    /// At most this many folders in the tray submenu; the rest are reachable by opening the window.
    const SUBMENU_MAX: usize = 15;

    pub struct Shell {
        tray: TrayIcon,
        _hotkeys: GlobalHotKeyManager,
        hk_id: u32,
        m_show: String,
        m_lock: String,
        m_exit: String,
        /// Tray menu item id -> folder index, rebuilt only when the folder set or lock state changes.
        folder_items: Vec<(String, usize)>,
        menu_sig: String,
        icon_locked: Icon,
        icon_open: Icon,
        icon_alert: Icon,
        state_locked: Option<bool>,
        alert_until: Option<std::time::Instant>,
    }

    fn icon(locked: bool) -> Option<Icon> {
        Icon::from_rgba(crate::icons::shield_rgba(32, locked), 32, 32).ok()
    }

    fn alert_icon() -> Option<Icon> {
        Icon::from_rgba(crate::icons::shield_alert_rgba(32), 32, 32).ok()
    }

    fn short_name(p: &str) -> String {
        std::path::Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| p.to_string())
    }

    pub fn start() -> Option<Shell> {
        let icon_locked = icon(true)?;
        let icon_open = icon(false)?;
        let icon_alert = alert_icon().unwrap_or_else(|| icon_locked.clone());
        let m_show_item = MenuItem::new("فتح Safe", true, None);
        let m_lock_item = MenuItem::new("قفل الكل", true, None);
        let m_exit_item = MenuItem::new("خروج", true, None);
        let m_show = m_show_item.id().0.clone();
        let m_lock = m_lock_item.id().0.clone();
        let m_exit = m_exit_item.id().0.clone();
        let menu = Menu::with_items(&[&m_show_item, &m_lock_item, &m_exit_item]).ok()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Safe - حماية الفولدرات")
            .with_icon(icon_open.clone())
            .build()
            .ok()?;

        let manager = GlobalHotKeyManager::new().ok()?;
        let hk = HotKey::new(
            Some(global_hotkey::hotkey::Modifiers::CONTROL | global_hotkey::hotkey::Modifiers::ALT),
            global_hotkey::hotkey::Code::KeyS,
        );
        let hk_id = hk.id();
        let _ = manager.register(hk);

        Some(Shell {
            tray,
            _hotkeys: manager,
            hk_id,
            m_show,
            m_lock,
            m_exit,
            folder_items: Vec::new(),
            menu_sig: String::new(),
            icon_locked,
            icon_open,
            icon_alert,
            state_locked: None,
            alert_until: None,
        })
    }

    impl Shell {
        pub fn poll(&self) -> Vec<ShellEvent> {
            let mut out = vec![];
            if let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
                if ev.id == self.hk_id && ev.state == HotKeyState::Pressed {
                    out.push(ShellEvent::LockAll);
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                let id = &ev.id.0;
                if *id == self.m_show {
                    out.push(ShellEvent::ShowWindow);
                } else if *id == self.m_lock {
                    out.push(ShellEvent::LockAll);
                } else if *id == self.m_exit {
                    out.push(ShellEvent::ExitRequested);
                } else if let Some((_, idx)) = self.folder_items.iter().find(|(i, _)| i == id) {
                    out.push(ShellEvent::UnlockFromTray(*idx));
                }
            }
            out
        }

        /// Flash a red shield for ~5s (someone tried to open a locked folder), then back to state.
        pub fn ping_alert(&mut self) {
            self.alert_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
            let _ = self.tray.set_icon(Some(self.icon_alert.clone()));
            let _ = self.tray.set_tooltip(Some("Safe — حد حاول يفتح فولدر مقفول"));
            self.state_locked = None; // force the state icon back once the alert ends
        }

        /// Tray icon + tooltip reflect the locked state (item 3). Cheap: only changes on transition.
        pub fn set_state(&mut self, locked_count: usize, total: usize) {
            if let Some(t) = self.alert_until {
                if std::time::Instant::now() < t {
                    return;
                }
                self.alert_until = None;
            }
            let locked = locked_count > 0;
            if self.state_locked == Some(locked) {
                return;
            }
            self.state_locked = Some(locked);
            let ic = if locked { self.icon_locked.clone() } else { self.icon_open.clone() };
            let _ = self.tray.set_icon(Some(ic));
            let tip = if locked {
                format!("Safe — مقفول ({}/{})", locked_count, total)
            } else {
                "Safe — مفتوح".to_string()
            };
            let _ = self.tray.set_tooltip(Some(&tip));
        }

        /// Rebuild the tray menu with a submenu of locked folders (v2.2, idea 2).
        /// Called every frame with the current list, but only rebuilds when something changed:
        /// tray menus are static objects, and rebuilding each frame would leak menu handles.
        pub fn set_folders(&mut self, folders: &[(String, bool)]) {
            let mut sig = String::new();
            for (p, locked) in folders {
                sig.push_str(if *locked { "1" } else { "0" });
                sig.push_str(p);
                sig.push(';');
            }
            if sig == self.menu_sig {
                return;
            }
            self.menu_sig = sig;

            let mut folder_items: Vec<(String, usize)> = Vec::new();
            let mut sub_items: Vec<MenuItem> = Vec::new();
            let locked: Vec<(usize, &String)> = folders
                .iter()
                .enumerate()
                .filter(|(_, (_, l))| *l)
                .map(|(i, (p, _))| (i, p))
                .collect();
            if locked.is_empty() {
                sub_items.push(MenuItem::new("مفيش فولدرات مقفولة", false, None));
            } else {
                for (i, p) in locked.iter().take(SUBMENU_MAX) {
                    let label = format!("{}  🔒", short_name(p));
                    let it = MenuItem::new(label, true, None);
                    folder_items.push((it.id().0.clone(), *i));
                    sub_items.push(it);
                }
                if locked.len() > SUBMENU_MAX {
                    sub_items.push(MenuItem::new(
                        format!("و {} كمان — افتح النافذة", locked.len() - SUBMENU_MAX),
                        false,
                        None,
                    ));
                }
            }
            let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
                sub_items.iter().map(|i| i as &dyn tray_icon::menu::IsMenuItem).collect();
            let submenu = match Submenu::with_items("افتح فولدر مقفول", true, &refs) {
                Ok(s) => s,
                Err(_) => return,
            };

            let m_show_item = MenuItem::new("فتح Safe", true, None);
            let m_lock_item = MenuItem::new("قفل الكل", true, None);
            let m_exit_item = MenuItem::new("خروج", true, None);
            let sep = PredefinedMenuItem::separator();
            let sep2 = PredefinedMenuItem::separator();
            self.m_show = m_show_item.id().0.clone();
            self.m_lock = m_lock_item.id().0.clone();
            self.m_exit = m_exit_item.id().0.clone();
            let menu = match Menu::with_items(&[
                &m_show_item,
                &submenu,
                &sep,
                &m_lock_item,
                &sep2,
                &m_exit_item,
            ]) {
                Ok(m) => m,
                Err(_) => return,
            };
            self.tray.set_menu(Some(Box::new(menu)));
            self.folder_items = folder_items;
        }
    }

    pub fn open_path(path: &str) {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }

    fn ps_script(script: &str) -> Option<String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    /// Native folder picker via PowerShell (no extra deps).
    pub fn pick_folder() -> Option<String> {
        ps_script("Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description='اختار الفولدر'; if($d.ShowDialog() -eq 'OK'){$d.SelectedPath}")
    }

    /// Native save-file picker.
    pub fn pick_save_file(default_name: &str, filter: &str) -> Option<String> {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.SaveFileDialog; $d.FileName='{}'; $d.Filter='{}'; $d.OverwritePrompt=$true; if($d.ShowDialog() -eq 'OK'){{$d.FileName}}",
            default_name.replace('\'', "''"),
            filter.replace('\'', "''")
        );
        ps_script(&script)
    }

    /// Native open-file picker (used by the backup restore).
    pub fn pick_open_file(filter: &str) -> Option<String> {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='{}'; if($d.ShowDialog() -eq 'OK'){{$d.FileName}}",
            filter.replace('\'', "''")
        );
        ps_script(&script)
    }

    pub fn set_autostart(enabled: bool, minimized: bool) -> Result<(), String> {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_SET_VALUE | KEY_QUERY_VALUE)
            .map_err(|e| e.to_string())?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = if minimized {
                format!("\"{}\" --minimized", exe.to_string_lossy())
            } else {
                format!("\"{}\"", exe.to_string_lossy())
            };
            key.set_value("Safe", &val).map_err(|e| e.to_string())?;
        } else {
            let _ = key.delete_value("Safe");
        }
        Ok(())
    }

    /// Seconds since the last keyboard/mouse input anywhere on the machine (idea 4).
    /// One cheap call, no hook, no thread.
    pub fn idle_seconds() -> u64 {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        unsafe {
            let mut lii = LASTINPUTINFO {
                cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            if GetLastInputInfo(&mut lii) == 0 {
                return 0;
            }
            let now = GetTickCount();
            let idle_ms = now.wrapping_sub(lii.dwTime);
            (idle_ms / 1000) as u64
        }
    }

    /// (working set bytes, total CPU ms) for the stats screen (idea 7).
    pub fn self_stats() -> (u64, u64) {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        unsafe {
            let h = GetCurrentProcess();
            let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let ram = if GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                pmc.WorkingSetSize as u64
            } else {
                0
            };
            let z = || std::mem::zeroed::<FILETIME>();
            let (mut c, mut e, mut k, mut u) = (z(), z(), z(), z());
            let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u);
            let cpu = if ok != 0 {
                let t = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                (t(&k) + t(&u)) / 10_000
            } else {
                0
            };
            (ram, cpu)
        }
    }

    // -------- HKLM locked-folder list (read by the rescue tool) --------

    const LIST_KEY: &str = "Software\\Safe";
    const LIST_VAL: &str = "LockedFolders";

    fn hklm_raw() -> Vec<String> {
        use winreg::enums::*;
        use winreg::RegKey;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let key = match hklm.open_subkey_with_flags(LIST_KEY, KEY_READ) {
            Ok(k) => k,
            Err(_) => return Vec::new(),
        };
        key.get_value::<String, _>(LIST_VAL)
            .map(|s| s.split('\n').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default()
    }

    /// Entries are "original_path<TAB>decoy_name" (decoy empty when the name never changes).
    pub fn locked_list() -> Vec<(String, String)> {
        hklm_raw()
            .into_iter()
            .map(|l| {
                let mut it = l.splitn(2, '\t');
                let a = it.next().unwrap_or("").to_string();
                let b = it.next().unwrap_or("").to_string();
                (a, b)
            })
            .filter(|(a, _)| !a.is_empty())
            .collect()
    }

    fn hklm_write(list: &[String]) -> Result<(), String> {
        use winreg::enums::*;
        use winreg::RegKey;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let (key, _) = hklm.create_subkey(LIST_KEY).map_err(|e| e.to_string())?;
        key.set_value(LIST_VAL, &list.join("\n")).map_err(|e| e.to_string())
    }

    pub fn hk_add_locked(orig: &str, decoy: Option<&str>) {
        let mut l = hklm_raw();
        l.retain(|p| {
            let first = p.split('\t').next().unwrap_or("");
            !first.eq_ignore_ascii_case(orig)
        });
        l.push(format!("{}\t{}", orig, decoy.unwrap_or("")));
        let _ = hklm_write(&l);
    }

    pub fn hk_remove_locked(orig: &str) {
        let mut l = hklm_raw();
        let before = l.len();
        l.retain(|p| {
            let first = p.split('\t').next().unwrap_or("");
            !first.eq_ignore_ascii_case(orig)
        });
        if l.len() != before {
            let _ = hklm_write(&l);
        }
    }

    /// Is the app running? Used by the rescue tool before it deletes SafeData.
    pub fn app_running() -> bool {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let out = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq Safe.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).to_lowercase().contains("safe.exe"),
            Err(_) => false,
        }
    }

    /// note 9: right-click a folder in Explorer -> "فتح بـ Safe". HKCU only, so no admin needed.
    pub fn register_context_menu(on: bool) -> Result<(), String> {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if !on {
            let _ = hkcu.delete_subkey_all("Software\\Classes\\Directory\\shell\\SafeUnlock");
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let (key, _) = hkcu
            .create_subkey("Software\\Classes\\Directory\\shell\\SafeUnlock")
            .map_err(|e| e.to_string())?;
        key.set_value("", &"فتح بـ Safe").map_err(|e| e.to_string())?;
        key.set_value("Icon", &exe.to_string_lossy().to_string()).map_err(|e| e.to_string())?;
        let (cmd, _) = hkcu
            .create_subkey("Software\\Classes\\Directory\\shell\\SafeUnlock\\command")
            .map_err(|e| e.to_string())?;
        cmd.set_value("", &format!("\"{}\" --unlock \"%1\"", exe.to_string_lossy()))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Close the running Safe.exe (rescue tool, note 1). taskkill is enough: the app keeps no
    /// state that has to be flushed - folders stay locked exactly as they are.
    pub fn kill_app() -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let out = std::process::Command::new("taskkill")
            .args(["/IM", "Safe.exe", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    /// Delete this exe after the process exits. A running image cannot remove itself on Windows,
    /// so a detached cmd waits a couple of seconds and then deletes the file.
    pub fn delete_self() -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x00000008;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = format!(
            "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"",
            exe.to_string_lossy()
        );
        std::process::Command::new("cmd")
            .args(["/C", &cmd])
            .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_locked_list() { let _ = hklm_write(&[]); }

    pub fn remove_autostart() {
        use winreg::enums::*;
        use winreg::RegKey;
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_SET_VALUE)
        {
            let _ = key.delete_value("Safe");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub struct Shell {
        state_locked: Option<bool>,
    }
    pub fn start() -> Option<Shell> {
        Some(Shell { state_locked: None })
    }
    impl Shell {
        pub fn poll(&self) -> Vec<ShellEvent> { vec![] }
        pub fn set_state(&mut self, locked_count: usize, _total: usize) {
            self.state_locked = Some(locked_count > 0);
        }
        pub fn set_folders(&mut self, _folders: &[(String, bool)]) {}
        pub fn ping_alert(&mut self) {}
    }
    pub fn set_autostart(_enabled: bool, _minimized: bool) -> Result<(), String> { Ok(()) }
    pub fn open_path(_path: &str) {}
    pub fn pick_folder() -> Option<String> { None }
    pub fn pick_save_file(_default_name: &str, _filter: &str) -> Option<String> { None }
    pub fn pick_open_file(_filter: &str) -> Option<String> { None }
    pub fn hk_add_locked(_orig: &str, _decoy: Option<&str>) {}
    pub fn hk_remove_locked(_orig: &str) {}
    pub fn locked_list() -> Vec<(String, String)> { Vec::new() }
    pub fn clear_locked_list() {}
    pub fn remove_autostart() {}
    pub fn app_running() -> bool { false }
    pub fn kill_app() -> Result<(), String> { Err("Windows only".into()) }
    pub fn register_context_menu(_on: bool) -> Result<(), String> { Ok(()) }
    pub fn delete_self() -> Result<(), String> { Ok(()) }

    /// Dev build: there is no Windows input queue, so auto-lock never fires here.
    pub fn idle_seconds() -> u64 { 0 }

    /// Dev build: read the real numbers from /proc so the stats screen is honest on Linux too.
    pub fn self_stats() -> (u64, u64) {
        let ram = std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()))
            .map(|pages| pages * 4096)
            .unwrap_or(0);
        let cpu = std::fs::read_to_string("/proc/self/stat")
            .ok()
            .and_then(|s| {
                let rest = s.rsplit(')').next()?.to_string();
                let f: Vec<&str> = rest.split_whitespace().collect();
                let ut: u64 = f.get(11)?.parse().ok()?;
                let st: u64 = f.get(12)?.parse().ok()?;
                Some((ut + st) * 10) // USER_HZ = 100
            })
            .unwrap_or(0);
        (ram, cpu)
    }
}

pub use imp::*;
