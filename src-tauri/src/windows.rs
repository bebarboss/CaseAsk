//! Main window, widget and system tray.
//!
//! - closing the main window (X) only hides it; the app keeps watching from the tray,
//!   and the widget comes back folded to its title bar
//! - while the main window is open the widget steps aside
//! - the widget: borderless, always on top, not in the taskbar, pinned to the bottom-right
//!   corner of the primary screen's work area (above the taskbar), a fixed gap from the edges

use crate::config;
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WindowEvent};

pub const MAIN: &str = "main";
pub const WIDGET: &str = "widget";
const TRAY: &str = "caseask-tray";

/// Widget sizes in logical px: full card, and folded to its title bar.
const WIDGET_FULL: (f64, f64) = (320.0, 320.0);
const WIDGET_FOLDED: (f64, f64) = (320.0, 42.0);
/// Gap from the right and bottom edges of the work area, logical px.
const WIDGET_MARGIN: f64 = 12.0;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WidgetVisible {
    visible: bool,
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    // the widget steps aside while the main window is open
    if let Some(w) = app.get_webview_window(WIDGET) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            let _ = app.emit("widget-visible", WidgetVisible { visible: false });
        }
    }
}

/// Main window closed: the widget always comes back, folded.
fn restore_widget_after_main(app: &AppHandle) {
    set_widget_collapsed(app, true);
    set_widget_visible(app, true);
}

/// Size for the state, then pin to the bottom-right of the primary screen's work area.
fn place_widget(app: &AppHandle, collapsed: bool) {
    let Some(w) = app.get_webview_window(WIDGET) else { return };
    let monitor = w.primary_monitor().ok().flatten().or_else(|| w.current_monitor().ok().flatten());
    let scale = monitor.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let (lw, lh) = if collapsed { WIDGET_FOLDED } else { WIDGET_FULL };
    let size = PhysicalSize::new((lw * scale).round() as u32, (lh * scale).round() as u32);
    let _ = w.set_size(size);
    if let Some(m) = monitor {
        let area = m.work_area();
        let margin = (WIDGET_MARGIN * scale).round() as i32;
        let x = area.position.x + area.size.width as i32 - size.width as i32 - margin;
        let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}

pub fn set_widget_visible(app: &AppHandle, visible: bool) {
    let Some(w) = app.get_webview_window(WIDGET) else { return };
    if visible {
        place_widget(app, config::load(app).widget_collapsed);
        let _ = w.show();
    } else {
        let _ = w.hide();
    }
    let mut cfg = config::load(app);
    if cfg.widget_visible != visible {
        cfg.widget_visible = visible;
        let _ = config::save(app, &cfg);
        let _ = app.emit("config-changed", &cfg);
    }
    let _ = app.emit("widget-visible", WidgetVisible { visible });
}

pub fn widget_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WIDGET).and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

pub fn toggle_widget(app: &AppHandle) {
    set_widget_visible(app, !widget_visible(app));
}

/// Fold the widget to its title bar or open it; it stays pinned bottom-right,
/// so folding goes down and opening goes up.
pub fn set_widget_collapsed(app: &AppHandle, collapsed: bool) {
    place_widget(app, collapsed);
    let mut cfg = config::load(app);
    if cfg.widget_collapsed != collapsed {
        cfg.widget_collapsed = collapsed;
        let _ = config::save(app, &cfg);
        let _ = app.emit("config-changed", &cfg);
    }
}

pub fn setup(app: &AppHandle, started_by_autostart: bool) -> tauri::Result<()> {
    // main: X hides, and the folded widget takes over
    if let Some(main) = app.get_webview_window(MAIN) {
        let w = main.clone();
        main.on_window_event(move |e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
                restore_widget_after_main(w.app_handle());
            }
        });
        if !started_by_autostart {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }

    // widget
    if let Some(widget) = app.get_webview_window(WIDGET) {
        place_widget(app, config::load(app).widget_collapsed);
        let a = app.clone();
        let w = widget.clone();
        widget.on_window_event(move |e| match e {
            // screen resolution / scaling changed: pin it again
            WindowEvent::ScaleFactorChanged { .. } => place_widget(&a, config::load(&a).widget_collapsed),
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.hide();
            }
            _ => {}
        });
        // a normal start opens the main window, so the widget waits until it is closed
        if started_by_autostart {
            set_widget_collapsed(app, true);
            set_widget_visible(app, true);
        }
    }

    // tray
    let open = MenuItem::with_id(app, "open", "เปิดหน้าต่างหลัก", true, None::<&str>)?;
    let widget = MenuItem::with_id(app, "widget", "แสดง/ซ่อนวิดเจ็ต", true, None::<&str>)?;
    let logout = MenuItem::with_id(app, "logout", "ล็อกเอาท์", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "ออกจากแอป", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &widget, &sep, &logout, &quit])?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("CaseAsk")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "widget" => toggle_widget(app),
            "logout" => {
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = crate::auth::logout(a).await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Tray tooltip: how many cases are late / about to be (selected services only).
pub fn update_tray(app: &AppHandle, overdue: usize, critical: usize, state: &str) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let text = match state {
        "expired" => "CaseAsk · ต้องล็อกอินใหม่".to_string(),
        "loggedOut" => "CaseAsk · ยังไม่ได้ล็อกอิน".to_string(),
        "offline" => format!("CaseAsk · เชื่อมต่อไม่ได้ · เลยกำหนด {overdue} · ใกล้เลท {critical}"),
        _ => format!("CaseAsk · เลยกำหนด {overdue} · ใกล้เลท {critical}"),
    };
    let _ = tray.set_tooltip(Some(text));
}
