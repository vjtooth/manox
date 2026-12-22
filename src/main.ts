import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { errorText, reasonText, t } from "./i18n";

// The UI only shows state and sends intents; the Rust core does the work.

type KeyName = "gemini" | "openrouter";
type SecretStatus = Record<KeyName, boolean>;
type Phase = "idle" | "listening" | "speaking" | "error";
type PhaseInfo = { phase: Phase; reason: string | null; detail: string; hotkey: string };
type VoiceState = PhaseInfo & {
  listening: boolean;
  pending: Prompt | null;
  first_audio_ms: number | null;
};
type Prompt = "consent" | "no_key";
type Turn = { who: "user" | "talker"; text: string; at: number };
type Settings = {
  model: string;
  voice: string;
  hotkey: string;
  listen_mode: "push_to_talk" | "always";
  headphones: boolean;
  voice_consent: boolean;
};
type SettingsView = {
  settings: Settings;
  damaged: boolean;
  unreadable: boolean;
  hotkey_taken: boolean;
};

const CAPTION_MAX = 60;
const TURNS_MAX = 500;

const label = getCurrentWindow().label;
document.body.classList.add(label);
if (label === "capsule") initCapsule();
else initPanel();

function byId<T extends HTMLElement = HTMLElement>(id: string): T {
  return document.getElementById(id) as T;
}

function initCapsule() {
  const capsule = byId("capsule");
  const text = capsule.querySelector<HTMLElement>(".cap-text")!;
  const bars = [...capsule.querySelectorAll<HTMLElement>(".wave i")];
  let info: PhaseInfo = { phase: "idle", reason: null, detail: "", hotkey: "" };
  let caption = "";

  const render = () => {
    capsule.className = `capsule phase-${info.phase}`;
    if (info.phase === "listening") {
      capsule.setAttribute("aria-label", t("capsuleListening"));
      text.textContent = info.hotkey ? `${t("listening")} ${info.hotkey}` : t("listening");
    } else if (info.phase === "speaking") {
      capsule.setAttribute("aria-label", t("capsuleSpeaking"));
      text.textContent = caption.length > CAPTION_MAX ? `…${caption.slice(-CAPTION_MAX + 1)}` : caption;
    } else if (info.phase === "error") {
      const reason = reasonText(info.reason);
      capsule.setAttribute("aria-label", reason);
      text.textContent = reason;
    } else {
      capsule.setAttribute("aria-label", t("capsuleIdle"));
      text.textContent = "";
    }
  };

  listen<PhaseInfo>("talker://phase", (e) => {
    if (e.payload.phase !== "speaking") caption = "";
    info = e.payload;
    render();
  });
  listen<string>("talker://caption", (e) => {
    caption = e.payload;
    if (info.phase === "speaking") render();
  });
  listen<{ mic: number; out: number }>("audio://level", (e) => {
    const raw = info.phase === "speaking" ? e.payload.out : e.payload.mic;
    const level = Math.min(1, raw * 6);
    capsule.style.setProperty("--level", level.toFixed(3));
    // Each bar gets its own jitter, so the waveform moves even at a steady level.
    for (const bar of bars) bar.style.setProperty("--bar", (level * (0.5 + Math.random() * 0.5)).toFixed(3));
  });
  // Clickable only in the error phase (the core turns click-through off then).
  capsule.addEventListener("click", () => {
    if (info.phase === "error") invoke("panel_show");
  });
  render();
  capsule.hidden = false;
}

