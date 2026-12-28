//! The Rune UI: tray, capsule, panel and push-to-talk hotkey. It shows the state the core reports
//! and sends the user's intents. Rune types stay inside this module.

mod capsule;
mod panel;
#[cfg(any(test, feature = "ui-check"))]
pub mod scenes;
mod tray;

use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use rune::{
    App, AppHandle, AppSpec, Color, El, Link, OverlayHandle, OverlayInput, OverlayOptions,
    OverlaySpec, RendererKind, ScreenEdge, Shortcut, ShortcutId, ShortcutPhase, Span, Tray,
    TrayEvent, TrayItem, TraySpec, Tx, text,
};

use crate::i18n;
use crate::jobs::{Job, Jobs};
use crate::search;
use crate::voice::{self, PhaseInfo, Prompt, Turn, UiSink, Voice};
use capsule::Capsule;
use panel::{Core, Panel};
use tray::{Animator, Face};

const APP_ID: &str = "com.manox.app";
/// How long the voice actor waits for the UI thread to register a hotkey.
const REGISTER_LIMIT: Duration = Duration::from_secs(2);
const PANEL_SIZE: (f32, f32) = (420.0, 640.0);

/// For `stop_jobs`, which Rune calls without arguments.
static RUNNING: OnceLock<(tokio::runtime::Handle, Jobs)> = OnceLock::new();

/// Runs the app until the tray item for quitting. A second launch opens the panel of the first one and returns.
pub fn run() {
    if !rune::single_instance(APP_ID) {
        return;
    }
    #[cfg(windows)]
    rune::set_app_icon_resource(1); // manox.rc
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .expect("tokio runtime");

    let mut app = App::new(AppSpec {
        poll: Some(panel::poll),
        ..AppSpec::new("Manox", PANEL_SIZE, Panel::default, panel::view)
    })
    .args([]) // Rune must not read our command line
    .windowless()
    .centered()
    .release_gpu_when_closed()
    .recover_panics_with(|_, _, cx| panel::failed(cx))
    .on_reopen(|s, _, _| {
        if let Some(core) = &s.core {
            open_panel(&core.app, false);
        }
        true
    });
    let handle = app.handle();
    let capsule = app.overlay(
        OverlaySpec::new("Manox", capsule::ONE_LINE, capsule::view)
            .edge(ScreenEdge::Bottom)
            .margin(12.0)
            .options(OverlayOptions {
                input: OverlayInput::None,
                ..Default::default()
            })
            // The CPU renderer needs a third of the memory of the GPU one.
            .renderer(RendererKind::Cpu),
        Capsule {
            panel: Some(handle.clone()),
            ..Default::default()
        },
    );
    let size = Arc::new(Mutex::new(capsule::ONE_LINE));
    let (shown, shown_size) = (capsule.clone(), size.clone());
    let app = app.on_displays(move |_, _| replace_capsule(shown.clone(), shown_size.clone()));

    let tray = Arc::new(Mutex::new(None));
    let sink = Sink {
        panel: handle.clone(),
        capsule: capsule.clone(),
        size,
        icon: Animator::new(tray.clone()),
        tray: tray.clone(),
        voice: None,
        hotkeys: Vec::new(),
    };
    let (voice, jobs) = voice::start(rt.handle().clone(), |voice| {
        Box::new(Sink {
            voice: Some(voice),
            ..sink
        })
    });
    let answers = (jobs.clone(), rt.handle().clone());
    capsule.update(move |c, _| c.jobs = Some(answers));
    let _ = RUNNING.set((rt.handle().clone(), jobs.clone()));
    rune::fast_exit(stop_jobs);
    let core = Core {
        voice: voice.clone(),
        jobs,
        rt: rt.handle().clone(),
        app: handle.clone(),
    };
    handle.update(move |s, _| {
        core.voice.ui_ready();
        s.connect(core);
    });

    let panel = handle.clone();
    let built = Tray::new(
        TraySpec::new(APP_ID, "Manox", tray::icon(Face::Idle))
            .tooltip("Manox")
            .menu(tray_menu(false)),
        move |event| match event {
            TrayEvent::Activate { .. } => open_panel(&handle, false),
            TrayEvent::Menu(id) => match id.as_str() {
                "listen" => voice.toggle(),
                "open" => open_panel(&handle, false),
                "settings" => open_panel(&handle, true),
                "quit" => handle.quit(),
                _ => {}
            },
            _ => {}
        },
    );
    match built {
        Ok(t) => *tray.lock().unwrap() = Some(t),
        Err(e) => {
            // Without a tray icon the panel is the only way in.
            eprintln!("tray icon failed: {e}");
            open_panel(&panel, false);
        }
    }
    app.run();
}

/// Runs on every quit, before the process ends: no worker process may outlive Manox. The windows
/// are already hidden, so waiting here (3 s at most) blocks nothing.
fn stop_jobs() {
    if let Some((rt, jobs)) = RUNNING.get() {
        rt.block_on(jobs.stop());
    }
}

fn open_panel(app: &AppHandle<Panel>, settings: bool) {
    app.open();
    app.focus();
    app.update(move |s, tx| s.shown(settings, tx));
}

/// Opens the panel at the answer of search `n`.
fn open_found(app: &AppHandle<Panel>, n: u32) {
    open_panel(app, false);
    app.update(move |s, tx| s.show_found(n, tx));
}

