//! User preferences for Halta GUI (zoom direction, sensitivity, canvas behavior).
//!
//! Persists to a lightweight `key=value` file in the platform config directory on
//! desktop builds; stays purely in-memory on WebAssembly and during unit tests.

pub const MIN_ZOOM_SENSITIVITY_PCT: u8 = 4;
pub const MAX_ZOOM_SENSITIVITY_PCT: u8 = 30;
pub const DEFAULT_ZOOM_SENSITIVITY_PCT: u8 = 12;

/// Application-wide user preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    /// When `false` (default), scrolling the wheel up zooms in and scrolling down zooms out.
    /// When `true`, the wheel zoom direction is inverted.
    pub invert_zoom_scroll: bool,
    /// Zoom percentage step applied per mouse-wheel tick (`4..=30`, default `12`).
    pub zoom_sensitivity_pct: u8,
    /// Cull non-selected transition labels and state subtitles below 48% zoom.
    pub hide_labels_at_low_zoom: bool,
    /// Automatically fit the machine graph into the viewport when opening a document.
    pub auto_fit_on_open: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            invert_zoom_scroll: false,
            zoom_sensitivity_pct: DEFAULT_ZOOM_SENSITIVITY_PCT,
            hide_labels_at_low_zoom: true,
            auto_fit_on_open: true,
        }
    }
}

impl Preferences {
    /// Multiplicative zoom factor per scroll tick (e.g. `12%` -> `1.12`).
    pub fn zoom_factor(self) -> f32 {
        1.0 + (self.zoom_sensitivity_pct.clamp(MIN_ZOOM_SENSITIVITY_PCT, MAX_ZOOM_SENSITIVITY_PCT)
            as f32)
            / 100.0
    }

    pub fn set_zoom_sensitivity_pct(&mut self, pct: u8) {
        self.zoom_sensitivity_pct = pct.clamp(MIN_ZOOM_SENSITIVITY_PCT, MAX_ZOOM_SENSITIVITY_PCT);
    }

    pub fn to_config_string(&self) -> String {
        format!(
            "invert_zoom_scroll={}\nzoom_sensitivity={}\nhide_labels_at_low_zoom={}\nauto_fit_on_open={}\n",
            self.invert_zoom_scroll,
            self.zoom_sensitivity_pct,
            self.hide_labels_at_low_zoom,
            self.auto_fit_on_open,
        )
    }

    pub fn from_config_str(text: &str) -> Self {
        let mut prefs = Self::default();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                continue;
            };
            match key.trim() {
                "invert_zoom_scroll" => {
                    if let Some(b) = parse_bool(val) {
                        prefs.invert_zoom_scroll = b;
                    }
                }
                "zoom_sensitivity" => {
                    if let Some(pct) = parse_zoom_sensitivity(val) {
                        prefs.set_zoom_sensitivity_pct(pct);
                    }
                }
                "hide_labels_at_low_zoom" => {
                    if let Some(b) = parse_bool(val) {
                        prefs.hide_labels_at_low_zoom = b;
                    }
                }
                "auto_fit_on_open" => {
                    if let Some(b) = parse_bool(val) {
                        prefs.auto_fit_on_open = b;
                    }
                }
                _ => {}
            }
        }
        prefs
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn load_persisted() -> Self {
        let Some(path) = config_file_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(path) {
            Ok(content) => Self::from_config_str(&content),
            Err(_) => Self::default(),
        }
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub fn load_persisted() -> Self {
        Self::default()
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn save_persisted(&self) {
        let Some(path) = config_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, self.to_config_string());
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub fn save_persisted(&self) {}
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_zoom_sensitivity(s: &str) -> Option<u8> {
    let trimmed = s.trim();
    if let Ok(n) = trimmed.parse::<u8>() {
        return Some(n);
    }
    match trimmed {
        "slow" => Some(6),
        "normal" => Some(12),
        "fast" => Some(22),
        _ => None,
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn config_file_path() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(appdata).join("halta").join("preferences.conf"));
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return Some(
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("halta")
                    .join("preferences.conf"),
            );
        }
    }

    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("halta").join("preferences.conf"));
    }
    std::env::var_os("HOME").map(|h| {
        PathBuf::from(h)
            .join(".config")
            .join("halta")
            .join("preferences.conf")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_serialization() {
        let prefs = Preferences {
            invert_zoom_scroll: true,
            zoom_sensitivity_pct: 24,
            hide_labels_at_low_zoom: false,
            auto_fit_on_open: false,
        };
        let serialized = prefs.to_config_string();
        assert_eq!(Preferences::from_config_str(&serialized), prefs);
    }

    #[test]
    fn preferences_clamp_and_ignore_unknown_lines() {
        let raw = "# comment\ninvert_zoom_scroll=true\nunknown_key=abc\nbad_line\nzoom_sensitivity=99\n";
        let parsed = Preferences::from_config_str(raw);
        assert!(parsed.invert_zoom_scroll);
        assert_eq!(parsed.zoom_sensitivity_pct, MAX_ZOOM_SENSITIVITY_PCT);
        assert!(parsed.hide_labels_at_low_zoom);
        assert!(parsed.auto_fit_on_open);
    }
}
