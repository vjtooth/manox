//! Gate for the OpenSpec change `ui-rune`: the capsule, a small panel, the tray, the hold hotkey
//! and the single instance on Rune, with the real Manox core linked in. Events go to stderr so the
//! gate checks can count them. Not shipped; it goes away with the gate.

#[allow(dead_code)]
#[path = "../audio/mod.rs"]
mod audio;
#[allow(dead_code)]
#[path = "../diagnostics.rs"]
mod diagnostics;
#[allow(dead_code)]
#[path = "../i18n.rs"]
mod i18n;
#[allow(dead_code)]
#[path = "../platform/mod.rs"]
mod platform;
#[allow(dead_code)]
#[path = "../secrets.rs"]
mod secrets;
#[allow(dead_code)]
#[path = "../settings.rs"]
mod settings;
#[allow(dead_code)]
#[path = "../talker/mod.rs"]
mod talker;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use audio::{Capture, Shared};
use rune::{
    App, AppHandle, AppSpec, Cx, El, OverlayHandle, OverlayInput, OverlayOptions, OverlaySpec,
    RendererKind, ScreenEdge, SecretInput, Shortcut, ShortcutPhase, TextEdit, Tray, TrayEvent,
    TrayIcon, TrayItem, TraySpec, col, el, oklch, row, text,
};
use rune_kit::{Button, Kit, Select, SelectAppearance, SelectOption, SelectState, TextInput};
use secrets::Secrets;

const IDLE: (f32, f32) = (96.0, 24.0);
const EXPANDED: (f32, f32) = (320.0, 44.0);

struct Panel {
    handle: Option<AppHandle<Panel>>,
    key: SecretInput,
    voice: TextEdit,
    mode: String,
    mode_open: SelectState,
    status: &'static str,
}

impl Panel {
    /// Keychain calls run on a worker; the result comes back through `update`. The gate only reads
    /// the status and drops the typed value, so it can never replace a real key.
    fn save_key(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.key.clear();
        std::thread::spawn(move || {
            let status = match Secrets::os().and_then(|s| s.status()) {
                Ok(s) if s.gemini => i18n::KEY_SAVED,
                Ok(_) => i18n::KEY_MISSING,
                Err(_) => i18n::KEY_ERROR,
            };
            handle.update(move |s, _| s.status = status);
        });
    }
}

fn panel(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let mut layer = Vec::new();
    let modes = [
        SelectOption::new("push_to_talk", i18n::MODE_PTT),
        SelectOption::new("always", i18n::MODE_ALWAYS),
    ];
    let mode = Select::options("mode", modes)
        .label(i18n::MODE)
        .appearance(SelectAppearance::Field)
        .current(Some(&s.mode))
        .open_state(&s.mode_open, |s: &mut Panel| &mut s.mode_open)
        .on_choose(|s: &mut Panel, id, _| s.mode = id.to_owned())
        .build(&k, &mut layer);
    col()
        .key("panel")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .fill(k.c.bg_base)
        .on_escape(|_: &mut Panel, tx| tx.close_window())
        .child(text(i18n::TRAY_SETTINGS).color(k.c.text_strong))
        .child(
            TextInput::new(s.key.as_secure_edit())
                .label(i18n::GEMINI_KEY)
                .placeholder(i18n::KEY_PLACEHOLDER)
                .on_edit(|s: &mut Panel| s.key.as_secure_edit_mut())
                .on_submit(|s: &mut Panel, _| s.save_key())
                .build(&k)
                .key("gemini"),
        )
        .child(text(s.status).color(k.c.text_base))
        .child(
            Button::new(i18n::SAVE)
                .on_press(|s: &mut Panel| s.save_key())
                .build(&k)
                .key("save"),
        )
        .child(
            TextInput::new(&s.voice)
                .label(i18n::VOICE_FIELD)
                .on_edit(|s: &mut Panel| &mut s.voice)
                .build(&k)
                .key("voice"),
        )
        .child(mode)
        .children(layer)
}

#[derive(Default)]
struct Capsule {
    listening: bool,
    level: f32,
    hotkey: String,
}

fn capsule(c: &Capsule, _: &mut Cx<Capsule>) -> El {
    let root = row()
        .key("capsule")
        .role("status")
        .w_full()
        .h_full()
        .center_y()
        .gap(10.0)
        .px(16.0)
        .radius(22.0);
    if !c.listening {
        return root
            .label(i18n::CAPSULE_IDLE)
            .fill(oklch(0.2, 0.01, 285.0).alpha(0.55));
    }
    let bars = [0.6, 0.85, 1.0, 0.8, 0.55].iter().enumerate();
    let wave = row().center_y().gap(3.0).children(bars.map(|(i, scale)| {
        el().key(format!("bar{i}"))
            .size(4.0, 4.0 + 20.0 * (c.level * 6.0).min(1.0) * scale)
            .radius(2.0)
            .fill(oklch(0.74, 0.14, 258.0))
    }));
    root.label(i18n::CAPSULE_LISTENING)
        .fill(oklch(0.2, 0.01, 285.0).alpha(0.85))
        .child(wave)
        .child(text(format!("{} {}", i18n::LISTENING, c.hotkey)).color(oklch(0.96, 0.0, 0.0)))
}

enum Msg {
    Ptt(bool),
    /// A display was added, removed or rescaled.
    Displays,
}

