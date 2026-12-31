//! RBTimer Desktop — system tray (menu, click-to-toggle panel, live icon state).

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::settings::DesktopSettings;
use crate::state::{AppState, TrayRefs};
use crate::{dispatch_action, show_main, toggle_mini};

pub fn build(app: &AppHandle, s: &DesktopSettings) -> Result<(), Box<dyn std::error::Error>> {
    let panel = MenuItem::with_id(app, "panel", "نمایش/مخفی‌کردن پنل شناور", true, None::<&str>)?;
    let run = MenuItem::with_id(app, "start_pause", "شروع/توقف تایمر", true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", "شروع مجدد تایمر فعلی", true, None::<&str>)?;
    let silence = MenuItem::with_id(app, "silence", "قطع صدای هشدار", true, None::<&str>)?;
    let mainw = MenuItem::with_id(app, "main", "بازکردن پنجرهٔ اصلی", true, None::<&str>)?;
    let pin = CheckMenuItem::with_id(app, "pin", "همیشه رو (Always on Top)", true, s.panel.pin_top, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(app, "autostart", "شروع خودکار با ویندوز", true, s.general.autostart, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "خروج از برنامه", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[&panel, &run, &restart, &silence, &sep1, &mainw, &sep2, &pin, &autostart, &sep3, &quit],
    )?;

    let tray = TrayIconBuilder::with_id("rbtimer-tray")
        .icon(tauri::include_image!("icons/tray-idle.png"))
        .tooltip("RB تایمر")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "panel" => toggle_mini(app),
            "start_pause" => dispatch_action(app, "start_pause"),
            "restart" => dispatch_action(app, "restart"),
            "silence" => dispatch_action(app, "silence"),
            "main" => show_main(app),
            "pin" => crate::commands::toggle_pin(app),
            "autostart" => crate::commands::toggle_autostart(app),
            "quit" => crate::commands::quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_mini(tray.app_handle());
            }
        })
        .build(app)?;

    let st = app.state::<AppState>();
    *st.tray.lock().unwrap() = Some(TrayRefs { pin, autostart, tray });
    Ok(())
}

/// Swap the tray icon/tooltip to reflect the timer state.
pub fn set_running_icon(app: &AppHandle, running: bool) {
    let st = app.state::<AppState>();
    let guard = st.tray.lock().unwrap();
    if let Some(t) = guard.as_ref() {
        let img = if running {
            tauri::include_image!("icons/tray-run.png")
        } else {
            tauri::include_image!("icons/tray-idle.png")
        };
        let _ = t.tray.set_icon(Some(img));
        let tip = if running { "RB تایمر — در حال اجرا" } else { "RB تایمر" };
        let _ = t.tray.set_tooltip(Some(tip.to_string()));
    }
}
