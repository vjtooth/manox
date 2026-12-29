//! The panel: listening button, consent, conversation, jobs and settings. It shows what the core reports
//! and sends the user's intents. Core calls run on the tokio runtime; results come back through
//! `AppHandle::update`, so the UI thread never waits.

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::time::{Duration, UNIX_EPOCH};

use rune::{
    AppHandle, Cx, El, LocalTime, ScrollSpec, SecretInput, SecretString, TextEdit, Tx, col, row,
    text,
};
use rune_kit::{
    Button, ButtonVariant, Checkbox, Collapsible, Field, Kit, SegmentedControl, Select,
    SelectAppearance, SelectOption, SelectState, TextInput,
};

use super::links;
use crate::files::{self, Answer, Entry};
use crate::i18n;
use crate::jobs::{HISTORY, Job, JobState, Jobs, Kind};
use crate::search::{self, Found};
use crate::secrets::{SecretStatus, Secrets};
use crate::settings::{ListenMode, Settings};
use crate::voice::{Phase, PhaseInfo, Prompt, SettingsView, Turn, Voice};

const TURNS_MAX: usize = 500;
const MODE_PTT: &str = "push_to_talk";
const MODE_ALWAYS: &str = "always";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Conversation,
    Jobs,
    Settings,
}

/// In the order of `Tab`: tab, text, key.
const TABS: [(Tab, &str, &str); 3] = [
    (
        Tab::Conversation,
        i18n::TAB_CONVERSATION,
        "tab-conversation",
    ),
    (Tab::Jobs, i18n::TAB_JOBS, "tab-jobs"),
    (Tab::Settings, i18n::TAB_SETTINGS, "tab-settings"),
];

/// What the panel needs to reach the core.
#[derive(Clone)]
pub struct Core {
    pub voice: Voice,
    pub jobs: Jobs,
    pub rt: tokio::runtime::Handle,
    pub app: AppHandle<Panel>,
}

pub struct KeyField {
    /// Name in `secrets.rs`.
    pub name: &'static str,
    pub label: &'static str,
    pub input: SecretInput,
    pub saved: bool,
}

impl KeyField {
    fn new(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            input: SecretInput::empty().single_line(),
            saved: false,
        }
    }
}

pub struct Panel {
    /// `None` in scenes: handlers then do nothing.
    pub core: Option<Core>,
    pub tab: Tab,
    pub listening: bool,
    pub phase: Option<PhaseInfo>,
    pub latency: Option<u64>,
    /// The open disclosures, `Prompt::Consent` and `Prompt::WorkerConsent`. The last one is shown,
    /// and the one below comes back after its answer.
    pub consent: Vec<Prompt>,
    pub error: Option<&'static str>,
    pub turns: VecDeque<Turn>,
    /// Newest first.
    pub jobs: VecDeque<Job>,
    /// Jobs whose step log is open.
    pub open_steps: HashSet<u32>,
    /// Milliseconds since the Unix epoch, for the elapsed time of the active job.
    pub now: u64,
    pub keys: [KeyField; 2],
    /// The settings as last sent to the core or reported by it. The next change builds on them.
    pub saved: Settings,
    /// Changes the core has not answered yet.
    pub pending: usize,
    pub warning: Option<&'static str>,
    pub settings_error: Option<&'static str>,
    pub model: TextEdit,
    pub voice: TextEdit,
    pub hotkey: TextEdit,
    pub mode_open: SelectState,
}

impl Default for Panel {
    fn default() -> Self {
        let mut panel = Self {
            core: None,
            tab: Tab::Conversation,
            listening: false,
            phase: None,
            latency: None,
            consent: Vec::new(),
            error: None,
            turns: VecDeque::new(),
            jobs: VecDeque::new(),
            open_steps: HashSet::new(),
            now: 0,
            keys: [
                KeyField::new("gemini", i18n::GEMINI_KEY),
                KeyField::new("openrouter", i18n::OPENROUTER_KEY),
            ],
            saved: Settings::default(),
            pending: 0,
            warning: None,
            settings_error: None,
            model: TextEdit::new(""),
            voice: TextEdit::new(""),
            hotkey: TextEdit::new(""),
            mode_open: SelectState::default(),
        };
        panel.fill(Settings::default());
        panel
    }
}

impl Panel {
    /// Runs `work` on the runtime and hands its result to `done` on the UI thread.
    fn spawn<T: Send + 'static, F: Future<Output = T> + Send + 'static>(
        &self,
        work: impl FnOnce(Voice) -> F,
        done: impl FnOnce(&mut Panel, T, &mut Tx) + Send + 'static,
    ) {
        let Some(core) = &self.core else { return };
        let work = work(core.voice.clone());
        let app = core.app.clone();
        core.rt.spawn(async move {
            let result = work.await;
            app.update(move |s, tx| done(s, result, tx));
        });
    }

