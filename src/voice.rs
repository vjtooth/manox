//! The voice controller: listening on/off, push-to-talk, audio streams and the talker session.
//! All voice state lives on one actor thread. The UI thread and the tray only send it messages, so
//! nothing there waits for voice work, and keychain and audio device calls never run there. The UI
//! receives events through [`UiSink`] and sends intents through [`Voice`].

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc as std_mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::audio::{self, Capture, Playback, Resampler, Shared};
use crate::secrets::Secrets;
use crate::settings::{self, ListenMode, LoadIssue, Settings};
use crate::talker::protocol::{ENDPOINT, ServerEvent};
use crate::talker::session::{self, Cmd, Event};

/// Level events, device retries and the speaking → idle check run at this rate, only while listening.
const TICK: Duration = Duration::from_millis(50);
/// Retry a missing microphone or speaker every this many ticks (1 s).
const DEVICE_RETRY_TICKS: u32 = 20;
/// Audio chunks are dropped when fewer command slots than this are free, so control messages fit.
const CONTROL_RESERVE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Listening,
    Speaking,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// `user` or `talker`.
    pub who: &'static str,
    pub text: String,
    /// Milliseconds since the Unix epoch.
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhaseInfo {
    pub phase: Phase,
    /// Error code for the UI (`no_network`, `no_mic`, `no_speaker`, `no_key`), when `phase` is `error`.
    pub reason: Option<&'static str>,
    /// Server or OS detail for the panel, never shown in the capsule.
    pub detail: String,
    /// Push-to-talk hotkey, empty in always-listening mode.
    pub hotkey: String,
}

/// What the panel must ask the user for before listening can start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    Consent,
    NoKey,
}

/// Everything the voice actor asks of the UI. Called on the actor thread; an implementation may
/// wait for the UI thread, because the UI thread never waits for the actor.
pub trait UiSink: Send {
    /// The visible phase or its text changed.
    fn phase(&mut self, info: &PhaseInfo);
    /// The whole answer so far, while the talker speaks.
    fn caption(&mut self, text: &str);
    /// Microphone and output level, 20 times a second while listening or speaking.
    fn level(&mut self, mic: f32, out: f32);
    /// A finished turn. The transcript is private: only the panel shows it, in memory only.
    fn turn(&mut self, turn: Turn);
    /// Hotkey release to first talker audio, in milliseconds.
    fn latency(&mut self, ms: u64);
    fn listening(&mut self, on: bool);
    /// Opens the panel and asks for what is missing.
    fn prompt(&mut self, prompt: Prompt);
    /// Registers a push-to-talk hotkey next to the current one. `Ok(false)` when this combination
    /// is already registered by Manox. Errors: `hotkey_invalid`, `hotkey_taken`.
    fn register_hotkey(&mut self, hotkey: &str) -> Result<bool, &'static str>;
    fn unregister_hotkey(&mut self, hotkey: &str);
}

#[derive(Debug, Clone)]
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
    /// The UI loop runs, so the saved hotkey can be registered.
    UiReady,
    Toggle,
    Listen(bool, Reply<Outcome>),
    Ptt(bool),
    ConsentAccept(Reply<Outcome>),
    KeySaved,
    /// New settings plus the explicit "withdraw consent" flag.
    SetSettings(Box<Settings>, bool, Reply<Outcome>),
    SettingsView(Reply<SettingsView>),
    /// An event from the session with this generation; older generations are ignored.
    Session(u64, Event),
}

/// Handle for the UI. Cheap to clone, never blocks the caller.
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

    pub fn ui_ready(&self) {
        self.send(Msg::UiReady);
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

    pub async fn listen(&self, on: bool) -> Outcome {
        self.ask(|r| Msg::Listen(on, r)).await.unwrap_or(Err("io"))
    }

    pub async fn consent_accept(&self) -> Outcome {
        self.ask(Msg::ConsentAccept).await.unwrap_or(Err("io"))
    }

    /// Sends before it returns, so changes keep the order of the calls.
    pub fn set_settings(
        &self,
        s: Settings,
        withdraw_consent: bool,
    ) -> impl Future<Output = Outcome> + use<> {
        let (tx, rx) = oneshot::channel();
        self.send(Msg::SetSettings(Box::new(s), withdraw_consent, tx));
        async move { rx.await.unwrap_or(Err("io")) }
    }

    pub async fn settings_view(&self) -> Option<SettingsView> {
        self.ask(Msg::SettingsView).await
    }
}

