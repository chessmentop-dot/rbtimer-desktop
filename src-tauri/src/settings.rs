//! RBTimer Desktop — desktop-shell settings (persisted JSON next to the app config).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    pub hotkeys: Hotkeys,
    pub panel: PanelCfg,
    pub general: GeneralCfg,
    pub geometry: Geometry,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            hotkeys: Hotkeys::default(),
            panel: PanelCfg::default(),
            general: GeneralCfg::default(),
            geometry: Geometry::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub panel: String,
    pub start_pause: String,
    pub restart: String,
    pub main: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            panel: "Ctrl+Alt+B".into(),
            start_pause: "Ctrl+Alt+Space".into(),
            restart: "Ctrl+Alt+R".into(),
            main: "Ctrl+Alt+L".into(),
        }
    }
}

/// Default set (and display order) of the mini-panel timer buttons.
/// Must stay in sync with DEFAULT_BTNS in ui/mini.html.
pub const DEFAULT_BUTTONS: &[&str] =
    &["pause", "stop", "skip", "confirm", "p1", "p5", "m1", "quick"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelCfg {
    /// preferred panel width in logical px (height follows user resize)
    pub width: f64,
    pub opacity: f64,
    pub theme: String,
    pub accent: String,
    pub corner: String,
    pub pin_top: bool,
    pub show_sessions: bool,
    pub show_presets: bool,
    pub compact: bool,
    /// ids of the timer buttons shown in the panel (user-picked in the drawer)
    pub buttons: Vec<String>,
}

impl Default for PanelCfg {
    fn default() -> Self {
        Self {
            width: 340.0,
            opacity: 1.0,
            theme: "auto".into(),
            accent: "#7c8bff".into(),
            corner: "free".into(),
            pin_top: true,
            show_sessions: true,
            show_presets: true,
            compact: false,
            buttons: DEFAULT_BUTTONS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralCfg {
    pub autostart: bool,
    pub start_hidden: bool,
    pub notify: bool,
}

impl Default for GeneralCfg {
    fn default() -> Self {
        Self {
            autostart: false,
            start_hidden: false,
            notify: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Geometry {
    pub mini: Option<WinGeo>,
    pub main: Option<WinGeo>,
}

/// Window geometry in logical pixels (DPI-independent).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WinGeo {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("desktop.json")
}

pub fn load(dir: &Path) -> DesktopSettings {
    match std::fs::read_to_string(config_path(dir)) {
        Ok(txt) => serde_json::from_str(&txt).unwrap_or_default(),
        Err(_) => DesktopSettings::default(),
    }
}

pub fn save(dir: &Path, s: &DesktopSettings) -> Result<(), String> {
    let p = config_path(dir);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let txt = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&p, txt).map_err(|e| e.to_string())
}

/// Recursively merge `patch` into `base` (objects merge, everything else replaces).
pub fn merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(slot) if slot.is_object() && v.is_object() => merge_json(slot, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}