    /// Connects the core and loads its settings, so no change can be based on the defaults.
    pub fn connect(&mut self, core: Core) {
        self.core = Some(core);
        self.reload_settings(None);
    }

    /// The panel was opened or asked for again.
    pub fn shown(&mut self, settings: bool, tx: &mut Tx) {
        self.error = None;
        self.now = now_ms(tx);
        if settings {
            self.tab = Tab::Settings;
            tx.focus_when_shown("tab-settings", true);
        }
        self.key_action(|_| Ok(()), |_| {});
        self.reload_settings(None);
    }

    pub fn prompt(&mut self, prompt: Prompt, tx: &mut Tx) {
        match prompt {
            Prompt::Consent | Prompt::WorkerConsent => {
                self.consent.retain(|open| *open != prompt);
                self.consent.push(prompt);
                tx.focus_when_shown("consent-accept", true);
            }
            Prompt::NoKey => {
                self.tab = Tab::Settings;
                self.error = Some(i18n::error_text("no_key"));
                tx.focus_when_shown("gemini", true);
            }
        }
    }

    pub fn add_turn(&mut self, turn: Turn) {
        if self.turns.len() == TURNS_MAX {
            self.turns.pop_front();
        }
        self.turns.push_back(turn);
    }

    /// Scrolls to answer `n`.
    pub fn show_found(&mut self, n: u32, tx: &mut Tx) {
        self.tab = Tab::Conversation;
        tx.scroll_into_view(format!("found-{n}"));
    }

    /// Adds a job or replaces its older state.
    pub fn show_job(&mut self, job: Job) {
        if let Some(known) = self.jobs.iter_mut().find(|j| j.n == job.n) {
            *known = job;
            return;
        }
        if self.jobs.len() == HISTORY
            && let Some(old) = self.jobs.pop_back()
        {
            self.open_steps.remove(&old.n);
        }
        self.jobs.push_front(job);
    }

    fn cancel_job(&mut self, n: u32) {
        if let Some(core) = &self.core {
            let jobs = core.jobs.clone();
            core.rt.spawn(async move { jobs.cancel_job(n) });
        }
    }

    fn answer(&mut self, question: u32, yes: bool) {
        if let Some(core) = &self.core {
            let jobs = core.jobs.clone();
            core.rt.spawn(async move { jobs.answer(question, yes) });
        }
    }

    fn toggle_listening(&mut self) {
        let on = !self.listening;
        self.spawn(
            move |voice| async move { voice.listen(on).await },
            |s, result, _| s.start_result(result),
        );
    }

    /// `consent` and `no_key` arrive as a prompt from the core.
    fn start_result(&mut self, result: Result<(), &'static str>) {
        self.error = match result {
            Err("consent") => None,
            Err(code) => Some(i18n::error_text(code)),
            Ok(()) => None,
        };
    }

    fn accept_consent(&mut self) {
        match self.consent.pop() {
            Some(Prompt::WorkerConsent) => self.spawn(
                |voice| async move { voice.worker_consent_accept().await },
                |s, result, _| {
                    s.start_result(result);
                    s.reload_settings(None);
                },
            ),
            _ => self.spawn(
                |voice| async move { voice.consent_accept().await },
                |s, result, _| {
                    s.start_result(result);
                    s.reload_settings(None);
                },
            ),
        }
    }

    fn decline_consent(&mut self) {
        if let (Some(Prompt::WorkerConsent), Some(core)) = (self.consent.pop(), &self.core) {
            core.voice.worker_consent_decline();
        }
    }

    /// Runs one keychain call off the UI thread, then shows its result and the stored state.
    fn key_action(
        &self,
        action: impl FnOnce(&Secrets) -> Result<(), crate::secrets::SecretError> + Send + 'static,
        ok: impl FnOnce(&mut Panel) + Send + 'static,
    ) {
        let call = move || {
            let secrets = Secrets::os();
            let result = secrets
                .as_ref()
                .map_err(|e| e.code())
                .and_then(|s| action(s).map_err(|e| e.code()));
            let status = secrets.and_then(|s| s.status()).map_err(|e| e.code());
            (result, status)
        };
        self.spawn(
            |_| async move { tokio::task::spawn_blocking(call).await },
            |s, joined, _| {
                let Ok((result, status)) = joined else {
                    s.error = Some(i18n::error_text(""));
                    return;
                };
                let failed = result.err().or(status.as_ref().err().copied());
                if let Some(code) = failed {
                    s.error = Some(i18n::error_text(code));
                }
                if result.is_ok() {
                    ok(s);
                }
                let status = status.unwrap_or(SecretStatus {
                    gemini: false,
                    openrouter: false,
                });
                s.keys[0].saved = status.gemini;
                s.keys[1].saved = status.openrouter;
            },
        );
    }

