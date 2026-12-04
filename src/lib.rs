// Safe - core library shared by the app (safe) and the rescue tool (safe-rescue).

/// The one version string. It must equal the git tag, the release title, the README,
/// the exe VERSIONINFO resource and the in-app label.
pub const VERSION: &str = "2027.0.0.0";

pub mod audit;
pub mod auth;
pub mod i18n;
pub mod icons;
pub mod model;
pub mod protect;
pub mod theme;
pub mod ui;
pub mod ui_dialogs;
pub mod ui_views;
pub mod vault;
pub mod win;