function initPanel() {
  const panel = byId("panel");
  const error = byId("error");
  const listenBtn = byId<HTMLButtonElement>("listen");
  const status = byId("voice-status");
  const consent = byId("consent");
  const settingsTitle = byId("settings-title");
  const settingsError = byId("settings-error");
  const warning = byId("settings-warning");
  const turns = byId("turns");
  const turnsEmpty = byId("turns-empty");
  let listening = false;

  const text: Record<string, string> = {
    "consent-title": t("consentTitle"),
    "consent-text": t("consentText"),
    "consent-accept": t("consentAccept"),
    "consent-cancel": t("consentCancel"),
    "tab-conversation": t("tabConversation"),
    "tab-settings": t("tabSettings"),
    "turns-empty": t("turnsEmpty"),
    "settings-title": t("settingsTitle"),
    "talker-title": t("talkerTitle"),
    "lbl-model": t("model"),
    "lbl-voice": t("voice"),
    "lbl-hotkey": t("hotkey"),
    "lbl-mode": t("mode"),
    "lbl-headphones": t("headphones"),
    "consent-revoke": t("consentRevoke"),
  };
  for (const [id, value] of Object.entries(text)) byId(id).textContent = value;
  const mode = byId<HTMLSelectElement>("set-mode");
  mode.options[0].textContent = t("modePtt");
  mode.options[1].textContent = t("modeAlways");

  // Tabs
  const tabs = { conversation: byId("tab-conversation"), settings: byId("tab-settings") };
  const views = { conversation: byId("view-conversation"), settings: byId("view-settings") };
  const showTab = (name: keyof typeof tabs) => {
    for (const key of Object.keys(tabs) as (keyof typeof tabs)[]) {
      tabs[key].setAttribute("aria-selected", String(key === name));
      views[key].hidden = key !== name;
    }
  };
  tabs.conversation.addEventListener("click", () => showTab("conversation"));
  tabs.settings.addEventListener("click", () => showTab("settings"));

  // Keys
  const states = new Map<KeyName, HTMLElement>();
  const template = byId<HTMLTemplateElement>("key-template");
  for (const section of document.querySelectorAll<HTMLElement>("section.key")) {
    const name = section.dataset.key as KeyName;
    const keyLabel = t(name === "gemini" ? "geminiKey" : "openrouterKey");
    section.append(template.content.cloneNode(true));
    const input = section.querySelector<HTMLInputElement>(".key-input")!;
    const labelEl = section.querySelector<HTMLLabelElement>(".key-label")!;
    const save = section.querySelector<HTMLButtonElement>(".key-save")!;
    const del = section.querySelector<HTMLButtonElement>(".key-delete")!;
    input.id = `${name}-input`;
    input.placeholder = t("inputPlaceholder");
    labelEl.htmlFor = input.id;
    labelEl.textContent = keyLabel;
    save.textContent = t("save");
    save.setAttribute("aria-label", t("saveAria", { key: keyLabel }));
    del.textContent = t("delete");
    del.setAttribute("aria-label", t("deleteAria", { key: keyLabel }));
    states.set(name, section.querySelector<HTMLElement>(".key-state")!);

    const doSave = () =>
      act(invoke("secret_set", { name, value: input.value }), () => (input.value = ""));
    save.addEventListener("click", doSave);
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") doSave();
    });
    del.addEventListener("click", () => act(invoke("secret_delete", { name })));
  }

  async function act(call: Promise<unknown>, onOk?: () => void) {
    try {
      await call;
      error.textContent = "";
      onOk?.();
    } catch (code) {
      error.textContent = errorText(code);
    }
    await refreshKeys();
  }

  async function refreshKeys() {
    let status: SecretStatus = { gemini: false, openrouter: false };
    try {
      status = await invoke<SecretStatus>("secret_status");
    } catch (code) {
      error.textContent = errorText(code);
    }
    for (const [name, el] of states) el.textContent = t(status[name] ? "keySaved" : "keyMissing");
  }

  // Talker settings: every change is applied at once.
  const fields = {
    model: byId<HTMLInputElement>("set-model"),
    voice: byId<HTMLInputElement>("set-voice"),
    hotkey: byId<HTMLInputElement>("set-hotkey"),
    headphones: byId<HTMLInputElement>("set-headphones"),
  };
  let saved: Settings | null = null;
  const consentState = byId("consent-state");
  const revoke = byId<HTMLButtonElement>("consent-revoke");
  const fill = (s: Settings) => {
    saved = s;
    consentState.textContent = t(s.voice_consent ? "consentGiven" : "consentNone");
    revoke.hidden = !s.voice_consent;
    fields.model.value = s.model;
    fields.voice.value = s.voice;
    fields.hotkey.value = s.hotkey;
    mode.value = s.listen_mode;
    fields.headphones.checked = s.headphones;
  };
  async function loadSettings() {
    const view = await invoke<SettingsView>("settings_get");
    fill(view.settings);
    warning.textContent = view.unreadable
      ? t("settingsUnreadable")
      : view.damaged
        ? t("settingsDamaged")
        : "";
    settingsError.textContent = view.hotkey_taken ? errorText("hotkey_taken") : "";
  }
  async function saveSettings(withdrawConsent = false) {
    if (!saved) return;
    const next: Settings = {
      ...saved,
      model: fields.model.value.trim() || saved.model,
      voice: fields.voice.value.trim(),
      hotkey: fields.hotkey.value.trim(),
      listen_mode: mode.value as Settings["listen_mode"],
      headphones: fields.headphones.checked,
    };
    let failed = "";
    try {
      // Consent travels as an explicit flag: the core ignores `voice_consent` in `settings`.
      await invoke("settings_set", { settings: next, withdrawConsent });
    } catch (code) {
      failed = errorText(code);
    }
    // Reload either way: a refused change puts the saved values back in the fields.
    await loadSettings().catch(() => {});
    if (failed) settingsError.textContent = failed;
  }
  for (const el of [fields.model, fields.voice, fields.hotkey, fields.headphones, mode]) {
    el.addEventListener("change", () => saveSettings());
  }
  revoke.addEventListener("click", () => saveSettings(true));

  // Listening, phase and prompts
  const renderListening = () => {
    listenBtn.textContent = t(listening ? "listenStop" : "listenStart");
  };
  const renderPhase = (p: PhaseInfo) => {
    if (!listening && p.phase !== "error") status.textContent = t("statusOff");
    else if (p.phase === "listening") status.textContent = t("listening");
    else if (p.phase === "speaking") status.textContent = t("statusSpeaking");
    else if (p.phase === "error")
      status.textContent = p.detail ? `${reasonText(p.reason)}: ${p.detail}` : reasonText(p.reason);
    else status.textContent = t("statusIdle");
  };
  const handlePrompt = (p: Prompt | null) => {
    if (p === "consent") {
      consent.hidden = false;
      byId("consent-accept").focus();
    } else if (p === "no_key") {
      showTab("settings");
      error.textContent = errorText("no_key");
      byId("gemini-input").focus();
    }
  };
  const latency = byId("latency");
  const renderLatency = (ms: number | null) => {
    latency.textContent = ms === null ? "" : t("firstAudio", { ms: String(ms) });
  };
  listen<number>("talker://latency", (e) => renderLatency(e.payload));
  async function refreshVoice() {
    const s = await invoke<VoiceState>("voice_state");
    renderLatency(s.first_audio_ms);
    listening = s.listening;
    renderListening();
    renderPhase(s);
    handlePrompt(s.pending);
  }
  listenBtn.addEventListener("click", async () => {
    try {
      await invoke("listen_set", { on: !listening });
    } catch (code) {
      if (code === "consent" || code === "no_key") handlePrompt(code);
      else error.textContent = errorText(code);
    }
  });
  byId("consent-accept").addEventListener("click", async () => {
    consent.hidden = true;
    try {
      await invoke("consent_accept");
    } catch (code) {
      if (code === "no_key") handlePrompt(code);
      else error.textContent = errorText(code);
    }
    await loadSettings().catch(() => {});
  });
  byId("consent-cancel").addEventListener("click", () => {
    consent.hidden = true;
    invoke("prompt_dismiss");
  });
  listen<boolean>("voice://listening", (e) => {
    listening = e.payload;
    renderListening();
  });
  listen<PhaseInfo>("talker://phase", (e) => renderPhase(e.payload));
  listen<Prompt>("voice://prompt", (e) => handlePrompt(e.payload));

  // Conversation
  const time = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });
  const addTurn = (turn: Turn) => {
    const li = document.createElement("li");
    li.className = `turn ${turn.who}`;
    const head = document.createElement("div");
    head.className = "turn-head";
    const who = document.createElement("strong");
    who.textContent = t(turn.who === "user" ? "whoUser" : "whoTalker");
    const at = document.createElement("time");
    at.dateTime = new Date(turn.at).toISOString();
    at.textContent = time.format(turn.at);
    head.append(who, " ", at);
    const body = document.createElement("p");
    body.textContent = turn.text;
    li.append(head, body);
    turns.append(li);
    while (turns.children.length > TURNS_MAX) turns.firstElementChild!.remove();
    turnsEmpty.hidden = true;
    li.scrollIntoView({ block: "end" });
  };
  listen<Turn>("transcript://turn", (e) => addTurn(e.payload));

  const openSettings = () => {
    showTab("settings");
    settingsTitle.focus();
  };
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") invoke("panel_hide");
  });
  listen<boolean>("panel-shown", (e) => {
    error.textContent = "";
    refreshKeys();
    refreshVoice();
    loadSettings().catch(() => {});
    if (e.payload) openSettings();
  });

  showTab("conversation");
  panel.hidden = false;
  refreshKeys();
  loadSettings().catch(() => {});
  invoke<Turn[]>("transcript_get").then((list) => list.forEach(addTurn));
  // The core opens a new panel with #settings when the tray's settings item was picked.
  if (location.hash === "#settings") openSettings();
  refreshVoice();
}