    fn save_key(&mut self, i: usize) {
        let name = self.keys[i].name;
        let value = self.keys[i].input.expose_secret(|v| SecretString::new(v)); // wiped on drop
        self.key_action(
            move |s| value.expose_secret(|v| s.set(name, v)),
            move |s| {
                s.error = None;
                s.keys[i].input.clear();
                if let (0, Some(core)) = (i, &s.core) {
                    core.voice.key_saved();
                }
            },
        );
    }

    fn delete_key(&mut self, i: usize) {
        let name = self.keys[i].name;
        self.key_action(move |s| s.delete(name), |s| s.error = None);
    }

    /// Shows the settings of the core; `failed` is the error of the change before it.
    fn reload_settings(&self, failed: Option<&'static str>) {
        self.spawn(
            |voice| async move { voice.settings_view().await },
            move |s, view, _| {
                if let Some(view) = view {
                    s.show_settings(view);
                }
                if failed.is_some() {
                    s.settings_error = failed;
                }
            },
        );
    }

    pub fn show_settings(&mut self, view: SettingsView) {
        self.warning = if view.unreadable {
            Some(i18n::SETTINGS_UNREADABLE)
        } else if view.damaged {
            Some(i18n::SETTINGS_DAMAGED)
        } else {
            None
        };
        self.settings_error = view.hotkey_taken.then(|| i18n::error_text("hotkey_taken"));
        // With a change under way this state is already out of date; its own reload follows.
        if self.pending == 0 {
            self.fill(view.settings);
        }
    }

    fn fill(&mut self, s: Settings) {
        // The field in use keeps its text: the user may already be typing the next change.
        for (edit, value) in [
            (&mut self.model, &s.model),
            (&mut self.voice, &s.voice),
            (&mut self.hotkey, &s.hotkey),
        ] {
            if !edit.focused && edit.text != *value {
                edit.replace_text(value.as_str());
            }
        }
        self.saved = s;
    }

    /// Applies the text fields when one of them changed.
    fn commit_fields(&mut self) {
        self.apply(|_| {}, None);
    }

    /// Sends the edited settings to the core. It ignores the consents in them: one is only
    /// withdrawn by naming it in `withdraw`.
    fn apply(&mut self, change: impl FnOnce(&mut Settings), withdraw: Option<Prompt>) {
        let mut next = self.saved.clone();
        let model = self.model.text.trim();
        if !model.is_empty() {
            next.model = model.into();
        }
        next.voice = self.voice.text.trim().into();
        next.hotkey = self.hotkey.text.trim().into();
        change(&mut next);
        if next == self.saved && withdraw.is_none() {
            // Nothing to save, but an emptied model or added spaces go back to the saved text.
            self.fill(next);
            return;
        }
        self.saved = next.clone();
        self.pending += 1;
        self.spawn(
            // Sent here, not inside the task, so quick changes reach the core in order.
            move |voice| voice.set_settings(next, withdraw),
            // Reload either way: a refused change puts the saved values back in the fields.
            |s, result, _| {
                s.pending -= 1;
                s.reload_settings(result.err().map(i18n::error_text));
            },
        );
    }

    fn status(&self) -> String {
        let phase = self.phase.as_ref();
        match phase.map(|p| p.phase) {
            Some(Phase::Error) => {
                let p = phase.expect("error phase");
                let reason = i18n::reason_text(p.reason);
                if p.detail.is_empty() {
                    reason.into()
                } else {
                    format!("{reason}: {}", p.detail)
                }
            }
            _ if !self.listening => i18n::STATUS_OFF.into(),
            Some(Phase::Listening) => i18n::LISTENING.into(),
            Some(Phase::Speaking) => i18n::STATUS_SPEAKING.into(),
            _ => i18n::STATUS_IDLE.into(),
        }
    }
}

fn now_ms(tx: &mut Tx) -> u64 {
    let now = tx.wall_time().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as u64)
}

/// Counts the seconds of the active jobs while their rows can be seen.
pub fn poll(s: &mut Panel, _: f64, tx: &mut Tx) -> bool {
    if s.tab != Tab::Jobs || !s.jobs.iter().any(|j| j.state.active()) {
        return false;
    }
    let now = now_ms(tx);
    tx.wake_after(Duration::from_secs(1));
    let changed = s.now / 1000 != now / 1000;
    if changed {
        s.now = now;
    }
    changed
}

