//! RBTimer Desktop — commands exposed to the frontend + settings application logic.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use tauri_plugin_autostart::ManagerExt;

use crate::settings::{self, DesktopSettings};
use crate::state::AppState;
use crate::{show_main, toggle_mini};

const PANEL_BASE_W: f64 = 340.0;
const PANEL_BASE_H: f64 = 272.0;
const PANEL_MIN_H: f64 = 180.0;
const EXPAND_DELTA: f64 = 200.0;

pub fn config_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

/* ---------------- commands ---------------- */

#[tauri::command]
pub fn get_desktop_settings(state: State<'_, AppState>) -> DesktopSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
pub fn rb_meta(app: AppHandle) -> Value {
    json!({ "version": app.package_info().version.to_string(), "name": "RBTimer Desktop" })
}

#[tauri::command]
pub fn set_desktop_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<DesktopSettings, String> {
    let mut cur =
        serde_json::to_value(state.settings.lock().unwrap().clone()).map_err(|e| e.to_string())?;
    settings::merge_json(&mut cur, &patch);
    let merged: DesktopSettings = serde_json::from_value(cur).map_err(|e| e.to_string())?;
    commit(&app, &state, merged.clone())?;
    Ok(merged)
}

fn commit(app: &AppHandle, state: &State<'_, AppState>, s: DesktopSettings) -> Result<(), String> {
    apply(app, &s)?;
    settings::save(&config_dir(app)?, &s)?;
    *state.settings.lock().unwrap() = s.clone();
    let _ = app.emit("rb:desktop", &s);
    Ok(())
}

/// Apply a settings snapshot to the live shell (hotkeys, autostart, window props, tray).
pub fn apply(app: &AppHandle, s: &DesktopSettings) -> Result<(), String> {
    crate::shortcuts::apply_all(app, s)?;

    let al = app.autolaunch();
    let is_on = al.is_enabled().unwrap_or(false);
    if s.general.autostart && !is_on {
        al.enable().map_err(|e| e.to_string())?;
    } else if !s.general.autostart && is_on {
        al.disable().map_err(|e| e.to_string())?;
    }

    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.set_always_on_top(s.panel.pin_top);
    }

    {
        let st = app.state::<AppState>();
        let guard = st.tray.lock().unwrap();
        if let Some(t) = guard.as_ref() {
            let _ = t.pin.set_checked(s.panel.pin_top);
            let _ = t.autostart.set_checked(s.general.autostart);
        }
    }

    if s.panel.corner != "free" {
        snap(app, &s.panel.corner)?;
    }
    Ok(())
}

#[tauri::command]
pub fn panel_op(app: AppHandle, state: State<'_, AppState>, op: String, arg: Option<String>) -> Result<Value, String> {
    match op.as_str() {
        "hide" => {
            if let Some(w) = app.get_webview_window("mini") {
                let _ = w.hide();
            }
        }
        "toggle" => toggle_mini(&app),
        "main" => show_main(&app),
        "snap" => {
            let corner = arg.as_deref().unwrap_or("free").to_string();
            let mut s = state.settings.lock().unwrap().clone();
            s.panel.corner = corner;
            commit(&app, &state, s)?;
        }
        "expand" => set_expanded(&app, arg.as_deref() == Some("1"))?,
        "reset_geo" => {
            if let Some(w) = app.get_webview_window("mini") {
                let _ = w.center();
                let _ = w.set_size(PhysicalSize::new(
                    (PANEL_BASE_W * w.scale_factor().unwrap_or(1.0)) as u32,
                    (PANEL_BASE_H * w.scale_factor().unwrap_or(1.0)) as u32,
                ));
            }
        }
        "set_width" => {
            let wpx: f64 = arg
                .as_deref()
                .and_then(|s| s.parse().ok())
                .unwrap_or(PANEL_BASE_W);
            let w = wpx.clamp(260.0, 640.0);
            if let Some(wdw) = app.get_webview_window("mini") {
                let scale = wdw.scale_factor().unwrap_or(1.0);
                let h = wdw
                    .outer_size()
                    .map(|s| s.height)
                    .unwrap_or((PANEL_BASE_H * scale) as u32);
                let _ = wdw.set_size(PhysicalSize::new((w * scale) as u32, h));
                let mut s = state.settings.lock().unwrap().clone();
                s.panel.width = w;
                commit(&app, &state, s)?;
            }
        }
        "quit" => quit_app(&app),
        other => return Err(format!("unknown panel_op: {other}")),
    }
    Ok(json!({ "ok": true }))
}

