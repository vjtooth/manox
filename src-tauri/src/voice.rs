//! The voice controller: listening on/off, push-to-talk, audio streams and the talker session.
//! All voice state lives on one actor thread. The main thread (tray, hotkey) and IPC commands only
//! send it messages, so nothing on the main thread waits for voice work, and keychain and audio
//! device calls never run there. The UI only receives events and sends intents.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc as std_mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::async_runtime::JoinHandle;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
use tokio::sync::{mpsc, oneshot};

use crate::audio::{self, Capture, Playback, Resampler, Shared};
use crate::i18n;
use crate::secrets::Secrets;
use crate::settings::{self, ListenMode, LoadIssue, Settings};
use crate::talker::protocol::{ENDPOINT, ServerEvent};
use crate::talker::session::{self, Cmd, Event};

const TRANSCRIPT_CAP: usize = 500;
/// Level events, device retries and the speaking → idle check run at this rate, only while listening.
const TICK: Duration = Duration::from_millis(50);
/// Retry a missing microphone or speaker every this many ticks (1 s).
const DEVICE_RETRY_TICKS: u32 = 20;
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
    /// Error code for the UI (`no_network`, `no_mic`, `no_speaker`, `no_key`), when `phase` is `error`.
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
    /// Hotkey release to first talker audio of the last push-to-talk turn.
    pub first_audio_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct SettingsView {
    pub settings: Settings,
    /// `settings.json` was damaged at start and moved to `settings.json.bak`.
    pub damaged: bool,
    /// `settings.json` exists but could not be read; changes are not saved over it.
    pub unreadable: bool,
    /// The saved hotkey could not be registered at start.
    pub hotkey_taken: bool,
}

/// Inputs of the phase decision, gathered from the actor state.
#[derive(Debug, Default, Clone, Copy)]
pub struct PhaseInputs {
    pub no_key: bool,
    pub listening: bool,
    pub offline: bool,
    pub no_mic: bool,
    pub no_speaker: bool,
    pub wants_capture: bool,
    pub playing: bool,
    pub capturing: bool,
}

/// The visible phase. Errors win over activity; a missing microphone only counts while it is wanted.
pub fn select_phase(i: &PhaseInputs) -> (Phase, Option<&'static str>) {
    if i.no_key {
        (Phase::Error, Some("no_key"))
    } else if !i.listening {
        (Phase::Idle, None)
    } else if i.offline {
        (Phase::Error, Some("no_network"))
    } else if i.no_mic && i.wants_capture {
        (Phase::Error, Some("no_mic"))
    } else if i.no_speaker {
        (Phase::Error, Some("no_speaker"))
    } else if i.playing {
        (Phase::Speaking, None)
    } else if i.capturing {
        (Phase::Listening, None)
    } else {
        (Phase::Idle, None)
    }
}

/// What a hotkey event means before any state changes.
#[derive(Debug, PartialEq, Eq)]
pub enum PttStep {
    Ignore,
    /// Listening is off: start it, then press.
    StartThenPress,
    Press,
    Release,
}

pub fn ptt_step(mode: ListenMode, listening: bool, held: bool, pressed: bool) -> PttStep {
    if mode != ListenMode::PushToTalk || pressed == held {
        return PttStep::Ignore; // always mode, key repeat, or a release without a press
    }
    match (pressed, listening) {
        (true, false) => PttStep::StartThenPress,
        (true, true) => PttStep::Press,
        (false, _) => PttStep::Release,
    }
}

/// Applies a press or release to the held flag. Returns the command to send and whether the
/// microphone must be open afterwards, or `None` when nothing changes.
pub fn ptt_apply(held: &mut bool, pressed: bool) -> Option<(Cmd, bool)> {
    if *held == pressed {
        return None;
    }
    *held = pressed;
    Some(if pressed {
        (Cmd::ActivityStart, true)
    } else {
        (Cmd::ActivityEnd, false)
    })
}