pub fn view(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let mut layer = Vec::new();
    let listen = if s.listening {
        i18n::TRAY_LISTEN_STOP
    } else {
        i18n::TRAY_LISTEN_START
    };
    let mut root = col()
        .key("panel")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(14.0)
        .fill(k.c.bg_deep)
        .on_escape(|s: &mut Panel, tx| {
            if s.consent.last() == Some(&Prompt::WorkerConsent) {
                s.decline_consent();
            }
            tx.close_window();
        })
        .child(
            row()
                .key("top")
                .gap(10.0)
                .center_y()
                .child(
                    Button::new(listen)
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut Panel| s.toggle_listening())
                        .build(&k)
                        .key("listen"),
                )
                .child(note(&k, s.status()).key("status").role("status").grow(1.0)),
        );
    if let Some(ms) = s.latency {
        root = root.child(note(&k, i18n::first_audio(ms)).key("latency"));
    }
    if let Some(&prompt) = s.consent.last() {
        root = root.child(consent(prompt, &k));
    }
    if let Some(error) = s.error {
        root = root.child(alert(&k, error).key("error"));
    }
    let mut tabs = SegmentedControl::new(&TABS.map(|t| t.1), Some(s.tab as usize))
        .label(i18n::TABS)
        .width(None) // the default width cuts three Russian labels
        .as_tabs();
    for (i, (_, _, key)) in TABS.into_iter().enumerate() {
        tabs = tabs.segment_key(i, key).controls(i, "view");
    }
    root = root.child(
        tabs.on_pick(|s: &mut Panel, i, tx| {
            s.tab = TABS[i].0;
            s.now = now_ms(tx);
        })
        .build(&k)
        .key("tabs"),
    );
    let page = match s.tab {
        Tab::Conversation => conversation(s, &k)
            .label(i18n::TAB_CONVERSATION)
            .scroll(ScrollSpec::stick_bottom()),
        Tab::Jobs => jobs(s, &k)
            .label(i18n::TAB_JOBS)
            .scroll(ScrollSpec::default()),
        Tab::Settings => settings(s, &k, &mut layer)
            .label(i18n::TAB_SETTINGS)
            .scroll(ScrollSpec::default()),
    };
    // The view key changes with the tab, so each tab keeps its own scroll position.
    let tab = TABS[s.tab as usize].1;
    root.child(
        col()
            .key("view")
            .role("tabpanel")
            .label(tab)
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .child(page.key(tab).grow(1.0).min_h(0.0).w_full()),
    )
    .children(layer)
}

/// Shown instead of the panel after a panic in its code.
pub fn failed(cx: &mut Cx<Panel>) -> El {
    let k = Kit::neutral(cx.system_dark());
    col()
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(14.0)
        .fill(k.c.bg_deep)
        .child(alert(&k, i18n::UI_FAILED))
        .child(
            Button::new(i18n::UI_RETRY)
                .on_press(|_: &mut Panel, tx: &mut Tx| tx.recover_panic())
                .build(&k)
                .key("retry"),
        )
}

fn note(k: &Kit, line: impl Into<String>) -> El {
    text(line.into()).font(k.ty.ui).color(k.c.text_muted).wrap()
}

fn alert(k: &Kit, line: &str) -> El {
    text(line.to_owned())
        .role("alert")
        .font(k.ty.ui)
        .color(k.c.danger.fg)
        .wrap()
}

fn heading(k: &Kit, line: &str) -> El {
    text(line.to_owned())
        .role("heading")
        .level(2)
        .font(k.ty.body_medium)
        .color(k.c.text_base)
}

fn consent(prompt: Prompt, k: &Kit) -> El {
    let (title, disclosure) = if prompt == Prompt::WorkerConsent {
        (i18n::WORKER_CONSENT_TITLE, i18n::WORKER_CONSENT_TEXT)
    } else {
        (i18n::CONSENT_TITLE, i18n::CONSENT_TEXT)
    };
    col()
        .key("consent")
        .role("dialog")
        .label(title)
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(8.0)
        .border(1.0, k.c.border_base)
        .child(heading(k, title))
        .child(note(k, disclosure).color(k.c.text_base))
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new(i18n::CONSENT_ACCEPT)
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut Panel| s.accept_consent())
                        .build(k)
                        .key("consent-accept"),
                )
                .child(
                    Button::new(i18n::CONSENT_CANCEL)
                        .on_press(|s: &mut Panel| s.decline_consent())
                        .build(k)
                        .key("consent-cancel"),
                ),
        )
}

fn clock(at: u64) -> String {
    let at = LocalTime::at(at as i64);
    format!("{:02}:{:02}", at.hour, at.minute)
}