/// Opens a page in the browser. Only a press of the user gets here.
fn open_web(url: &str, tx: &mut Tx) {
    if search::is_web(url) {
        let _ = tx.open_url_redacted(url);
    }
}

/// One text of `start` and the links (label, address), each a tab stop. Labels are foreign text.
fn links(start: &str, links: impl IntoIterator<Item = (String, String)>, color: Color) -> El {
    let mut line = start.to_owned();
    let mut found: Vec<(Range<usize>, String)> = Vec::new();
    for (label, url) in links {
        if !found.is_empty() {
            line.push_str(" · ");
        }
        found.push((line.len()..line.len() + label.len(), url));
        line.push_str(&label);
    }
    let spans: Vec<Span> = found
        .iter()
        .map(|(r, _)| Span::new(r.start, r.end).color(color))
        .collect();
    let mut el = text(line).spans(spans);
    for (range, url) in found {
        el = el.link(Link::new(range, url));
    }
    el.on_link(|_: &mut Panel, url, tx| open_web(url, tx))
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

/// Puts the capsule back at the bottom centre after a display change. Windows updates the DPI of
/// an idle overlay only when its size really changes, and Rune places it after that; both resizes
/// in one frame would cancel out (github.com/anomalyco/rune/issues/11882).
fn replace_capsule(capsule: OverlayHandle<Capsule>, size: Arc<Mutex<(f32, f32)>>) {
    std::thread::spawn(move || {
        let (w, h) = *size.lock().unwrap();
        capsule.resize((w + 2.0, h));
        std::thread::sleep(Duration::from_millis(100));
        capsule.resize(*size.lock().unwrap());
    });
}

/// The voice actor's way to the UI. Every call runs on the actor thread.
struct Sink {
    panel: AppHandle<Panel>,
    capsule: OverlayHandle<Capsule>,
    /// Of the capsule, for `replace_capsule`.
    size: Arc<Mutex<(f32, f32)>>,
    tray: Arc<Mutex<Option<Tray>>>,
    icon: Animator,
    voice: Option<Voice>,
    /// At most two while the hotkey changes: the old and the new one.
    hotkeys: Vec<(Shortcut, ShortcutId)>,
}

impl UiSink for Sink {
    fn phase(&mut self, info: &PhaseInfo) {
        self.icon.show(Face::of(info));
        let size = capsule::size(info);
        *self.size.lock().unwrap() = size;
        if capsule::lines(info) == 0 {
            self.capsule.hide();
        } else {
            self.capsule.resize(size);
            self.capsule.show();
        }
        self.capsule.set_input(if capsule::takes_clicks(info) {
            OverlayInput::All
        } else {
            OverlayInput::None
        });
        let (a, b) = (info.clone(), info.clone());
        self.capsule.update(move |c, _| c.set_phase(a));
        self.panel.update(move |s, _| s.phase = Some(b));
    }

    fn caption(&mut self, text: &str) {
        let text = text.to_owned();
        self.capsule.update(move |c, _| c.set_caption(&text));
    }

    fn level(&mut self, mic: f32, out: f32) {
        self.capsule.update(move |c, _| c.set_level(mic, out));
    }

    fn turn(&mut self, turn: Turn) {
        self.panel.update(move |s, _| s.add_turn(turn));
    }

    fn latency(&mut self, ms: u64) {
        self.panel.update(move |s, _| s.latency = Some(ms));
    }

    fn listening(&mut self, on: bool) {
        if let Some(tray) = &*self.tray.lock().unwrap() {
            tray.set_menu(tray_menu(on));
        }
        self.panel.update(move |s, _| s.listening = on);
    }

    fn job(&mut self, job: &Job) {
        let job = job.clone();
        self.panel.update(move |s, _| s.show_job(job));
    }

    fn prompt(&mut self, prompt: Prompt) {
        open_panel(&self.panel, false);
        self.panel.update(move |s, tx| s.prompt(prompt, tx));
    }

    fn register_hotkey(&mut self, hotkey: &str) -> Result<bool, &'static str> {
        let shortcut: Shortcut = hotkey.parse().map_err(|_| "hotkey_invalid")?;
        if self.hotkeys.iter().any(|(s, _)| *s == shortcut) {
            return Ok(false);
        }
        let voice = self.voice.clone().ok_or("hotkey_taken")?;
        // Registration needs the running event loop, so it goes through the UI thread.
        let (tx, rx) = mpsc::channel();
        let app = self.panel.clone();
        let wanted = shortcut.clone();
        self.panel.update(move |_, _| {
            let result = app.register_hold_shortcut(wanted, move |_, event, _| {
                voice.ptt(event.phase == ShortcutPhase::Pressed)
            });
            // Nobody waits any more: do not keep a hotkey the core reports as taken.
            if let Err(mpsc::SendError(Ok(id))) = tx.send(result) {
                let _ = app.unregister_shortcut(id);
            }
        });
        match rx.recv_timeout(REGISTER_LIMIT) {
            Ok(Ok(id)) => {
                self.hotkeys.push((shortcut, id));
                Ok(true)
            }
            _ => Err("hotkey_taken"),
        }
    }

    fn unregister_hotkey(&mut self, hotkey: &str) {
        let Ok(shortcut) = hotkey.parse::<Shortcut>() else {
            return;
        };
        if let Some(i) = self.hotkeys.iter().position(|(s, _)| *s == shortcut) {
            let (_, id) = self.hotkeys.remove(i);
            let _ = self.panel.unregister_shortcut(id);
        }
    }
}
