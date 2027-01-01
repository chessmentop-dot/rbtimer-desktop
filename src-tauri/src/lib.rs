//! RBTimer Desktop — Tauri 2 shell around the original RB تایمر web app.
//!
//! Architecture:
//! • MAIN window  = the untouched original app; its engine is the single source
//!   of truth. The window is hidden-to-tray instead of closed, so the engine
//!   (worker tick driver) keeps counting in the background.
//! • MINI window  = floating always-on-top panel; an async client of the engine
//!   (rb:cmd → rb:res) fed by rb:ev broadcasts.
//! • Rust shell   = tray, global hotkeys, notifications, autostart, single
//!   instance, panel customization (desktop.json), heartbeat insurance tick.

mod commands;
mod settings;
mod shortcuts;
mod state;
mod tray;

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{Listener, Manager};

use state::AppState;

/* ---------------- window helpers ---------------- */

/// Ensure a window is actually reachable on some connected monitor; if it is
/// entirely off-screen (e.g. restored minimized "-32000" coordinates or a
/// disconnected secondary monitor), recenter it so it can never get lost.
fn heal_position(win: &tauri::WebviewWindow) {
    let Ok(pos) = win.outer_position() else { return };
    let Ok(sz) = win.outer_size() else { return };
    let Ok(monitors) = win.available_monitors() else { return };
    if monitors.is_empty() {
        return;
    }
    let (w, h) = (sz.width as i32, sz.height as i32);
    let visible = monitors.iter().any(|m| {
        let (mx, my) = (m.position().x, m.position().y);
        let (mw, mh) = (m.size().width as i32, m.size().height as i32);
        let ix = pos.x.max(mx);
        let iy = pos.y.max(my);
        let ix2 = (pos.x + w).min(mx + mw);
        let iy2 = (pos.y + h).min(my + mh);
        // require at least 120×120 px of the window on some monitor
        ix2 - ix >= 120 && iy2 - iy >= 120
    });
    if !visible {
        let _ = win.center();
    }
}

/// Toggle mini panel visibility (hotkey / tray left-click / tray menu).
pub fn toggle_mini(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        match w.is_visible() {
            Ok(true) => {
                let _ = w.hide();
            }
            _ => focus_panel(app),
        }
    }
}