fn conversation(s: &Panel, k: &Kit) -> El {
    if s.turns.is_empty() {
        return col().child(note(k, i18n::TURNS_EMPTY));
    }
    col().gap(12.0).children(s.turns.iter().map(|turn| {
        let (who, color) = match turn.who {
            "user" => (i18n::WHO_USER, k.c.text_base),
            "search" => (i18n::SEARCH_WHO, k.c.text_accent),
            "files" => (i18n::FILES_WHO, k.c.text_accent),
            _ => (i18n::WHO_TALKER, k.c.text_accent),
        };
        let mut head = row();
        let n = turn.found.as_ref().map(|f| f.0);
        if let Some(n) = n.or(turn.files.as_ref().map(|f| f.0)) {
            head = head.key(format!("found-{n}"));
        }
        let line = match &turn.files {
            Some((_, answer)) => question(answer, &turn.text),
            None => turn.text.clone(),
        };
        let item = col()
            .gap(2.0)
            .w_full()
            .child(
                head.gap(6.0)
                    .center_y()
                    .child(text(who).font(k.ty.ui_medium).color(color))
                    .child(text(clock(turn.at)).font(k.ty.small).color(k.c.text_muted)),
            )
            .child(
                text(line)
                    .font(k.ty.ui)
                    .color(k.c.text_base)
                    .wrap_anywhere()
                    .w_full(),
            );
        match (&turn.found, &turn.files) {
            (Some((_, found)), _) => item.children(answer(found, k)),
            (_, Some((_, answer))) => item.children(folder(answer, k)),
            _ => item,
        }
    }))
}

/// The whole answer of a search, its sources and the Google queries.
fn answer(found: &Found, k: &Kit) -> Vec<El> {
    let mut parts = vec![
        text(found.text.clone())
            .key("answer")
            .font(k.ty.ui)
            .color(k.c.text_base)
            .wrap_anywhere()
            .w_full()
            .py(6.0),
    ];
    if found.partial {
        parts.push(note(k, i18n::SEARCH_PARTIAL).key("partial"));
    }
    if found.sources.is_empty() {
        parts.push(note(k, i18n::SEARCH_NO_SOURCES).key("sources"));
    } else {
        let sources = found.sources.iter();
        let sources = sources.map(|s| (s.title.clone(), s.url.clone()));
        parts.push(link_line(i18n::SEARCH_SOURCES, sources, k).key("sources"));
    }
    parts.extend(google(found, k));
    parts
}

fn question(answer: &Answer, place: &str) -> String {
    match answer.found {
        files::Found::Sizes(_) => i18n::files_space(place),
        files::Found::List(_) => i18n::files_in(place),
        files::Found::Disks(_) | files::Found::Several(_) => place.into(),
    }
}

/// What a look into a folder found.
fn folder(answer: &Answer, k: &Kit) -> Vec<El> {
    use files::Found;
    let mut parts = Vec::new();
    if !answer.path.is_empty() {
        parts.push(note(k, answer.path.as_str()).wrap_anywhere().key("path"));
    }
    if answer.partial {
        parts.push(
            note(k, i18n::FILES_PARTIAL)
                .key("partial")
                .color(k.c.warning.fg),
        );
    }
    let title = |line: &str| {
        text(line.to_owned())
            .font(k.ty.ui_medium)
            .color(k.c.text_base)
            .pt(6.0)
    };
    let sized = |e: &Entry| {
        let value = if e.link {
            i18n::FILES_LINK.into()
        } else {
            files::bound(e.size, e.part)
        };
        fact(k, &named(&e.name, e.dir), value)
    };
    let more = |n: u64| (n > 0).then(|| note(k, i18n::search_more(n as usize)).key("more"));
    match &answer.found {
        Found::Sizes(s) => {
            let mut notes = vec![answer.summary()];
            notes.extend(s.free.map(|free| i18n::files_free(&files::size(free))));
            if s.denied > 0 {
                notes.push(i18n::files_denied(s.denied));
            }
            if s.cloud > 0 {
                notes.push(i18n::files_cloud(&files::size(s.cloud)));
            }
            if s.cloud_folders > 0 {
                notes.push(i18n::files_cloud_folders(s.cloud_folders));
            }
            parts.extend(notes.into_iter().map(|line| note(k, line)));
            if s.entries.is_empty() && !answer.partial {
                parts.push(note(k, i18n::FILES_EMPTY));
            }
            if !s.entries.is_empty() {
                parts.push(title(i18n::FILES_ENTRIES));
                parts.extend(s.entries.iter().map(sized));
                parts.extend(more(s.more));
            }
            if !s.largest.is_empty() {
                parts.push(title(i18n::FILES_LARGEST));
                parts.extend(s.largest.iter().map(sized));
            }
        }
        Found::List(l) => {
            parts.push(note(k, answer.summary()));
            if l.hidden > 0 {
                parts.push(note(k, i18n::files_hidden(l.hidden)));
            }
            if l.files + l.folders + l.links + l.hidden == 0 && !answer.partial {
                parts.push(note(k, i18n::FILES_EMPTY));
            }
            parts.extend(l.items.iter().map(|i| {
                let mut value = date(i.changed);
                if i.link {
                    value = format!("{} · {value}", i18n::FILES_LINK);
                } else if !i.dir {
                    value = format!("{} · {value}", files::size(i.size));
                }
                fact(k, &named(&i.name, i.dir), value)
            }));
            let all = l.files + l.folders + l.links;
            parts.extend(more(all - l.items.len() as u64));
        }
        Found::Disks(disks) => {
            if disks.is_empty() && !answer.partial {
                parts.push(note(k, i18n::FILES_NO_DISKS));
            }
            parts.extend(disks.iter().map(|d| {
                let value = i18n::files_disk(&files::size(d.free), &files::size(d.total));
                fact(k, &d.name, value)
            }));
        }
        Found::Several(places) => {
            parts.push(note(k, i18n::FILES_SEVERAL));
            let paths = places.iter().take(files::SEVERAL);
            parts.extend(paths.map(|(_, path)| note(k, path.as_str()).wrap_anywhere()));
            parts.extend(more(places.len().saturating_sub(files::SEVERAL) as u64));
        }
    }
    parts
}