/// Push-to-talk on a worker, as the voice actor does it: the UI thread never opens a device.
fn voice_worker(rx: mpsc::Receiver<Msg>, capsule: OverlayHandle<Capsule>, hotkey: String) {
    let audio = Arc::new(Shared::default());
    let mut capture = None;
    loop {
        let msg = if capture.is_some() {
            rx.recv_timeout(Duration::from_millis(50))
        } else {
            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match msg {
            Ok(Msg::Ptt(true)) => {
                capture = Capture::start(&audio, |_| {}).ok();
                eprintln!("capture open={}", capture.is_some());
                capsule.resize(EXPANDED);
                let hotkey = hotkey.clone();
                capsule.update(move |c, _| {
                    c.listening = true;
                    c.hotkey = hotkey;
                });
            }
            Ok(Msg::Ptt(false)) => {
                capture = None;
                capsule.resize(IDLE);
                capsule.update(|c, _| c.listening = false);
            }
            // Windows updates the DPI of an idle overlay only when its size really changes, and Rune
            // places the capsule after that. Both resizes in one frame would cancel out.
            Ok(Msg::Displays) => {
                let (w, h) = if capture.is_some() { EXPANDED } else { IDLE };
                capsule.resize((w + 2.0, h));
                std::thread::sleep(Duration::from_millis(100));
                capsule.resize((w, h));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let level = audio.levels().0;
                capsule.update(move |c, _| c.level = level);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn tray_menu(listening: bool) -> Vec<TrayItem> {
    let listen = if listening {
        i18n::TRAY_LISTEN_STOP
    } else {
        i18n::TRAY_LISTEN_START
    };
    vec![
        TrayItem::action("listen", listen),
        TrayItem::action("open", i18n::TRAY_OPEN_PANEL),
        TrayItem::action("settings", i18n::TRAY_SETTINGS),
        TrayItem::action("quit", i18n::TRAY_QUIT),
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    if args.iter().any(|a| a == "--diagnose") {
        std::process::exit(diagnostics::run(json));
    }
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(talker::selftest::run(json));
    }
    platform::allow_foreground_handoff();
    if !rune::single_instance("com.manox.app.gate") {
        eprintln!("second instance");
        return;
    }
    let (settings, _) = settings::load(&settings::default_path().unwrap_or_default());

    let mut app = App::new(AppSpec::new(
        "Manox",
        (420.0, 640.0),
        || Panel {
            handle: None,
            key: SecretInput::empty().single_line(),
            voice: TextEdit::new(""),
            mode: "push_to_talk".into(),
            mode_open: SelectState::default(),
            status: i18n::KEY_MISSING,
        },
        panel,
    ))
    .windowless()
    .release_gpu_when_closed()
    .recover_panics(true)
    .on_reopen(|s, visible, _| {
        eprintln!("reopen visible={visible}");
        if let Some(h) = &s.handle {
            h.open();
            h.focus();
        }
        true
    });
    let capsule = app.overlay(
        OverlaySpec::new("Manox", IDLE, capsule)
            .edge(ScreenEdge::Bottom)
            .margin(12.0)
            .options(OverlayOptions {
                input: OverlayInput::None,
                ..Default::default()
            })
            .renderer(RendererKind::Cpu),
        Capsule::default(),
    );
    let (tx, rx) = mpsc::channel();
    let displays = tx.clone();
    let app = app.on_displays(move |_, _| {
        let _ = displays.send(Msg::Displays);
    });
    let handle = app.handle();
    let h = handle.clone();
    handle.update(move |s, _| s.handle = Some(h));

    let tray: Arc<Mutex<Option<Tray>>> = Arc::default();
    let (tray_slot, h) = (tray.clone(), handle.clone());
    let listening = AtomicBool::new(false);
    let icon = TrayIcon::from_png(include_bytes!("../../icons/32x32.png")).expect("tray icon");
    let built = Tray::new(
        TraySpec::new("com.manox.app.gate", "Manox", icon)
            .tooltip("Manox")
            .menu(tray_menu(false)),
        move |event| match event {
            TrayEvent::Activate { .. } => {
                eprintln!("tray activate");
                h.open();
            }
            TrayEvent::Menu(id) => {
                eprintln!("tray menu {id}");
                match id.as_str() {
                    "listen" => {
                        let on = !listening.fetch_xor(true, Ordering::Relaxed);
                        if let Some(t) = &*tray_slot.lock().unwrap() {
                            t.set_menu(tray_menu(on));
                        }
                    }
                    "quit" => h.quit(),
                    _ => h.open(),
                }
            }
            _ => {}
        },
    );
    eprintln!("tray ok={}", built.is_ok());
    *tray.lock().unwrap() = built.ok();

    let hotkey = settings.hotkey.clone();
    let shown = capsule.clone();
    std::thread::spawn(move || voice_worker(rx, shown, hotkey));
    // Through `update`: registration needs the running loop, and is immediate on the UI thread.
    let h = handle.clone();
    handle.update(move |_, _| {
        let Ok(shortcut) = settings.hotkey.parse::<Shortcut>() else {
            return eprintln!("hotkey invalid");
        };
        let result = h.register_hold_shortcut(shortcut, move |_, event, _| {
            let pressed = event.phase == ShortcutPhase::Pressed;
            eprintln!("hotkey {}", if pressed { "pressed" } else { "released" });
            let _ = tx.send(Msg::Ptt(pressed));
        });
        eprintln!("hotkey registered={:?}", result.map(|_| ()));
    });
    capsule.show();
    app.run();
}