/// Show + focus the mini panel (second app launch, hotkey "show" path).
pub fn focus_panel(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        heal_position(&w);
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        heal_position(&w);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Evaluate JS inside the main window (safe from any thread).
fn eval_main(app: &tauri::AppHandle, js: &str) {
    let h = app.clone();
    let owned = js.to_string();
    let _ = h.clone().run_on_main_thread(move || {
        if let Some(w) = h.get_webview_window("main") {
            let _ = w.eval(&owned);
        }
    });
}

/// Entry point for tray-menu actions and global hotkeys.
pub fn dispatch_action(app: &tauri::AppHandle, action: &str) {
    match action {
        "panel" => toggle_mini(app),
        "main" => show_main(app),
        other => {
            let st = app.state::<AppState>();
            if !st.ready.load(Ordering::Relaxed) {
                st.pending.lock().unwrap().push(other.to_string());
                return;
            }
            eval_main(app, &format!("window.__RBDesktop && window.__RBDesktop.hotkey('{other}')"));
        }
    }
}

/* ---------------- event wiring ---------------- */

fn setup_listeners(app: &tauri::AppHandle) {
    let h = app.clone();
    app.listen_any("rb:ev", move |ev| {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(ev.payload()) else {
            return;
        };
        let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let payload = v.get("payload").cloned().unwrap_or(serde_json::Value::Null);
        let st = h.state::<AppState>();
        match name.as_str() {
            "timer:changed" => {
                let running = payload.get("status").and_then(|x| x.as_str()) == Some("running");
                st.running.store(running, Ordering::Relaxed);
                tray::set_running_icon(&h, running);
            }
            "timer:restored" => {
                let running =
                    payload.pointer("/focus/status").and_then(|x| x.as_str()) == Some("running");
                st.running.store(running, Ordering::Relaxed);
                tray::set_running_icon(&h, running);
            }
            "alarm:show" => {
                st.alarm.store(true, Ordering::Relaxed);
                let kind = payload.get("kind").and_then(|x| x.as_str()).unwrap_or("");
                let notify = st.settings.lock().unwrap().general.notify;
                if notify && (kind == "end" || kind == "step") {
                    use tauri_plugin_notification::NotificationExt;
                    let title = payload
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("تایمر تمام شد");
                    let body = payload.get("body").and_then(|x| x.as_str()).unwrap_or("");
                    let icon = if kind == "end" { "🏁" } else { "🔔" };
                    let _ = h
                        .notification()
                        .builder()
                        .title(format!("{icon} {title}"))
                        .body(body)
                        .show();
                }
                if kind == "end" || kind == "step" {
                    position_alarm_window(&h);
                    if let Some(aw) = h.get_webview_window("alarm") {
                        let _ = aw.show();
                    }
                }
            }
            "alarm:clear" => {
                st.alarm.store(false, Ordering::Relaxed);
                if let Some(aw) = h.get_webview_window("alarm") {
                    let _ = aw.hide();
                }
            }
            _ => {}
        }
    });

    let h2 = app.clone();
    app.listen_any("rb:ready", move |_ev| {
        let st = h2.state::<AppState>();
        st.ready.store(true, Ordering::Relaxed);
        let pending: Vec<String> = std::mem::take(&mut *st.pending.lock().unwrap());
        for a in pending {
            dispatch_action(&h2, &a);
        }
    });
}

/* ---------------- background threads ---------------- */

fn spawn_threads(app: &tauri::AppHandle) {
    // Heartbeat insurance: while something counts down (or an alarm is active),
    // nudge the engine every second — keeps alarm precision even if the worker
    // driver were throttled by the OS. Duplicate ticks are harmless (timestamp math).
    let h = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(1000));
        let st = h.state::<AppState>();
        let busy = st.running.load(Ordering::Relaxed) || st.alarm.load(Ordering::Relaxed);
        if !busy {
            continue;
        }
        let hh = h.clone();
        let _ = hh.clone().run_on_main_thread(move || {
            if let Some(w) = hh.get_webview_window("main") {
                let _ = w.eval("window.__RBDesktop && window.__RBDesktop.tick()");
            }
        });
    });

    // Debounced geometry saver for the mini panel.
    let h = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(1200));
        let st = h.state::<AppState>();
        if !st.dirty.swap(false, Ordering::Relaxed) {
            continue;
        }
        commands::save_now(&h);
    });
}

/// Place the alarm popup near the bottom-right; stack it above the mini panel
/// when that one is visible, so both stay on screen together.
fn position_alarm_window(app: &tauri::AppHandle) {
    let Some(aw) = app.get_webview_window("alarm") else { return };
    let Ok(asz) = aw.outer_size() else { return };
    let Ok(scale) = aw.scale_factor() else { return };
    let margin = (14.0 * scale) as i32;

    // monitor bounds: prefer the screen the mini panel lives on, else the
    // alarm window's monitor, else a sane 1920×1080 fallback
    let (mx, my, mw, mh) = match app
        .get_webview_window("mini")
        .and_then(|m| m.current_monitor().ok().flatten())
        .or_else(|| aw.current_monitor().ok().flatten())
    {
        Some(mon) => (
            mon.position().x,
            mon.position().y,
            mon.size().width as i32,
            mon.size().height as i32,
        ),
        None => (0, 0, 1920, 1080),
    };

    let mut y = my + mh - asz.height as i32 - margin;
    if let Some(mini) = app.get_webview_window("mini") {
        if let Ok(true) = mini.is_visible() {
            if let Ok(mp) = mini.outer_position() {
                y = mp.y - asz.height as i32 - 8;
            }
        }
    }
    let x = mx + mw - asz.width as i32 - margin;
    let _ = aw.set_position(tauri::PhysicalPosition::new(x.max(mx), y.max(my)));
}