/// Consent is only raised through the disclosure. A settings change carries an explicit withdraw
/// flag; the `voice_consent` value inside the submitted settings is ignored, because the panel's
/// copy can be stale (consent accepted after it loaded the settings).
pub fn next_consent(current: bool, withdraw: bool) -> bool {
    current && !withdraw
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

type Reply<T> = oneshot::Sender<T>;
type Outcome = Result<(), &'static str>;

enum Msg {
    Toggle,
    Listen(bool, Reply<Outcome>),
    Ptt(bool),
    ConsentAccept(Reply<Outcome>),
    DismissPrompt,
    KeySaved,
    /// New settings plus the explicit "withdraw consent" flag.
    SetSettings(Box<Settings>, bool, Reply<Outcome>),
    State(Reply<VoiceState>),
    SettingsView(Reply<SettingsView>),
    Transcript(Reply<Vec<Turn>>),
    /// An event from the session with this generation; older generations are ignored.
    Session(u64, Event),
}

/// Handle kept in Tauri state. Cheap to clone, never blocks the caller.
#[derive(Clone)]
pub struct Voice {
    tx: std_mpsc::Sender<Msg>,
}

impl Voice {
    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
    }

    async fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Msg) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.send(make(tx));
        rx.await.ok()
    }

    pub fn toggle(&self) {
        self.send(Msg::Toggle);
    }

    pub fn ptt(&self, pressed: bool) {
        self.send(Msg::Ptt(pressed));
    }

    pub fn key_saved(&self) {
        self.send(Msg::KeySaved);
    }

    pub fn dismiss_prompt(&self) {
        self.send(Msg::DismissPrompt);
    }

    pub async fn listen(&self, on: bool) -> Outcome {
        self.ask(|r| Msg::Listen(on, r)).await.unwrap_or(Err("io"))
    }

    pub async fn consent_accept(&self) -> Outcome {
        self.ask(Msg::ConsentAccept).await.unwrap_or(Err("io"))
    }

    pub async fn set_settings(&self, s: Settings, withdraw_consent: bool) -> Outcome {
        self.ask(|r| Msg::SetSettings(Box::new(s), withdraw_consent, r))
            .await
            .unwrap_or(Err("io"))
    }

    pub async fn state(&self) -> Option<VoiceState> {
        self.ask(Msg::State).await
    }

    pub async fn settings_view(&self) -> Option<SettingsView> {
        self.ask(Msg::SettingsView).await
    }

    pub async fn transcript(&self) -> Vec<Turn> {
        self.ask(Msg::Transcript).await.unwrap_or_default()
    }
}

/// Starts the actor. Call on the main thread in `setup`: it registers the saved hotkey there.
pub fn manage(app: &AppHandle, tray_item: MenuItem<Wry>) -> Voice {
    let path = settings::default_path().unwrap_or_else(|| PathBuf::from("settings.json"));
    let (settings, issue) = settings::load(&path);
    let hotkey_taken = !settings
        .hotkey
        .parse::<Shortcut>()
        .is_ok_and(|s| app.global_shortcut().register(s).is_ok());
    let (tx, rx) = std_mpsc::channel();
    let audio = Arc::new(Shared::default());
    audio
        .headphones
        .store(settings.headphones, Ordering::Relaxed);
    let actor = Actor {
        app: app.clone(),
        tx: tx.clone(),
        audio,
        path,
        tray_item,
        settings,
        issue,
        hotkey_taken,
        session: None,
        generation: 0,
        capture: None,
        ptt_held: false,
        offline: None,
        no_mic: false,
        no_speaker: false,
        no_key: false,
        pending: None,
        shown: None,
        transcript: VecDeque::new(),
        user_text: String::new(),
        talker_text: String::new(),
        released_at: None,
        first_audio_ms: None,
        ticks: 0,
    };
    std::thread::Builder::new()
        .name("voice".into())
        .spawn(move || actor.run(rx))
        .expect("voice thread");
    let voice = Voice { tx };
    app.manage(voice.clone());
    voice
}

