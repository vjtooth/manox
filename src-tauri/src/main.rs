// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod diagnostics;
#[allow(dead_code)] // the Rune gate binary uses the rest
mod i18n;
mod platform;
mod secrets;
mod settings;
mod talker;
mod voice;

use secrets::{SecretStatus, Secrets};
use settings::Settings;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl,
    WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::ShortcutState;
use voice::{SettingsView, Turn, Voice, VoiceState};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Handled before the Tauri builder: diagnose never opens windows or reaches a running instance.
    if args.iter().any(|a| a == "--diagnose") {
        platform::attach_parent_console();
        std::process::exit(diagnostics::run(args.iter().any(|a| a == "--json")));
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        platform::attach_parent_console();
        if args.get(i + 1).map(String::as_str) != Some("voice") {
            eprintln!("usage: manox --selftest voice [--json]");
            std::process::exit(2);
        }
        std::process::exit(talker::selftest::run(args.iter().any(|a| a == "--json")));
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
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    // Only one shortcut is ever registered: the push-to-talk hotkey.
                    let pressed = event.state == ShortcutState::Pressed;
                    app.state::<Voice>().ptt(pressed);
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            secret_status,
            secret_set,
            secret_delete,
            panel_hide,
            panel_show,
            settings_get,
            settings_set,
            voice_state,
            listen_set,
            consent_accept,
            prompt_dismiss,
            transcript_get
        ])
        .setup(|app| {
            let listen = setup_tray(app.handle())?;
            voice::manage(app.handle(), listen);
            place_capsule(app.handle(), false, false)?;
            if let Some(capsule) = app.get_webview_window("capsule") {
                capsule.show()?;
            }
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

/// Bottom centre of the primary work area. Collapsed while idle, expanded in the voice phases.
/// Click-through unless `clickable` (the error phase, where a click opens the panel).
fn place_capsule(app: &AppHandle, expanded: bool, clickable: bool) -> tauri::Result<()> {
    let Some(capsule) = app.get_webview_window("capsule") else {
        return Ok(());
    };
    let (w, h) = if expanded {
        (320.0, 44.0)
    } else {
        (96.0, 24.0)
    };
    capsule.set_size(LogicalSize::new(w, h))?;
    if let Some(monitor) = capsule.primary_monitor()? {
        let area = monitor.work_area();
        let size = capsule.outer_size()?;
        let margin = (12.0 * monitor.scale_factor()) as i32;
        let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
        let y = area.position.y + area.size.height as i32 - size.height as i32 - margin;
        capsule.set_position(PhysicalPosition::new(x, y))?;
    }
    capsule.set_ignore_cursor_events(!clickable)
}

/// Builds the tray and returns its listening item, whose text the voice controller updates.
fn setup_tray(app: &AppHandle) -> tauri::Result<MenuItem<tauri::Wry>> {
    let listen = MenuItem::with_id(app, "listen", i18n::TRAY_LISTEN_START, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &listen,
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
            "listen" => app.state::<Voice>().toggle(),
            "open" => show_panel(app, false),
            "settings" => show_panel(app, true),
            // No child processes in app mode yet, so exiting the process ends everything.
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
    Ok(listen)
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
async fn secret_set(voice: State<'_, Voice>, name: String, value: String) -> Result<(), String> {
    Secrets::os()
        .and_then(|s| s.set(&name, &value))
        .map_err(|e| e.code().to_string())?;
    if name == "gemini" {
        voice.key_saved();
    }
    Ok(())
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

/// The capsule calls this when clicked in the error phase.
#[tauri::command]
async fn panel_show(app: AppHandle) {
    show_panel(&app, false);
}

#[tauri::command]
async fn settings_get(voice: State<'_, Voice>) -> Result<SettingsView, String> {
    voice.settings_view().await.ok_or_else(|| "io".into())
}

/// Error codes: `hotkey_invalid`, `hotkey_taken`, `io`, plus `no_key` / `consent` from a restart.
/// `settings.voice_consent` is ignored: `withdraw_consent: true` withdraws it, and only
/// `consent_accept` grants it.
#[tauri::command]
async fn settings_set(
    voice: State<'_, Voice>,
    settings: Settings,
    withdraw_consent: bool,
) -> Result<(), String> {
    voice
        .set_settings(settings, withdraw_consent)
        .await
        .map_err(String::from)
}

#[tauri::command]
async fn voice_state(voice: State<'_, Voice>) -> Result<VoiceState, String> {
    voice.state().await.ok_or_else(|| "io".into())
}

/// Error codes: `no_key` (the panel switches to Settings), `consent` (the panel shows the disclosure).
#[tauri::command]
async fn listen_set(voice: State<'_, Voice>, on: bool) -> Result<(), String> {
    voice.listen(on).await.map_err(String::from)
}

#[tauri::command]
async fn consent_accept(voice: State<'_, Voice>) -> Result<(), String> {
    voice.consent_accept().await.map_err(String::from)
}

#[tauri::command]
async fn prompt_dismiss(voice: State<'_, Voice>) -> Result<(), String> {
    voice.dismiss_prompt();
    Ok(())
}

#[tauri::command]
async fn transcript_get(voice: State<'_, Voice>) -> Result<Vec<Turn>, String> {
    Ok(voice.transcript().await)
}