/// A folder ends with a separator, so it differs from a file without a picture.
fn named(name: &str, dir: bool) -> String {
    let end = if dir {
        std::path::MAIN_SEPARATOR_STR
    } else {
        ""
    };
    format!("{name}{end}")
}

/// A name that may take several lines, and its value at the right.
fn fact(k: &Kit, name: &str, value: String) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(
            text(name.to_owned())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap_anywhere()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(text(value).font(k.ty.ui).color(k.c.text_muted))
}

fn date(at: u64) -> String {
    let at = LocalTime::at(at as i64);
    format!("{:02}.{:02}.{}", at.day, at.month, at.year)
}

fn google(found: &Found, k: &Kit) -> Option<El> {
    let queries = found.google.iter();
    let queries = queries.map(|q| (q.clone(), search::google_url(q)));
    (!found.google.is_empty()).then(|| link_line(i18n::SEARCH_LINE, queries, k).key("google"))
}

fn link_line(start: &str, list: impl Iterator<Item = (String, String)>, k: &Kit) -> El {
    links(start, list, k.c.text_accent)
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap_anywhere()
        .w_full()
}

fn jobs(s: &Panel, k: &Kit) -> El {
    if s.jobs.is_empty() {
        return col().child(note(k, i18n::JOBS_EMPTY));
    }
    col()
        .gap(16.0)
        .children(s.jobs.iter().map(|job| job_row(s, job, k)))
}

fn job_row(s: &Panel, job: &Job, k: &Kit) -> El {
    let n = job.n;
    let (state, color) = match job.state {
        _ if job.confirm.is_some() => (i18n::JOB_CONFIRM, k.c.warning.fg),
        JobState::Queued => (i18n::JOB_QUEUED, k.c.text_muted),
        JobState::Running => (i18n::JOB_RUNNING, k.c.text_accent),
        JobState::Done => (i18n::JOB_DONE, k.c.success.fg),
        JobState::Failed => (i18n::JOB_FAILED, k.c.danger.fg),
        JobState::Cancelled if job.kind != Kind::Task => (i18n::SEARCH_CANCELLED, k.c.text_muted),
        JobState::Cancelled => (i18n::JOB_CANCELLED, k.c.text_muted),
    };
    let task = match job.kind {
        Kind::Search => i18n::search_task(&job.task),
        Kind::Files => i18n::files_task(&job.task),
        Kind::Task => job.task.clone(),
    };
    let ms = job.ended_at.unwrap_or(s.now).saturating_sub(job.created_at);
    let line = |line: String| {
        text(line)
            .font(k.ty.ui)
            .color(k.c.text_base)
            .wrap_anywhere()
            .w_full()
    };
    let mut row = col()
        .key(format!("job-{n}"))
        .role("group")
        .label(format!("#{n} {task}"))
        .w_full()
        .gap(6.0)
        .pl(12.0)
        .border_sides([0.0, 0.0, 0.0, 3.0], color)
        .child(line(format!("#{n} {task}")).font(k.ty.ui_medium))
        .child(
            note(k, format!("{state} · {}", i18n::job_elapsed(ms / 1000)))
                .key("state")
                .color(color),
        );
    if let Some(question) = &job.confirm {
        let id = question.id;
        let button = |label: &'static str, yes: bool| {
            Button::new(label)
                .on_press(move |s: &mut Panel| s.answer(id, yes))
                .build(k)
                .key(if yes { "allow" } else { "deny" })
        };
        row = row
            .child(line(question.text.clone()).key("question"))
            .child(
                rune::row()
                    .gap(8.0)
                    .child(button(i18n::ASK_ALLOW, true))
                    .child(button(i18n::ASK_DENY, false)),
            );
    }
    if !job.result.is_empty() {
        row = row.child(line(job.result.clone()).key("result"));
    }
    if !job.steps.is_empty() {
        let open = s.open_steps.contains(&n);
        let steps = job.steps.iter().map(|step| {
            note(k, format!("{} {}", clock(step.at), step.text))
                .wrap_anywhere()
                .w_full()
        });
        row = row.child(
            Collapsible::new(i18n::job_steps(job.steps.len()), open)
                .key(format!("job-{n}-steps"))
                .a11y_label(i18n::job_steps_of(n))
                .arrow_always()
                .arrow_start()
                .on_toggle(move |s: &mut Panel| {
                    if !s.open_steps.remove(&n) {
                        s.open_steps.insert(n);
                    }
                })
                .child(col().gap(4.0).w_full().children(steps))
                .build(k),
        );
    }
    row = row.children(job.found.iter().filter_map(|found| google(found, k)));
    if job.state.active() {
        row = row.child(
            rune::row().child(
                Button::new(i18n::JOB_CANCEL)
                    .on_press(move |s: &mut Panel| s.cancel_job(n))
                    .build(k)
                    .label(match job.kind {
                        Kind::Search => i18n::search_cancel_of(n),
                        Kind::Files => i18n::files_cancel_of(n),
                        Kind::Task => i18n::job_cancel_of(n),
                    })
                    .key("cancel"),
            ),
        );
    }
    row
}