struct Running {
    cmd: mpsc::Sender<Cmd>,
    tasks: [JoinHandle<()>; 2],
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

struct Actor {
    app: AppHandle,
    tx: std_mpsc::Sender<Msg>,
    audio: Arc<Shared>,
    path: PathBuf,
    tray_item: MenuItem<Wry>,
    settings: Settings,
    issue: LoadIssue,
    hotkey_taken: bool,
    session: Option<Running>,
    generation: u64,
    capture: Option<Capture>,
    ptt_held: bool,
    offline: Option<String>,
    no_mic: bool,
    no_speaker: bool,
    no_key: bool,
    pending: Option<&'static str>,
    shown: Option<PhaseInfo>,
    transcript: VecDeque<Turn>,
    user_text: String,
    talker_text: String,
    released_at: Option<Instant>,
    first_audio_ms: Option<u64>,
    ticks: u32,
}

impl Actor {
    fn run(mut self, rx: std_mpsc::Receiver<Msg>) {
        let mut last_tick = Instant::now();
        loop {
            // Idle: block until a message. Listening: wake at least every TICK.
            let msg = if self.session.is_some() {
                match rx.recv_timeout(TICK.saturating_sub(last_tick.elapsed())) {
                    Ok(m) => Some(m),
                    Err(std_mpsc::RecvTimeoutError::Timeout) => None,
                    Err(std_mpsc::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                }
            };
            if let Some(msg) = msg {
                self.handle(msg);
            }
            if self.session.is_some() && last_tick.elapsed() >= TICK {
                last_tick = Instant::now();
                self.tick();
            }
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Toggle => {
                if self.session.is_some() {
                    self.stop();
                } else {
                    let _ = self.start();
                }
            }
            Msg::Listen(on, reply) => {
                let r = if on {
                    self.start()
                } else {
                    self.stop();
                    Ok(())
                };
                let _ = reply.send(r);
            }
            Msg::Ptt(pressed) => self.ptt(pressed),
            Msg::ConsentAccept(reply) => {
                let r = self.consent_accept();
                let _ = reply.send(r);
            }
            Msg::DismissPrompt => self.pending = None,
            Msg::KeySaved => {
                self.no_key = false;
                if self.pending == Some("no_key") {
                    self.pending = None;
                }
                self.refresh();
            }
            Msg::SetSettings(s, withdraw, reply) => {
                let r = self.set_settings(*s, withdraw);
                let _ = reply.send(r);
            }
            Msg::State(reply) => {
                let _ = reply.send(VoiceState {
                    listening: self.session.is_some(),
                    phase: self.phase_info(),
                    pending: self.pending,
                    first_audio_ms: self.first_audio_ms,
                });
            }
            Msg::SettingsView(reply) => {
                let _ = reply.send(SettingsView {
                    settings: self.settings.clone(),
                    damaged: self.issue == LoadIssue::Damaged,
                    unreadable: self.issue == LoadIssue::Unreadable,
                    hotkey_taken: self.hotkey_taken,
                });
            }
            Msg::Transcript(reply) => {
                let _ = reply.send(self.transcript.iter().cloned().collect());
            }
            Msg::Session(generation, ev) => {
                if generation == self.generation && self.session.is_some() {
                    self.on_event(ev);
                }
            }
        }
    }

    fn save_settings(&self, s: &Settings) -> Outcome {
        // An unreadable file may still hold the user's settings: never write over it.
        if self.issue == LoadIssue::Unreadable {
            return Err("io");
        }
        settings::save(&self.path, s).map_err(|_| "io")
    }

    /// Errors: `consent` (panel shows the disclosure, checked first), `no_key` (panel opens on
    /// Settings; no connection is attempted).
    fn start(&mut self) -> Outcome {
        if self.session.is_some() {
            return Ok(());
        }
        if !self.settings.voice_consent {
            self.pending = Some("consent");
            crate::show_panel(&self.app, false);
            let _ = self.app.emit_to("panel", "voice://prompt", "consent");
            return Err("consent");
        }
        let key = match Secrets::os().and_then(|s| s.get("gemini")) {
            Ok(Some(k)) => k,
            _ => {
                self.no_key = true;
                self.pending = Some("no_key");
                self.refresh();
                crate::show_panel(&self.app, true);
                let _ = self.app.emit_to("panel", "voice://prompt", "no_key");
                return Err("no_key");
            }
        };
        self.no_key = false;
        self.pending = None;
        let cfg = session::Config::new(
            ENDPOINT,
            key,
            &self.settings.model,
            &self.settings.voice,
            self.settings.listen_mode == ListenMode::PushToTalk,
        );
        self.generation += 1;
        let generation = self.generation;
        let (cmd_tx, cmd_rx) = mpsc::channel(64);
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
        let session_task = tauri::async_runtime::spawn(session::run(cfg, cmd_rx, ev_tx));
        let tx = self.tx.clone();
        let forward_task = tauri::async_runtime::spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                if tx.send(Msg::Session(generation, ev)).is_err() {
                    break;
                }
            }
        });
        self.session = Some(Running {
            cmd: cmd_tx,
            tasks: [session_task, forward_task],
            playback: None,
            resampler: Resampler::new(audio::TALKER_OUT_RATE, audio::TALKER_OUT_RATE),
        });
        self.open_playback();
        if self.settings.listen_mode == ListenMode::Always {
            self.open_capture();
        }
        self.listening_changed(true);
        self.refresh();
        Ok(())
    }

    fn stop(&mut self) {
        self.capture = None;
        self.session = None;
        self.ptt_held = false;
        self.offline = None;
        self.no_mic = false;
        self.no_speaker = false;
        self.user_text.clear();
        self.talker_text.clear();
        self.released_at = None;
        self.audio.flush();
        self.listening_changed(false);
        self.refresh();
    }

    fn consent_accept(&mut self) -> Outcome {
        let mut next = self.settings.clone();
        next.voice_consent = true;
        self.save_settings(&next)?;
        self.settings = next;
        self.pending = None;
        self.start()
    }

    /// Applies new settings at once. Errors: `hotkey_invalid`, `hotkey_taken`, `io`, and from a
    /// restart `consent` / `no_key`.
    fn set_settings(&mut self, mut new: Settings, withdraw_consent: bool) -> Outcome {
        new.voice_consent = next_consent(self.settings.voice_consent, withdraw_consent);
        new.hotkey = new.hotkey.trim().to_string();
        let gs = self.app.global_shortcut();
        let hotkey_change = new.hotkey != self.settings.hotkey || self.hotkey_taken;
        // Register the new hotkey first: on a conflict the old one stays active.
        let mut registered = None;
        if hotkey_change {
            let shortcut: Shortcut = new.hotkey.parse().map_err(|_| "hotkey_invalid")?;
            if !gs.is_registered(shortcut) {
                gs.register(shortcut).map_err(|_| "hotkey_taken")?;
                registered = Some(shortcut);
            }
        }
        // Save before dropping the old hotkey; on a save error undo the registration, so the
        // registered hotkey always matches the saved settings.
        if let Err(e) = self.save_settings(&new) {
            if let Some(s) = registered {
                let _ = gs.unregister(s);
            }
            return Err(e);
        }
        if hotkey_change {
            if registered.is_some()
                && !self.hotkey_taken
                && let Ok(old) = self.settings.hotkey.parse::<Shortcut>()
            {
                let _ = gs.unregister(old);
            }
            self.hotkey_taken = false;
        }
        self.audio
            .headphones
            .store(new.headphones, Ordering::Relaxed);
        let old = std::mem::replace(&mut self.settings, new);
        self.issue = LoadIssue::None;
        let s = &self.settings;
        if self.session.is_some() && !s.voice_consent {
            // Consent withdrawn: no audio may leave the machine any more.
            self.stop();
        } else if self.session.is_some()
            && (old.model != s.model || old.voice != s.voice || old.listen_mode != s.listen_mode)
        {
            // A new mode or model needs a new `setup`, so a new session.
            self.stop();
            self.start()?;
        } else {
            self.refresh();
        }
        Ok(())
    }

    fn ptt(&mut self, pressed: bool) {
        match ptt_step(
            self.settings.listen_mode,
            self.session.is_some(),
            self.ptt_held,
            pressed,
        ) {
            PttStep::Ignore => return,
            // Holding the hotkey while listening is off starts listening; audio queues until connected.
            PttStep::StartThenPress => {
                if self.start().is_err() {
                    return;
                }
            }
            PttStep::Press | PttStep::Release => {}
        }
        let Some((cmd, mic)) = ptt_apply(&mut self.ptt_held, pressed) else {
            return;
        };
        if let Some(s) = &self.session {
            let _ = s.cmd.try_send(cmd);
        }
        if mic {
            self.user_text.clear();
            self.open_capture();
        } else {
            self.released_at = Some(Instant::now());
            // Closing a WASAPI stream joins its thread and can take hundreds of ms; doing it here
            // would hold back the first answer audio queued behind this message.
            if let Some(c) = self.capture.take() {
                std::thread::spawn(move || drop(c));
            }
        }
        self.refresh();
    }

    fn open_capture(&mut self) {
        let Some(s) = &self.session else { return };
        let tx = s.cmd.clone();
        match Capture::start(&self.audio, move |pcm| {
            if tx.capacity() > CONTROL_RESERVE {
                let _ = tx.try_send(Cmd::Audio(pcm));
            }
        }) {
            Ok(c) => {
                self.capture = Some(c);
                self.no_mic = false;
            }
            Err(_) => {
                self.capture = None;
                self.no_mic = true;
            }
        }
    }

    fn open_playback(&mut self) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        // Queued audio was resampled for the old device, and nothing may claim to play without one.
        self.audio.flush();
        s.playback = Playback::start(&self.audio).ok();
        self.no_speaker = s.playback.is_none();
        let rate = s
            .playback
            .as_ref()
            .map_or(audio::TALKER_OUT_RATE, |p| p.rate);
        s.resampler = Resampler::new(audio::TALKER_OUT_RATE, rate);
    }

    fn wants_capture(&self) -> bool {
        self.session.is_some() && (self.settings.listen_mode == ListenMode::Always || self.ptt_held)
    }

    fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        let retry = self.ticks.is_multiple_of(DEVICE_RETRY_TICKS);
        // A stream error (device lost, default device changed): rebuild on the new default devices.
        if self.audio.broken.swap(false, Ordering::Relaxed) {
            self.open_playback();
            if self.capture.take().is_some() {
                self.open_capture();
            }
        }
        if retry && self.session.as_ref().is_some_and(|s| s.playback.is_none()) {
            self.open_playback();
        }
        if retry && self.wants_capture() && self.capture.is_none() {
            self.open_capture();
        }
        self.refresh();
        if matches!(
            self.shown.as_ref().map(|p| p.phase),
            Some(Phase::Listening | Phase::Speaking)
        ) {
            let (mic, out) = self.audio.levels();
            let _ = self.app.emit_to(
                "capsule",
                "audio://level",
                serde_json::json!({ "mic": mic, "out": out }),
            );
        }
    }

    fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Connected => self.offline = None,
            Event::Offline(reason) => self.offline = Some(reason),
            Event::Server(ServerEvent::Audio(bytes)) => {
                if let Some(t) = self.released_at.take() {
                    let ms = t.elapsed().as_millis() as u64;
                    self.first_audio_ms = Some(ms);
                    let _ = self.app.emit_to("panel", "talker://latency", ms);
                }
                // Without an output device the audio is dropped: queueing it would mark the
                // talker as speaking forever and keep the microphone gated.
                if let Some(s) = self.session.as_mut()
                    && s.playback.is_some()
                {
                    let mut out = Vec::new();
                    s.resampler.process(&audio::pcm16_to_f32(&bytes), &mut out);
                    self.audio.enqueue(&out);
                }
            }
            Event::Server(ServerEvent::InputText(t)) => self.user_text.push_str(&t),
            Event::Server(ServerEvent::OutputText(t)) => {
                self.talker_text.push_str(&t);
                let _ = self
                    .app
                    .emit_to("capsule", "talker://caption", self.talker_text.trim());
            }
            Event::Server(ServerEvent::Interrupted) => self.audio.flush(),
            Event::Server(ServerEvent::TurnComplete) => {
                let at = now_ms();
                let user = std::mem::take(&mut self.user_text);
                let talker = std::mem::take(&mut self.talker_text);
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
                    // The transcript is private: only the panel receives it.
                    let _ = self.app.emit_to("panel", "transcript://turn", &turn);
                    if self.transcript.len() == TRANSCRIPT_CAP {
                        self.transcript.pop_front();
                    }
                    self.transcript.push_back(turn);
                }
            }
            Event::Server(_) => {}
        }
        self.refresh();
    }

    fn phase_info(&self) -> PhaseInfo {
        let (phase, reason) = select_phase(&PhaseInputs {
            no_key: self.no_key,
            listening: self.session.is_some(),
            offline: self.offline.is_some(),
            no_mic: self.no_mic,
            no_speaker: self.no_speaker,
            wants_capture: self.wants_capture(),
            playing: self.audio.playing(),
            capturing: self.capture.is_some(),
        });
        PhaseInfo {
            phase,
            reason,
            detail: if reason == Some("no_network") {
                self.offline.clone().unwrap_or_default()
            } else {
                String::new()
            },
            hotkey: match self.settings.listen_mode {
                ListenMode::PushToTalk => self.settings.hotkey.clone(),
                ListenMode::Always => String::new(),
            },
        }
    }

    /// Emits `talker://phase` and resizes the capsule when the visible phase changes. Runs on the
    /// actor thread, which holds no lock the main thread could wait for.
    fn refresh(&mut self) {
        let info = self.phase_info();
        if self.shown.as_ref() == Some(&info) {
            return;
        }
        if self.shown.as_ref().map(|p| p.phase) != Some(info.phase) {
            let _ = crate::place_capsule(
                &self.app,
                info.phase != Phase::Idle,
                info.phase == Phase::Error,
            );
        }
        let _ = self.app.emit("talker://phase", &info);
        self.shown = Some(info);
    }

    fn listening_changed(&self, on: bool) {
        let _ = self.tray_item.set_text(if on {
            i18n::TRAY_LISTEN_STOP
        } else {
            i18n::TRAY_LISTEN_START
        });
        let _ = self.app.emit("voice://listening", on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listening() -> PhaseInputs {
        PhaseInputs {
            listening: true,
            ..Default::default()
        }
    }

    #[test]
    fn voice_phase_selection() {
        assert_eq!(select_phase(&PhaseInputs::default()), (Phase::Idle, None));
        assert_eq!(
            select_phase(&listening()),
            (Phase::Idle, None),
            "ptt not held"
        );
        let capturing = PhaseInputs {
            capturing: true,
            wants_capture: true,
            ..listening()
        };
        assert_eq!(select_phase(&capturing), (Phase::Listening, None));
        let speaking = PhaseInputs {
            playing: true,
            ..capturing
        };
        assert_eq!(select_phase(&speaking), (Phase::Speaking, None));
        // Errors win over activity.
        let offline = PhaseInputs {
            offline: true,
            ..speaking
        };
        assert_eq!(select_phase(&offline), (Phase::Error, Some("no_network")));
        let no_speaker = PhaseInputs {
            no_speaker: true,
            ..speaking
        };
        assert_eq!(
            select_phase(&no_speaker),
            (Phase::Error, Some("no_speaker"))
        );
        // A missing microphone only matters while it is wanted.
        let no_mic = PhaseInputs {
            no_mic: true,
            ..listening()
        };
        assert_eq!(select_phase(&no_mic), (Phase::Idle, None));
        let no_mic = PhaseInputs {
            wants_capture: true,
            ..no_mic
        };
        assert_eq!(select_phase(&no_mic), (Phase::Error, Some("no_mic")));
        // A missing key shows even with listening off.
        let no_key = PhaseInputs {
            no_key: true,
            ..Default::default()
        };
        assert_eq!(select_phase(&no_key), (Phase::Error, Some("no_key")));
    }

    #[test]
    fn voice_ptt_step() {
        use ListenMode::*;
        assert_eq!(
            ptt_step(PushToTalk, false, false, true),
            PttStep::StartThenPress
        );
        assert_eq!(ptt_step(PushToTalk, true, false, true), PttStep::Press);
        assert_eq!(
            ptt_step(PushToTalk, true, true, true),
            PttStep::Ignore,
            "key repeat"
        );
        assert_eq!(ptt_step(PushToTalk, true, true, false), PttStep::Release);
        assert_eq!(
            ptt_step(PushToTalk, true, false, false),
            PttStep::Ignore,
            "release without press"
        );
        assert_eq!(ptt_step(Always, true, false, true), PttStep::Ignore);
    }

    #[test]
    fn voice_ptt_press_release() {
        let mut held = false;
        assert_eq!(ptt_apply(&mut held, true), Some((Cmd::ActivityStart, true)));
        assert!(held);
        assert_eq!(ptt_apply(&mut held, true), None, "repeat sends nothing");
        assert_eq!(ptt_apply(&mut held, false), Some((Cmd::ActivityEnd, false)));
        assert!(!held);
        assert_eq!(ptt_apply(&mut held, false), None);
    }

    #[test]
    fn voice_consent_can_only_be_withdrawn() {
        assert!(
            next_consent(true, false),
            "a plain settings change keeps consent"
        );
        assert!(!next_consent(true, true), "withdraw");
        assert!(!next_consent(false, false), "settings cannot grant consent");
        assert!(!next_consent(false, true));
    }
}