/* ---------------- helpers ---------------- */

/// Snap the mini panel to a screen corner ("tl" | "tr" | "bl" | "br").
pub fn snap(app: &AppHandle, corner: &str) -> Result<(), String> {
    if corner == "free" {
        return Ok(());
    }
    let Some(w) = app.get_webview_window("mini") else { return Ok(()) };
    let mon = w
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let size = w.outer_size().map_err(|e| e.to_string())?;
    let scale = w.scale_factor().map_err(|e| e.to_string())?;
    let m = (12.0 * scale) as i32;
    let mx = mon.position().x;
    let my = mon.position().y;
    let mw = mon.size().width as i32;
    let mh = mon.size().height as i32;
    let ww = size.width as i32;
    let wh = size.height as i32;
    let (x, y) = match corner {
        "tl" => (mx + m, my + m),
        "tr" => (mx + mw - ww - m, my + m),
        "bl" => (mx + m, my + mh - wh - m),
        "br" => (mx + mw - ww - m, my + mh - wh - m),
        _ => return Ok(()),
    };
    w.set_position(PhysicalPosition::new(x.max(mx), y.max(my)))
        .map_err(|e| e.to_string())
}

/// Grow/shrink the mini panel window when the advanced drawer opens/closes.
fn set_expanded(app: &AppHandle, expanded: bool) -> Result<(), String> {
    let st = app.state::<AppState>();
    st.expanded.store(expanded, Ordering::Relaxed);
    let Some(w) = app.get_webview_window("mini") else { return Ok(()) };
    let scale = w.scale_factor().map_err(|e| e.to_string())?;
    let size = w.outer_size().map_err(|e| e.to_string())?;
    let delta = (EXPAND_DELTA * scale) as u32;
    let new_h = if expanded {
        size.height + delta
    } else {
        size.height.saturating_sub(delta)
    };
    let _ = w.set_size(PhysicalSize::new(size.width, new_h));

    // keep the panel anchored when it sits in a bottom corner
    let corner = st.settings.lock().unwrap().panel.corner.clone();
    if corner == "bl" || corner == "br" {
        if let Ok(pos) = w.outer_position() {
            let dy = if expanded { delta as i32 } else { -(delta as i32) };
            let _ = w.set_position(PhysicalPosition::new(pos.x, pos.y - dy));
        }
    }
    Ok(())
}

pub fn toggle_pin(app: &AppHandle) {
    let s = {
        let st = app.state::<AppState>();
        let mut s = st.settings.lock().unwrap().clone();
        s.panel.pin_top = !s.panel.pin_top;
        s
    };
    let state = app.state::<AppState>();
    let _ = commit(app, &state, s);
}

pub fn toggle_autostart(app: &AppHandle) {
    let s = {
        let st = app.state::<AppState>();
        let mut s = st.settings.lock().unwrap().clone();
        s.general.autostart = !s.general.autostart;
        s
    };
    let state = app.state::<AppState>();
    let _ = commit(app, &state, s);
}

pub fn quit_app(app: &AppHandle) {
    save_now(app);
    app.exit(0);
}

/// Flush the latest window geometry into the settings file.
pub fn save_now(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (mini, main) = {
        let g = st.geo.lock().unwrap();
        (g.mini, g.main)
    };
    let mut s = st.settings.lock().unwrap().clone();
    if let Some(g) = mini {
        s.geometry.mini = Some(g);
    }
    if let Some(g) = main {
        s.geometry.main = Some(g);
    }
    if let Ok(dir) = config_dir(app) {
        let _ = settings::save(&dir, &s);
    }
}

/// Panel default size constants (used by window creation in lib.rs).
pub const fn default_panel_size() -> (f64, f64) {
    (PANEL_BASE_W, PANEL_BASE_H)
}

/// Minimum panel height guard.
pub const fn min_panel_h() -> f64 {
    PANEL_MIN_H
}