fn settings(s: &Panel, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut page = col().gap(16.0);
    if let Some(warning) = s.warning {
        page = page.child(
            note(k, warning)
                .key("warning")
                .role("status")
                .color(k.c.warning.fg),
        );
    }
    page = page
        .child(key_field(&s.keys[0], 0, k))
        .child(key_field(&s.keys[1], 1, k))
        .child(heading(k, i18n::TALKER_TITLE))
        .child(field("model", i18n::MODEL, &s.model, |s| &mut s.model, k))
        .child(field("voice", i18n::VOICE, &s.voice, |s| &mut s.voice, k))
        .child(field(
            "hotkey",
            i18n::HOTKEY,
            &s.hotkey,
            |s| &mut s.hotkey,
            k,
        ));
    if let Some(error) = s.settings_error {
        page = page.child(alert(k, error).key("settings-error"));
    }
    let mode = match s.saved.listen_mode {
        ListenMode::PushToTalk => MODE_PTT,
        ListenMode::Always => MODE_ALWAYS,
    };
    let modes = [
        SelectOption::new(MODE_PTT, i18n::MODE_PTT),
        SelectOption::new(MODE_ALWAYS, i18n::MODE_ALWAYS),
    ];
    let mode = Select::options("mode", modes)
        .label(i18n::MODE)
        .appearance(SelectAppearance::Field)
        .current(Some(mode))
        .open_state(&s.mode_open, |s: &mut Panel| &mut s.mode_open)
        .on_choose(|s: &mut Panel, id, _| {
            let mode = if id == MODE_ALWAYS {
                ListenMode::Always
            } else {
                ListenMode::PushToTalk
            };
            s.apply(move |n| n.listen_mode = mode, None);
        })
        .build(k, layer);
    page = page
        .child(Field::new().label(i18n::MODE).control(mode).build(k))
        .child(
            Checkbox::new(s.saved.headphones)
                .label(i18n::HEADPHONES)
                .on_toggle(|s: &mut Panel| {
                    let on = !s.saved.headphones;
                    s.apply(move |n| n.headphones = on, None);
                })
                .build(k)
                .key("headphones"),
        );
    let voice = if s.saved.voice_consent {
        i18n::CONSENT_GIVEN
    } else {
        i18n::CONSENT_NONE
    };
    page = page.child(note(k, voice).key("consent-state"));
    if s.saved.voice_consent {
        page = page.child(revoke(
            "consent-revoke",
            i18n::CONSENT_REVOKE,
            Prompt::Consent,
            k,
        ));
    }
    let given = s.saved.worker_consent();
    let worker = if given {
        i18n::WORKER_CONSENT_GIVEN
    } else {
        i18n::WORKER_CONSENT_NONE
    };
    page = page.child(note(k, worker).key("worker-consent-state"));
    if given {
        page = page.child(revoke(
            "worker-consent-revoke",
            i18n::WORKER_CONSENT_REVOKE,
            Prompt::WorkerConsent,
            k,
        ));
    }
    page
}

