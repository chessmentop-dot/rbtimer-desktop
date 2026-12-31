//! RBTimer Desktop — shared application state.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::menu::CheckMenuItem;
use tauri::tray::TrayIcon;

use crate::settings::{DesktopSettings, WinGeo};

/// Handles we keep around to update the tray at runtime.
pub struct TrayRefs {
    pub pin: CheckMenuItem<tauri::Wry>,
    pub autostart: CheckMenuItem<tauri::Wry>,
    pub tray: TrayIcon<tauri::Wry>,
}

/// Latest-known geometry of the windows (logical px), collected from window events.
#[derive(Default)]
pub struct GeoBuf {
    pub mini: Option<WinGeo>,
    pub main: Option<WinGeo>,
}

#[derive(Default)]
pub struct AppState {
    pub settings: Mutex<DesktopSettings>,
    /// hotkey actions queued until the main-window bridge reports readiness
    pub pending: Mutex<Vec<String>>,
    pub geo: Mutex<GeoBuf>,
    pub tray: Mutex<Option<TrayRefs>>,
    /// main-window bridge is ready (window.__RBDesktop exists)
    pub ready: AtomicBool,
    /// a timer is currently running (drives tray icon + heartbeat)
    pub running: AtomicBool,
    /// an alarm is currently active (drives heartbeat too)
    pub alarm: AtomicBool,
    /// mini panel drawer is expanded (affects saved geometry)
    pub expanded: AtomicBool,
    /// geometry needs flushing to disk
    pub dirty: AtomicBool,
}

impl AppState {
    pub fn set_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}
