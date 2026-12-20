// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostics;
mod i18n;
mod platform;
mod secrets;

use secrets::{SecretStatus, Secrets};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Handled before the Tauri builder: diagnose never opens windows or reaches a running instance.
    if args.iter().any(|a| a == "--diagnose") {
        platform::attach_parent_console();
        std::process::exit(diagnostics::run(args.iter().any(|a| a == "--json")));
    }
    // A second launch started by the user may pass its foreground right to the running instance.
    platform::allow_foreground_handoff();
    run_app();
}

fn run_app() {
    tauri::Builder::default()
        // Must be the first plugin: a second launch shows our panel and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_panel(app, false)
        }))
        .invoke_handler(tauri::generate_handler![
            secret_status,
            secret_set,
            secret_delete,
            panel_hide
        ])
        .setup(|app| {
            setup_tray(app.handle())?;
            show_capsule(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// The panel is created on open and destroyed on hide (close, Esc): a hidden WebView2 panel
/// costs more idle RAM than the footprint budget allows (design decision 7).
fn show_panel(app: &AppHandle, settings: bool) {
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.unminimize();
        let _ = panel.show();
        let _ = panel.set_focus();
        let _ = app.emit_to("panel", "panel-shown", settings);
        return;
    }
    let url = if settings {
        "index.html#settings"
    } else {
        "index.html"
    };
    let _ = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App(url.into()))
        .title("Manox")
        .inner_size(420.0, 640.0)
        .center()
        .focused(true)
        .build();
}

/// Bottom centre of the primary work area, click-through while idle, shown without taking focus.
fn show_capsule(app: &AppHandle) -> tauri::Result<()> {
    let Some(capsule) = app.get_webview_window("capsule") else {
        return Ok(());
    };
    if let Some(monitor) = capsule.primary_monitor()? {
        let area = monitor.work_area();
        let size = capsule.outer_size()?;
        let margin = (12.0 * monitor.scale_factor()) as i32;
        let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
        let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
        capsule.set_position(PhysicalPosition::new(x, y))?;
    }
    capsule.set_ignore_cursor_events(true)?;
    capsule.show()
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", i18n::TRAY_OPEN_PANEL, true, None::<&str>)?,
            &MenuItem::with_id(app, "settings", i18n::TRAY_SETTINGS, true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", i18n::TRAY_QUIT, true, None::<&str>)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Manox")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_panel(app, false),
            "settings" => show_panel(app, true),
            // M0 starts no child processes in app mode, so exiting the process ends everything.
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_panel(tray.app_handle(), false);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

// IPC. Key values only travel UI -> core; nothing here returns or logs them.
// async: keychain calls run off the main thread, so a slow keychain cannot freeze the UI.

#[tauri::command]
async fn secret_status() -> Result<SecretStatus, String> {
    Secrets::os()
        .and_then(|s| s.status())
        .map_err(|e| e.code().into())
}

#[tauri::command]
async fn secret_set(name: String, value: String) -> Result<(), String> {
    Secrets::os()
        .and_then(|s| s.set(&name, &value))
        .map_err(|e| e.code().into())
}

#[tauri::command]
async fn secret_delete(name: String) -> Result<(), String> {
    Secrets::os()
        .and_then(|s| s.delete(&name))
        .map_err(|e| e.code().into())
}

// async: window changes from a sync command can deadlock on Windows.
#[tauri::command]
async fn panel_hide(app: AppHandle) {
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.close();
    }
}