/// Starts the actor. `make_ui` gets the handle, so the hotkey can reach the actor. The saved hotkey
/// is registered on the actor thread after `Voice::ui_ready`.
pub fn start(rt: runtime::Handle, make_ui: impl FnOnce(Voice) -> Box<dyn UiSink>) -> Voice {
    let path = settings::default_path().unwrap_or_else(|| PathBuf::from("settings.json"));
    let (tx, rx) = std_mpsc::channel();
    let voice = Voice { tx: tx.clone() };
    let actor = Actor::new(rt, make_ui(voice.clone()), tx, path);
    std::thread::Builder::new()
        .name("voice".into())
        .spawn(move || actor.run(rx))
        .expect("voice thread");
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
    rt: runtime::Handle,
    ui: Box<dyn UiSink>,
    tx: std_mpsc::Sender<Msg>,
    audio: Arc<Shared>,
    path: PathBuf,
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
    shown: Option<PhaseInfo>,
    user_text: String,
    talker_text: String,
    released_at: Option<Instant>,
    ticks: u32,
}

impl Actor {
    fn new(
        rt: runtime::Handle,
        ui: Box<dyn UiSink>,
        tx: std_mpsc::Sender<Msg>,
        path: PathBuf,
    ) -> Self {
        let (settings, issue) = settings::load(&path);
        let audio = Arc::new(Shared::default());
        audio
            .headphones
            .store(settings.headphones, Ordering::Relaxed);
        Self {
            rt,
            ui,
            tx,
            audio,
            path,
            settings,
            issue,
            hotkey_taken: false,
            session: None,
            generation: 0,
            capture: None,
            ptt_held: false,
            offline: None,
            no_mic: false,
            no_speaker: false,
            no_key: false,
            shown: None,
            user_text: String::new(),
            talker_text: String::new(),
            released_at: None,
            ticks: 0,
        }
    }

