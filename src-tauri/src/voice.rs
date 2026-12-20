//! The voice controller: listening on/off, push-to-talk, audio streams and the talker session.
//! It owns all voice state; the UI only receives events and sends intents.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
use tokio::sync::mpsc;

use crate::audio::{self, AudioError, Capture, Playback, Resampler, Shared};
use crate::i18n;
use crate::secrets::Secrets;
use crate::settings::{self, ListenMode, Settings};
use crate::talker::protocol::{ENDPOINT, ServerEvent};
use crate::talker::session::{self, Cmd, Event};

const TRANSCRIPT_CAP: usize = 500;
/// Level events and the speaking → idle check run at this rate, only while listening is on.
const TICK: Duration = Duration::from_millis(50);
/// Retry a missing microphone every this many ticks (1 s).
const MIC_RETRY_TICKS: u32 = 20;
/// Audio chunks are dropped when fewer command slots than this are free, so control messages fit.
const CONTROL_RESERVE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Listening,
    Speaking,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Turn {
    /// `user` or `talker`.
    pub who: &'static str,
    pub text: String,
    /// Milliseconds since the Unix epoch.
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PhaseInfo {
    pub phase: Phase,
    /// Error code for the UI (`no_network`, `no_mic`, `no_key`), when `phase` is `error`.
    pub reason: Option<&'static str>,
    /// Server or OS detail for the panel, never shown in the capsule.
    pub detail: String,
    /// Push-to-talk hotkey, empty in always-listening mode.
    pub hotkey: String,
}

#[derive(Serialize)]
pub struct VoiceState {
    pub listening: bool,
    #[serde(flatten)]
    pub phase: PhaseInfo,
    /// What the panel must show: `consent` or `no_key`.
    pub pending: Option<&'static str>,
}

#[derive(Serialize)]
pub struct SettingsView {
    pub settings: Settings,
    /// `settings.json` was damaged at start and moved to `settings.json.bak`.
    pub damaged: bool,
    /// The saved hotkey could not be registered at start.
    pub hotkey_taken: bool,
}

struct Running {
    cmd: mpsc::Sender<Cmd>,
    tasks: [JoinHandle<()>; 3],
    playback: Option<Playback>,
    resampler: Resampler,
}

impl Drop for Running {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

struct Inner {
    settings: Settings,
    damaged: bool,
    hotkey_taken: bool,
    session: Option<Running>,
    capture: Option<Capture>,
    ptt_held: bool,
    offline: Option<String>,
    no_mic: bool,
    no_key: bool,
    pending: Option<&'static str>,
    shown: Option<PhaseInfo>,
    transcript: VecDeque<Turn>,
    user_text: String,
    talker_text: String,
    released_at: Option<Instant>,
    ticks: u32,
}

pub struct Voice {
    inner: Mutex<Inner>,
    audio: Arc<Shared>,
    path: PathBuf,
    tray_item: OnceLock<MenuItem<Wry>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Voice {
    pub fn load() -> Self {
        let path = settings::default_path().unwrap_or_else(|| PathBuf::from("settings.json"));
        let (settings, damaged) = settings::load(&path);
        let audio = Arc::new(Shared::default());
        audio
            .headphones
            .store(settings.headphones, Ordering::Relaxed);
        Self {
            inner: Mutex::new(Inner {
                settings,
                damaged,
                hotkey_taken: false,
                session: None,
                capture: None,
                ptt_held: false,
                offline: None,
                no_mic: false,
                no_key: false,
                pending: None,
                shown: None,
                transcript: VecDeque::new(),
                user_text: String::new(),
                talker_text: String::new(),
                released_at: None,
                ticks: 0,
            }),
            audio,
            path,
            tray_item: OnceLock::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_tray_item(&self, item: MenuItem<Wry>) {
        let _ = self.tray_item.set(item);
    }

    /// Registers the saved hotkey at start. A conflict is reported in Settings.
    pub fn register_hotkey(&self, app: &AppHandle) {
        let mut g = self.lock();
        let ok = g
            .settings
            .hotkey
            .parse::<Shortcut>()
            .is_ok_and(|s| app.global_shortcut().register(s).is_ok());
        g.hotkey_taken = !ok;
    }

    pub fn state(&self) -> VoiceState {
        let g = self.lock();
        VoiceState {
            listening: g.session.is_some(),
            phase: self.phase_info(&g),
            pending: g.pending,
        }
    }

    pub fn settings_view(&self) -> SettingsView {
        let g = self.lock();
        SettingsView {
            settings: g.settings.clone(),
            damaged: g.damaged,
            hotkey_taken: g.hotkey_taken,
        }
    }

    pub fn transcript(&self) -> Vec<Turn> {
        self.lock().transcript.iter().cloned().collect()
    }

    pub fn toggle(self: &Arc<Self>, app: &AppHandle) {
        let listening = self.lock().session.is_some();
        if listening {
            self.stop(app);
        } else {
            let _ = self.start(app);
        }
    }

    /// Starts listening. Errors: `consent` (panel shows the disclosure, checked first),
    /// `no_key` (panel opens on Settings; no connection is attempted).
    pub fn start(self: &Arc<Self>, app: &AppHandle) -> Result<(), &'static str> {
        let mut g = self.lock();
        if g.session.is_some() {
            return Ok(());
        }
        if !g.settings.voice_consent {
            g.pending = Some("consent");
            drop(g);
            crate::show_panel(app, false);
            let _ = app.emit_to("panel", "voice://prompt", "consent");
            return Err("consent");
        }
        let key = match Secrets::os().and_then(|s| s.get("gemini")) {
            Ok(Some(k)) => k,
            _ => {
                g.no_key = true;
                g.pending = Some("no_key");
                self.refresh(app, &mut g);
                drop(g);
                crate::show_panel(app, true);
                let _ = app.emit_to("panel", "voice://prompt", "no_key");
                return Err("no_key");
            }
        };
        g.no_key = false;
        g.pending = None;
        let cfg = session::Config {
            url: ENDPOINT.into(),
            key,
            model: g.settings.model.clone(),
            voice: g.settings.voice.clone(),
            push_to_talk: g.settings.listen_mode == ListenMode::PushToTalk,
        };
        let (cmd_tx, cmd_rx) = mpsc::channel(64);
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
        let session_task = tauri::async_runtime::spawn(session::run(cfg, cmd_rx, ev_tx));
        let (me, a) = (self.clone(), app.clone());
        let events_task = tauri::async_runtime::spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                me.on_event(&a, ev);
            }
        });
        let (me, a) = (self.clone(), app.clone());
        let tick_task = tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(TICK);
            loop {
                interval.tick().await;
                me.on_tick(&a);
            }
        });
        let playback = Playback::start(&self.audio).ok();
        let rate = playback.as_ref().map_or(audio::TALKER_OUT_RATE, |p| p.rate);
        g.session = Some(Running {
            cmd: cmd_tx,
            tasks: [session_task, events_task, tick_task],
            playback,
            resampler: Resampler::new(audio::TALKER_OUT_RATE, rate),
        });
        if g.settings.listen_mode == ListenMode::Always {
            self.open_capture(&mut g);
        }
        self.listening_changed(app, true);
        self.refresh(app, &mut g);
        Ok(())
    }

    pub fn stop(&self, app: &AppHandle) {
        let mut g = self.lock();
        g.capture = None;
        g.session = None;
        g.ptt_held = false;
        g.offline = None;
        g.no_mic = false;
        g.user_text.clear();
        g.talker_text.clear();
        g.released_at = None;
        self.audio.flush();
        self.listening_changed(app, false);
        self.refresh(app, &mut g);
    }

    pub fn consent_accept(self: &Arc<Self>, app: &AppHandle) -> Result<(), &'static str> {
        {
            let mut g = self.lock();
            g.settings.voice_consent = true;
            g.pending = None;
            settings::save(&self.path, &g.settings).map_err(|_| "io")?;
        }
        self.start(app)
    }

    pub fn dismiss_prompt(&self) {
        self.lock().pending = None;
    }

    /// A Gemini key was saved: clear the missing-key error.
    pub fn key_saved(&self, app: &AppHandle) {
        let mut g = self.lock();
        g.no_key = false;
        if g.pending == Some("no_key") {
            g.pending = None;
        }
        self.refresh(app, &mut g);
    }

    /// Applies new settings at once. Errors: `hotkey_invalid`, `hotkey_taken`, `io`.
    pub fn set_settings(
        self: &Arc<Self>,
        app: &AppHandle,
        mut new: Settings,
    ) -> Result<(), &'static str> {
        let restart = {
            let mut g = self.lock();
            // Consent is only given through the disclosure.
            new.voice_consent = g.settings.voice_consent;
            new.hotkey = new.hotkey.trim().to_string();
            if new.hotkey != g.settings.hotkey || g.hotkey_taken {
                let shortcut: Shortcut = new.hotkey.parse().map_err(|_| "hotkey_invalid")?;
                let gs = app.global_shortcut();
                if !gs.is_registered(shortcut) {
                    // Register the new one first: on a conflict the old hotkey stays active.
                    gs.register(shortcut).map_err(|_| "hotkey_taken")?;
                    if !g.hotkey_taken
                        && let Ok(old) = g.settings.hotkey.parse::<Shortcut>()
                    {
                        let _ = gs.unregister(old);
                    }
                }
                g.hotkey_taken = false;
            }
            settings::save(&self.path, &new).map_err(|_| "io")?;
            self.audio
                .headphones
                .store(new.headphones, Ordering::Relaxed);
            let old = std::mem::replace(&mut g.settings, new);
            g.damaged = false;
            let s = &g.settings;
            let changed =
                old.model != s.model || old.voice != s.voice || old.listen_mode != s.listen_mode;
            g.session.is_some() && changed
        };
        if restart {
            // A new mode or model needs a new `setup`, so a new session.
            self.stop(app);
            self.start(app)?;
        } else {
            let mut g = self.lock();
            self.refresh(app, &mut g);
        }
        Ok(())
    }

    /// Push-to-talk hotkey pressed or released.
    pub fn ptt(self: &Arc<Self>, app: &AppHandle, pressed: bool) {
        if self.lock().settings.listen_mode != ListenMode::PushToTalk {
            return;
        }
        let idle = self.lock().session.is_none();
        // Holding the hotkey while listening is off starts listening; audio queues until connected.
        if pressed && idle && self.start(app).is_err() {
            return;
        }
        let mut g = self.lock();
        if pressed == g.ptt_held || g.session.is_none() {
            return; // key repeat, or a release without a press
        }
        g.ptt_held = pressed;
        let cmd = g.session.as_ref().unwrap().cmd.clone();
        if pressed {
            g.user_text.clear();
            let _ = cmd.try_send(Cmd::ActivityStart);
            self.open_capture(&mut g);
        } else {
            g.capture = None;
            let _ = cmd.try_send(Cmd::ActivityEnd);
            g.released_at = Some(Instant::now());
        }
        self.refresh(app, &mut g);
    }

    fn open_capture(&self, g: &mut Inner) {
        let Some(s) = &g.session else { return };
        let tx = s.cmd.clone();
        match Capture::start(&self.audio, move |pcm| {
            if tx.capacity() > CONTROL_RESERVE {
                let _ = tx.try_send(Cmd::Audio(pcm));
            }
        }) {
            Ok(c) => {
                g.capture = Some(c);
                g.no_mic = false;
            }
            Err(e) => {
                g.capture = None;
                g.no_mic = e == AudioError::NoMic || e == AudioError::Device;
            }
        }
    }

    fn wants_capture(g: &Inner) -> bool {
        g.session.is_some() && (g.settings.listen_mode == ListenMode::Always || g.ptt_held)
    }

    fn on_tick(&self, app: &AppHandle) {
        let mut g = self.lock();
        g.ticks = g.ticks.wrapping_add(1);
        // A stream error (device lost, default device changed): rebuild on the new default devices.
        if self.audio.broken.swap(false, Ordering::Relaxed) {
            if let Some(s) = g.session.as_mut() {
                s.playback = Playback::start(&self.audio).ok();
                let rate = s
                    .playback
                    .as_ref()
                    .map_or(audio::TALKER_OUT_RATE, |p| p.rate);
                s.resampler = Resampler::new(audio::TALKER_OUT_RATE, rate);
            }
            if g.capture.take().is_some() {
                self.open_capture(&mut g);
            }
        }
        if Self::wants_capture(&g) && g.capture.is_none() && g.ticks.is_multiple_of(MIC_RETRY_TICKS)
        {
            self.open_capture(&mut g);
        }
        self.refresh(app, &mut g);
        let phase = g.shown.as_ref().map(|p| p.phase);
        if matches!(phase, Some(Phase::Listening | Phase::Speaking)) {
            let (mic, out) = self.audio.levels();
            let _ = app.emit_to(
                "capsule",
                "audio://level",
                serde_json::json!({ "mic": mic, "out": out }),
            );
        }
    }

    fn on_event(&self, app: &AppHandle, ev: Event) {
        let mut g = self.lock();
        match ev {
            Event::Connected => g.offline = None,
            Event::Offline(reason) => g.offline = Some(reason),
            Event::Server(ServerEvent::Audio(bytes)) => {
                if let Some(t) = g.released_at.take() {
                    eprintln!("[talker] first_audio_ms={}", t.elapsed().as_millis());
                }
                if let Some(s) = g.session.as_mut() {
                    let mut out = Vec::new();
                    s.resampler.process(&audio::pcm16_to_f32(&bytes), &mut out);
                    self.audio.enqueue(&out);
                }
            }
            Event::Server(ServerEvent::InputText(t)) => g.user_text.push_str(&t),
            Event::Server(ServerEvent::OutputText(t)) => {
                g.talker_text.push_str(&t);
                let _ = app.emit("talker://caption", g.talker_text.trim());
            }
            Event::Server(ServerEvent::Interrupted) => self.audio.flush(),
            Event::Server(ServerEvent::TurnComplete) => {
                let at = now_ms();
                let user = std::mem::take(&mut g.user_text);
                let talker = std::mem::take(&mut g.talker_text);
                for (who, text) in [("user", user), ("talker", talker)] {
                    let text = text.trim();
                    if text.is_empty() {
                        continue;
                    }
                    let turn = Turn {
                        who,
                        text: text.into(),
                        at,
                    };
                    let _ = app.emit("transcript://turn", &turn);
                    if g.transcript.len() == TRANSCRIPT_CAP {
                        g.transcript.pop_front();
                    }
                    g.transcript.push_back(turn);
                }
            }
            Event::Server(_) => {}
        }
        self.refresh(app, &mut g);
    }

    fn phase_info(&self, g: &Inner) -> PhaseInfo {
        let (phase, reason) = if g.no_key {
            (Phase::Error, Some("no_key"))
        } else if g.session.is_none() {
            (Phase::Idle, None)
        } else if g.offline.is_some() {
            (Phase::Error, Some("no_network"))
        } else if g.no_mic && Self::wants_capture(g) {
            (Phase::Error, Some("no_mic"))
        } else if self.audio.playing() {
            (Phase::Speaking, None)
        } else if g.capture.is_some() {
            (Phase::Listening, None)
        } else {
            (Phase::Idle, None)
        };
        let hotkey = match g.settings.listen_mode {
            ListenMode::PushToTalk => g.settings.hotkey.clone(),
            ListenMode::Always => String::new(),
        };
        PhaseInfo {
            phase,
            reason,
            detail: if reason == Some("no_network") {
                g.offline.clone().unwrap_or_default()
            } else {
                String::new()
            },
            hotkey,
        }
    }

    /// Emits `talker://phase` and resizes the capsule when the visible phase changes.
    fn refresh(&self, app: &AppHandle, g: &mut Inner) {
        let info = self.phase_info(g);
        if g.shown.as_ref() == Some(&info) {
            return;
        }
        let was = g.shown.as_ref().map(|p| p.phase);
        if was != Some(info.phase) {
            let _ =
                crate::place_capsule(app, info.phase != Phase::Idle, info.phase == Phase::Error);
        }
        let _ = app.emit("talker://phase", &info);
        g.shown = Some(info);
    }

    fn listening_changed(&self, app: &AppHandle, on: bool) {
        if let Some(item) = self.tray_item.get() {
            let _ = item.set_text(if on {
                i18n::TRAY_LISTEN_STOP
            } else {
                i18n::TRAY_LISTEN_START
            });
        }
        let _ = app.emit("voice://listening", on);
    }
}

pub fn manage(app: &AppHandle) -> Arc<Voice> {
    let v = Arc::new(Voice::load());
    app.manage(v.clone());
    v
}
