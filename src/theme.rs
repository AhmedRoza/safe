// Neon accent themes (v2.2, idea 5).
//
// The AMOLED black background and the semantic colours (green = locked, red = danger, amber =
// warning) never change: only the *accent* pair does. A theme is read once per frame into
// `SafeApp::th`, so switching costs one small struct copy, no allocations, no re-shaping.
use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Stored key in state.json.
    pub key: &'static str,
    /// Arabic label shown in settings.
    pub label: &'static str,
    /// Main accent (borders, glow, primary controls).
    pub a: Color32,
    /// Secondary accent (background blob, selection).
    pub b: Color32,
}

pub const THEMES: [Theme; 5] = [
    Theme { key: "cyan", label: "سماوي", a: Color32::from_rgb(34, 211, 238), b: Color32::from_rgb(167, 139, 250) },
    Theme { key: "violet", label: "بنفسجي", a: Color32::from_rgb(167, 139, 250), b: Color32::from_rgb(34, 211, 238) },
    Theme { key: "green", label: "أخضر", a: Color32::from_rgb(52, 211, 153), b: Color32::from_rgb(34, 211, 238) },
    Theme { key: "amber", label: "عسلي", a: Color32::from_rgb(251, 191, 36), b: Color32::from_rgb(255, 77, 109) },
    Theme { key: "red", label: "أحمر", a: Color32::from_rgb(255, 77, 109), b: Color32::from_rgb(251, 191, 36) },
];

pub fn by_key(key: &str) -> Theme {
    THEMES.iter().copied().find(|t| t.key == key).unwrap_or(THEMES[0])
}

/// Colour for a group chip: groups store a theme key.
pub fn group_color(key: &str) -> Color32 {
    by_key(key).a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_resolves_and_fallback_is_first() {
        for t in THEMES.iter() {
            assert_eq!(by_key(t.key), *t);
        }
        assert_eq!(by_key("nonsense"), THEMES[0]);
        assert_eq!(by_key(""), THEMES[0]);
    }

    #[test]
    fn accents_are_distinct() {
        for i in 0..THEMES.len() {
            for j in (i + 1)..THEMES.len() {
                assert_ne!(THEMES[i].a, THEMES[j].a);
            }
        }
    }
}