fn revoke(key: &'static str, label: &str, consent: Prompt, k: &Kit) -> El {
    row().child(
        Button::new(label)
            .on_press(move |s: &mut Panel| s.apply(|_| {}, Some(consent)))
            .build(k)
            .key(key),
    )
}

/// A text setting: applied on Enter and when the field loses focus.
fn field(
    key: &'static str,
    label: &'static str,
    edit: &TextEdit,
    lens: fn(&mut Panel) -> &mut TextEdit,
    k: &Kit,
) -> El {
    Field::new()
        .label(label)
        .control(
            TextInput::new(edit)
                .label(label)
                .width(None)
                .on_edit(lens)
                .on_submit(|s: &mut Panel, _| s.commit_fields())
                .build(k)
                .key(key),
        )
        .build(k)
        .on_focus_within_change(|s: &mut Panel, focused, _| {
            if !focused {
                s.commit_fields();
            }
        })
}

fn key_field(f: &KeyField, i: usize, k: &Kit) -> El {
    let state = if f.saved {
        i18n::KEY_SAVED
    } else {
        i18n::KEY_MISSING
    };
    let button = |label: &str, press: fn(&mut Panel, usize)| {
        Button::new(label)
            .on_press(move |s: &mut Panel| press(s, i))
            .build(k)
            .label(format!("{label}: {}", f.label))
    };
    col()
        .key(format!("key-{}", f.name))
        .gap(8.0)
        .w_full()
        .child(
            Field::new()
                .label(f.label)
                .control(
                    TextInput::new(f.input.as_secure_edit())
                        .label(f.label)
                        .placeholder(i18n::KEY_PLACEHOLDER)
                        .width(None)
                        .on_edit(move |s: &mut Panel| s.keys[i].input.as_secure_edit_mut())
                        .on_submit(move |s: &mut Panel, _| s.save_key(i))
                        .build(k)
                        .key(f.name),
                )
                .build(k),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(button(i18n::SAVE, Panel::save_key).key("save"))
                .child(button(i18n::DELETE, Panel::delete_key).key("delete"))
                .child(note(k, state).key("state").role("status")),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_reload_keeps_the_field_in_use() {
        let mut p = Panel::default();
        p.hotkey.replace_text("Ctrl+Alt+");
        p.hotkey.focused = true;
        p.voice.replace_text("nobody");
        p.show_settings(SettingsView {
            settings: Settings {
                model: "new-model".into(),
                ..Default::default()
            },
            damaged: false,
            unreadable: false,
            hotkey_taken: true,
        });
        assert_eq!(p.hotkey.text, "Ctrl+Alt+", "the user is still typing");
        assert_eq!(
            (p.model.text.as_str(), p.voice.text.as_str()),
            ("new-model", "")
        );
        assert_eq!(p.settings_error, Some(i18n::error_text("hotkey_taken")));
    }

    #[test]
    fn panel_quick_changes_build_on_each_other() {
        let view = |settings| SettingsView {
            settings,
            damaged: false,
            unreadable: false,
            hotkey_taken: false,
        };
        let mut p = Panel::default();
        p.apply(|n| n.headphones = true, None);
        p.voice.replace_text("Puck");
        p.commit_fields();
        // The answer to an earlier change arrives while later ones are under way.
        p.show_settings(view(Settings::default()));
        p.apply(|n| n.listen_mode = ListenMode::Always, None);
        let all = Settings {
            headphones: true,
            voice: "Puck".into(),
            listen_mode: ListenMode::Always,
            ..Default::default()
        };
        assert_eq!((&p.saved, p.pending), (&all, 3));
        // Once nothing is under way, the core's settings win.
        p.pending = 0;
        p.show_settings(view(Settings::default()));
        assert_eq!(p.saved, Settings::default());
        assert_eq!(p.voice.text, "");
    }

    #[test]
    fn panel_voice_consent_does_not_replace_the_worker_one() {
        let mut p = Panel {
            consent: vec![Prompt::Consent, Prompt::WorkerConsent],
            ..Default::default()
        };
        p.accept_consent();
        assert_eq!(p.consent, [Prompt::Consent]);
        p.decline_consent();
        assert!(p.consent.is_empty());
    }

    #[test]
    fn panel_keeps_the_last_turns() {
        let mut p = Panel::default();
        for i in 0..=TURNS_MAX {
            p.add_turn(Turn {
                who: "user",
                text: i.to_string(),
                at: 0,
                found: None,
                files: None,
            });
        }
        assert_eq!((p.turns.len(), p.turns[0].text.as_str()), (TURNS_MAX, "1"));
    }
}