    fn register_saved_hotkey(&mut self) {
        self.hotkey_taken = self.ui.register_hotkey(&self.settings.hotkey).is_err();
    }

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
            Msg::UiReady => self.register_saved_hotkey(),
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
            Msg::KeySaved => {
                self.no_key = false;
                self.refresh();
            }
            Msg::SetSettings(s, withdraw, reply) => {
                let r = self.set_settings(*s, withdraw);
                let _ = reply.send(r);
            }
            Msg::SettingsView(reply) => {
                let _ = reply.send(SettingsView {
                    settings: self.settings.clone(),
                    damaged: self.issue == LoadIssue::Damaged,
                    unreadable: self.issue == LoadIssue::Unreadable,
                    hotkey_taken: self.hotkey_taken,
                });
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
            self.ui.prompt(Prompt::Consent);
            return Err("consent");
        }
        let key = match Secrets::os().and_then(|s| s.get("gemini")) {
            Ok(Some(k)) => k,
            _ => {
                self.no_key = true;
                self.refresh();
                self.ui.prompt(Prompt::NoKey);
                return Err("no_key");
            }
        };
        self.no_key = false;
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
        let session_task = self.rt.spawn(session::run(cfg, cmd_rx, ev_tx));
        let tx = self.tx.clone();
        let forward_task = self.rt.spawn(async move {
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
        self.ui.listening(true);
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
        self.ui.listening(false);
        self.refresh();
    }

    fn consent_accept(&mut self) -> Outcome {
        let mut next = self.settings.clone();
        next.voice_consent = true;
        self.save_settings(&next)?;
        self.settings = next;
        self.start()
    }

    /// Applies new settings at once. Errors: `hotkey_invalid`, `hotkey_taken`, `io`, and from a
    /// restart `consent` / `no_key`.
    fn set_settings(&mut self, mut new: Settings, withdraw_consent: bool) -> Outcome {
        new.voice_consent = next_consent(self.settings.voice_consent, withdraw_consent);
        new.hotkey = new.hotkey.trim().to_string();
        let hotkey_change = new.hotkey != self.settings.hotkey || self.hotkey_taken;
        // Register the new hotkey first: on a conflict the old one stays active.
        let registered = hotkey_change && self.ui.register_hotkey(&new.hotkey)?;
        // Save before dropping the old hotkey; on a save error undo the registration, so the
        // registered hotkey always matches the saved settings.
        if let Err(e) = self.save_settings(&new) {
            if registered {
                self.ui.unregister_hotkey(&new.hotkey);
            }
            return Err(e);
        }
        if hotkey_change {
            if registered && !self.hotkey_taken {
                self.ui.unregister_hotkey(&self.settings.hotkey);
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
            self.ui.level(mic, out);
        }
    }

    fn on_event(&mut self, ev: Event) {
        match ev {
            Event::Connected => self.offline = None,
            Event::Offline(reason) => self.offline = Some(reason),
            Event::Server(ServerEvent::Audio(bytes)) => {
                if let Some(t) = self.released_at.take() {
                    self.ui.latency(t.elapsed().as_millis() as u64);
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
                self.ui.caption(self.talker_text.trim());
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
                    self.ui.turn(Turn {
                        who,
                        text: text.into(),
                        at,
                    });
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

    /// Tells the UI when the visible phase changes.
    fn refresh(&mut self) {
        let info = self.phase_info();
        if self.shown.as_ref() != Some(&info) {
            self.ui.phase(&info);
            self.shown = Some(info);
        }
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

    /// Records every UI call as one line.
    #[derive(Clone, Default)]
    struct Recorder {
        calls: Arc<std::sync::Mutex<Vec<String>>>,
        /// Combinations another program holds.
        taken: &'static [&'static str],
    }

    impl Recorder {
        fn log(&self, call: String) {
            self.calls.lock().unwrap().push(call);
        }

        fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.calls.lock().unwrap())
        }
    }

    impl UiSink for Recorder {
        fn phase(&mut self, i: &PhaseInfo) {
            self.log(format!(
                "phase {:?} {} {}",
                i.phase,
                i.reason.unwrap_or("-"),
                i.detail
            ));
        }
        fn caption(&mut self, text: &str) {
            self.log(format!("caption {text}"));
        }
        fn level(&mut self, _: f32, _: f32) {
            self.log("level".into());
        }
        fn turn(&mut self, t: Turn) {
            self.log(format!("turn {} {}", t.who, t.text));
        }
        fn latency(&mut self, _: u64) {
            self.log("latency".into());
        }
        fn listening(&mut self, on: bool) {
            self.log(format!("listening {on}"));
        }
        fn prompt(&mut self, prompt: Prompt) {
            self.log(format!("prompt {prompt:?}"));
        }
        fn register_hotkey(&mut self, hotkey: &str) -> Result<bool, &'static str> {
            if self.taken.contains(&hotkey) {
                return Err("hotkey_taken");
            }
            self.log(format!("register {hotkey}"));
            Ok(true)
        }
        fn unregister_hotkey(&mut self, hotkey: &str) {
            self.log(format!("unregister {hotkey}"));
        }
    }

    /// An actor on its own settings file. It never reads the keychain: no test gives consent
    /// and then starts listening.
    fn actor(name: &str, ui: &Recorder) -> (Actor, runtime::Runtime, PathBuf) {
        let rt = runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("manox-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tx, _) = std_mpsc::channel();
        let actor = Actor::new(
            rt.handle().clone(),
            Box::new(ui.clone()),
            tx,
            dir.join("settings.json"),
        );
        (actor, rt, dir)
    }

    /// A session without a connection or audio devices.
    fn fake_session(a: &mut Actor) {
        a.session = Some(Running {
            cmd: mpsc::channel(1).0,
            tasks: [a.rt.spawn(async {}), a.rt.spawn(async {})],
            playback: None,
            resampler: Resampler::new(audio::TALKER_OUT_RATE, audio::TALKER_OUT_RATE),
        });
    }

    #[test]
    fn voice_ui_gets_phases_once() {
        let ui = Recorder::default();
        let (mut a, _rt, _) = actor("phase", &ui);
        a.refresh();
        a.refresh();
        assert_eq!(ui.take(), ["phase Idle - "], "only changes are reported");
        fake_session(&mut a);
        a.on_event(Event::Offline("dns".into()));
        a.on_event(Event::Connected);
        a.stop();
        assert_eq!(
            ui.take(),
            [
                "phase Error no_network dns",
                "phase Idle - ",
                "listening false"
            ]
        );
        a.no_key = true;
        a.refresh();
        a.handle(Msg::KeySaved);
        assert_eq!(ui.take(), ["phase Error no_key ", "phase Idle - "]);
    }

    /// The panel relies on this to keep quick changes in order.
    #[test]
    fn voice_settings_are_sent_before_the_answer_is_awaited() {
        let (tx, rx) = std_mpsc::channel();
        let _answer = Voice { tx }.set_settings(Settings::default(), false);
        assert!(matches!(rx.try_recv(), Ok(Msg::SetSettings(..))));
    }

    #[test]
    fn voice_ui_gets_caption_and_turns() {
        let ui = Recorder::default();
        let (mut a, _rt, _) = actor("caption", &ui);
        a.refresh();
        ui.take();
        a.on_event(Event::Server(ServerEvent::InputText(" hello ".into())));
        a.on_event(Event::Server(ServerEvent::OutputText(" Good".into())));
        a.on_event(Event::Server(ServerEvent::OutputText(" day".into())));
        a.on_event(Event::Server(ServerEvent::TurnComplete));
        a.on_event(Event::Server(ServerEvent::TurnComplete));
        assert_eq!(
            ui.take(),
            [
                "caption Good",
                "caption Good day",
                "turn user hello",
                "turn talker Good day"
            ],
            "an empty turn is not shown"
        );
    }

    #[test]
    fn voice_ui_is_asked_for_consent() {
        let ui = Recorder::default();
        let (mut a, _rt, _) = actor("prompt", &ui);
        assert_eq!(a.start(), Err("consent"));
        a.ptt(true);
        assert_eq!(ui.take(), ["prompt Consent", "prompt Consent"]);
        assert!(a.session.is_none() && !a.ptt_held);
    }

    #[test]
    fn voice_hotkey_change() {
        let ui = Recorder {
            taken: &["Ctrl+Alt+M"],
            ..Default::default()
        };
        let (mut a, _rt, dir) = actor("hotkey", &ui);
        a.register_saved_hotkey();
        a.refresh();
        assert_eq!(ui.take(), ["register Ctrl+Alt+Space", "phase Idle - "]);
        let with = |hotkey: &str| Settings {
            hotkey: hotkey.into(),
            ..Settings::default()
        };
        // Taken: the old hotkey stays registered and saved.
        assert_eq!(
            a.set_settings(with("Ctrl+Alt+M"), false),
            Err("hotkey_taken")
        );
        assert_eq!(a.settings.hotkey, "Ctrl+Alt+Space");
        assert!(ui.take().is_empty());
        // Free: registered first, then the old one is dropped.
        assert_eq!(a.set_settings(with(" Ctrl+Alt+K "), false), Ok(()));
        assert_eq!(
            ui.take()[..2],
            ["register Ctrl+Alt+K", "unregister Ctrl+Alt+Space"]
        );
        assert_eq!(settings::load(&a.path).0.hotkey, "Ctrl+Alt+K");
        // A failed save undoes the new registration.
        a.issue = LoadIssue::Unreadable;
        assert_eq!(a.set_settings(with("Ctrl+Alt+J"), false), Err("io"));
        assert_eq!(ui.take(), ["register Ctrl+Alt+J", "unregister Ctrl+Alt+J"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn voice_hotkey_taken_at_start() {
        let ui = Recorder {
            taken: &["Ctrl+Alt+Space"],
            ..Default::default()
        };
        let (mut a, _rt, dir) = actor("taken", &ui);
        a.handle(Msg::UiReady);
        assert!(a.hotkey_taken);
        // The next change picks a free one; there is no old registration to drop.
        let new = Settings {
            hotkey: "Ctrl+Alt+K".into(),
            ..Settings::default()
        };
        assert_eq!(a.set_settings(new, false), Ok(()));
        assert!(!a.hotkey_taken);
        assert_eq!(ui.take()[0], "register Ctrl+Alt+K");
        assert!(ui.take().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
