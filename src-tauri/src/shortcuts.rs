//! RBTimer Desktop — global hotkeys (configurable, registered via the shortcut plugin).

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::settings::DesktopSettings;

/// Normalize a user-facing shortcut ("Ctrl+Alt+B") into plugin syntax ("ctrl+alt+b").
/// Returns None when the string carries no usable key.
pub fn normalize(raw: &str) -> Option<String> {
    let (mut ctrl, mut alt, mut shift, mut sup) = (false, false, false, false);
    let mut key = String::new();
    for part in raw.split('+') {
        match part.trim().to_lowercase().as_str() {
            "ctrl" | "control" | "cmdorctrl" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "super" | "win" | "meta" | "windows" => sup = true,
            "" => {}
            k => key = k.to_string(),
        }
    }
    if key.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if ctrl { parts.push("ctrl"); }
    if alt { parts.push("alt"); }
    if shift { parts.push("shift"); }
    if sup { parts.push("super"); }
    parts.push(key.as_str());
    Some(parts.join("+"))
}

/// (Re)register all configured global shortcuts.
pub fn apply_all(app: &AppHandle, s: &DesktopSettings) -> Result<(), String> {
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;

    let list = [
        ("panel", s.hotkeys.panel.as_str()),
        ("start_pause", s.hotkeys.start_pause.as_str()),
        ("restart", s.hotkeys.restart.as_str()),
        ("main", s.hotkeys.main.as_str()),
    ];
    for (action, raw) in list {
        let Some(norm) = normalize(raw) else { continue };
        let act = action.to_string();
        gs.on_shortcut(norm.as_str(), move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                crate::dispatch_action(app, &act);
            }
        })
        .map_err(|e| format!("{action} ({raw}): {e}"))?;
    }
    Ok(())
}