/// Record mini-panel / main-window geometry from window events (main thread context).
fn record_geo(window: &tauri::Window) {
    let app = window.app_handle();
    let st = app.state::<AppState>();
    let Ok(scale) = window.scale_factor() else { return };
    let Ok(p) = window.outer_position() else { return };
    let Ok(sz) = window.outer_size() else { return };
    // never persist minimized/off-screen captures — Windows reports
    // (-32000, -32000) for minimized windows; saving that would restore
    // the window off-screen on the next launch
    if p.x < -16000 || p.y < -16000 || sz.width < 220 || sz.height < 170 {
        return;
    }
    let label = window.label();
    let mut h = sz.height as f64 / scale;
    if label == "mini" && st.expanded.load(Ordering::Relaxed) {
        h -= 200.0; // store the collapsed height so restarts start collapsed
    }
    let geo = settings::WinGeo {
        x: p.x as f64 / scale,
        y: p.y as f64 / scale,
        w: sz.width as f64 / scale,
        h: h.max(180.0),
    };
    match label {
        "mini" => {
            st.geo.lock().unwrap().mini = Some(geo);
            st.set_dirty();
        }
        "main" => {
            st.geo.lock().unwrap().main = Some(geo);
            st.set_dirty();
        }
        _ => {}
    }
}

/* ---------------- app bootstrap ---------------- */

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            // second launch → bring the floating panel to front (quick access)
            focus_panel(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_desktop_settings,
            commands::set_desktop_settings,
            commands::panel_op,
            commands::rb_meta,
        ])
        .setup(|app| {
            let app = app.handle();
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            let s = settings::load(&dir);
            *app.state::<AppState>().settings.lock().unwrap() = s.clone();

            // main window (declared in tauri.conf.json, visible:false)
            if !s.general.start_hidden {
                show_main(app);
            }

            // mini panel window — always created hidden
            let (bw, bh) = commands::default_panel_size();
            let mut wb = tauri::WebviewWindowBuilder::new(
                app,
                "mini",
                tauri::WebviewUrl::App("mini.html".into()),
            )
            .title("RB پنل")
            .inner_size(bw, bh)
            .min_inner_size(260.0, commands::min_panel_h())
            .decorations(false)
            .transparent(true)
            .resizable(true)
            .always_on_top(s.panel.pin_top)
            .skip_taskbar(true)
            .visible(false)
            .shadow(true);
            let mini_geo = s.geometry.mini.filter(|g| g.x > -16000.0 && g.y > -16000.0);
            match mini_geo {
                Some(g) => {
                    wb = wb
                        .position(g.x, g.y)
                        .inner_size(g.w.max(260.0), g.h.max(commands::min_panel_h()));
                }
                None => {
                    // default: bottom-right corner of the primary monitor
                    if let Some(main) = app.get_webview_window("main") {
                        if let Ok(Some(mon)) = main.primary_monitor() {
                            let scale = mon.scale_factor();
                            let lx = ((mon.position().x as f64 + mon.size().width as f64) / scale)
                                - bw
                                - 12.0;
                            let ly = ((mon.position().y as f64 + mon.size().height as f64) / scale)
                                - bh
                                - 12.0;
                            wb = wb.position(lx.max(0.0), ly.max(0.0));
                        }
                    }
                }
            }
            let mini = wb.build()?;
            let _ = mini.hide();

            // alarm popup window — shown by the shell when an alarm fires
            let _alarm = tauri::WebviewWindowBuilder::new(
                app,
                "alarm",
                tauri::WebviewUrl::App("alarm.html".into()),
            )
            .title("RB هشدار")
            .inner_size(360.0, 168.0)
            .decorations(false)
            .transparent(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .shadow(true)
            .build()?;

            // restore the main window geometry from the previous run — dropping
            // obviously-invalid captures (minimized windows report -32000)
            if let Some(g) = s.geometry.main.filter(|g| g.x > -16000.0 && g.y > -16000.0) {
                if let Some(m) = app.get_webview_window("main") {
                    let scale = m.scale_factor().unwrap_or(1.0);
                    let _ = m.set_size(tauri::PhysicalSize::new(
                        (g.w.max(760.0) * scale) as u32,
                        (g.h.max(560.0) * scale) as u32,
                    ));
                    let _ = m.set_position(tauri::PhysicalPosition::new(
                        (g.x * scale) as i32,
                        (g.y * scale) as i32,
                    ));
                }
            }

            tray::build(app, &s)?;

            if let Err(e) = commands::apply(app, &s) {
                eprintln!("[rbtimer] apply settings: {e}");
            }

            setup_listeners(app);
            spawn_threads(app);

            Ok(())
        })
        .on_window_event(|window, event| match event {
            // both windows live in the tray — closing hides them
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                let label = window.label();
                if label == "mini" || label == "main" {
                    record_geo(window);
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building RBTimer Desktop")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                commands::save_now(app);
            }
        });
}
