// Safe - خفيف جدًا: حماية فولدرات ويندوز بالصلاحيات، أيقونة جنب الساعة، باسورد.
// Modes:
//   safe.exe                 -> GUI
//   safe.exe --minimized     -> GUI hidden to tray (autostart)
//   safe.exe --ops <id>      -> elevated helper: run ops job and exit (no GUI)
//   safe.exe --watch         -> elevated watcher: logs attempts on locked folders
//   safe.exe --shot <name>   -> dev: render UI state <name> and screenshot it
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use safe_core::ui::{SafeApp, ShotRequest};

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Elevated watcher (no window): logs denied opens on locked folders.
    if args.iter().any(|a| a == "--watch") {
        std::process::exit(safe_core::audit::run_watcher());
    }

    // Elevated helper mode (no window): runs the pending ops job.
    if let Some(pos) = args.iter().position(|a| a == "--ops") {
        if let Some(id) = args.get(pos + 1) {
            std::process::exit(safe_core::protect::run_ops_cli(id));
        }
        std::process::exit(2);
    }

    // note 9: launched from Explorer's right-click menu ("فتح بـ Safe") for one folder.
    // Hand the request to the running copy if there is one, otherwise start normally and the
    // app picks the request up on its first poll.
    if let Some(pos) = args.iter().position(|a| a == "--unlock") {
        if let Some(path) = args.get(pos + 1) {
            safe_core::ui::queue_unlock_request(path);
            if safe_core::ui::another_instance_running() {
                std::process::exit(0);
            }
        }
    }

    let minimized = args.iter().any(|a| a == "--minimized");
    let shot = args
        .iter()
        .position(|a| a == "--shot")
        .and_then(|p| args.get(p + 1))
        .map(|name| {
            std::env::set_var("SAFE_SHOT_NAME", name);
            std::env::set_var("SAFE_SHOT_DIR", std::env::var("SAFE_SHOT_DIR").unwrap_or_else(|_| "/shots".into()));
            ShotRequest { name: name.clone(), out_dir: std::env::var("SAFE_SHOT_DIR").unwrap() }
        });
    let demo = shot.is_some() || args.iter().any(|a| a == "--demo");
    if demo {
        std::env::set_var("SAFE_DATA_DIR", std::env::temp_dir().join("SafeDemoData").to_string_lossy().to_string());
    }
    let preset_dialog = std::env::var("SAFE_SHOT_DIALOG").ok();

    let mut viewport = eframe::egui::ViewportBuilder::default()
        // A normal desktop window: big enough for the cards without scrolling, resizable,
        // and it can go full screen from the title bar like any other program.
        // note 26: reopen at the size it was left at (falls back to the default 600x820).
        .with_inner_size(safe_core::ui::load_window_size().unwrap_or([600.0, 820.0]))
        .with_min_inner_size([460.0, 560.0])
        .with_resizable(true)
        .with_decorations(false)
        .with_transparent(true)
        .with_icon(std::sync::Arc::new(eframe::egui::IconData {
            rgba: safe_core::icons::shield_rgba(64, false),
            width: 64,
            height: 64,
        }))
        .with_title("Safe");
    if minimized && shot.is_none() {
        viewport = viewport.with_visible(true); // hidden after first frame (tray mode)
    }

    let options = eframe::NativeOptions { viewport, ..Default::default() };

    eframe::run_native(
        "Safe",
        options,
        Box::new(move |cc| {
            let mut app = SafeApp::new(cc, minimized && shot.is_none(), shot.clone(), demo);
            if let Some(d) = &preset_dialog {
                app.preset_dialog(d);
            }
            Ok(Box::new(app))
        }),
    )
    .unwrap_or_else(|e| {
        eprintln!("Safe UI error: {}", e);
    });
}
