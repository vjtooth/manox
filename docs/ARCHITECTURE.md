# Manox — architecture

> The Rust core does all the work: voice session, job orchestration and worker processes. The Tauri webview only displays state and sends user intents.

Requirements: [PRD.md](PRD.md).

## 1. Stack

**Tauri 2.** The Rust core and the UI (HTML/CSS/TS) run in the system webview: WebView2 on Windows, WKWebView on macOS. Tauri does not ship its own browser the way Electron does.

| Concern | Choice |
|---|---|
| Audio in/out | `cpal` (16 kHz mono PCM16 in, 24 kHz out) on the OS default devices; a small streaming linear resampler in `audio/` converts from and to the device rate (`rubato` 5 was dropped: it needs extra adapter crates, and speech into a 16 kHz model does not need a sinc filter) |
| Gemini Live | `tokio-tungstenite` (rustls with the `ring` provider, OS root certificates) WebSocket to `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`, header `x-goog-api-key` |
| Hotkey | `tauri-plugin-global-shortcut` |
| Secrets | OS keychain via `keyring` (Windows Credential Manager / macOS Keychain); never in config files |
| Workers | child processes via `tokio::process`, JSON lines over stdio |
| MCP client (helium loop) | `rmcp` crate, stdio transport to `deskdive mcp` |
| UI | Vanilla TS + CSS; no framework needed for a capsule and one panel |

Because the UI is display only, a stalled webview does not stop a running task.

## 2. Components

```mermaid
flowchart LR
  MIC[Mic / hotkey] --> CORE
  subgraph CORE[Rust core]
    T[Talker<br/>Gemini Live session] <--> O[Orchestrator<br/>job state, cancel, progress]
    O --> W1[Claude Code adapter]
    O --> W2[Codex adapter]
    O --> W3[helium loop<br/>OpenRouter + MCP]
  end
  W1 & W2 & W3 --> D[DeskDive MCP<br/>desktop_observe / desktop_act]
  T --> SPK[Speaker]
  O -- events --> UI[Capsule + panel]
```

Source layout. Built in M0 and M1 (the other modules arrive with their milestones):

```
src-tauri/src/
  main.rs          entry: --diagnose / --selftest before Tauri, then app setup, tray, hotkey plugin, windows, IPC commands
  secrets.rs       keyring wrapper (service `manox`), allowed key names, error codes; `get` for the core only
  settings.rs      settings.json (non-secret preferences): defaults, atomic write, `.bak` on a parse error
  diagnostics.rs   `manox --diagnose [--json]`: microphone, keys, DeskDive MCP probe
  audio/mod.rs     cpal capture (16 kHz PCM16, 40 ms chunks) and playback (queue, flush), resampler, echo gate, levels
  talker/          Gemini Live client without Tauri types: protocol.rs (setup, messages, parser),
                   session.rs (connect, pump, reconnect with resumption handle, backoff), selftest.rs
  voice.rs         controller on its own actor thread: listening on/off, push-to-talk, consent and key checks,
                   phases, transcript, UI events. The main thread and IPC commands only send it messages
  i18n.rs          Russian strings for the tray and CLI
  platform/        mod.rs + windows.rs / macos.rs behind #[cfg]: console attach, foreground hand-off, process-tree kill
  bin/manox-cli.rs console-subsystem `manox-cli --diagnose|--selftest voice [--json]`: terminals wait for it and keep its exit code
src-tauri/capabilities/ capsule.json (core:default + panel_show), panel.json (core:default + key, settings, voice, transcript commands)
src-tauri/fixtures/ captured `deskdive mcp` output for parser tests
src/               capsule + panel UI (main.ts, i18n.ts, styles.css), one page that renders by window label
```

Planned for later milestones:

```
src-tauri/src/
  orchestrator/    job state machine, cancel, progress events        (M2)
  workers/         claude.rs, codex.rs, helium.rs (trait Worker)     (M2–M3)
```

Windows (as built in M0):

| Label | Created | Behaviour |
|---|---|---|
| `capsule` | at start (`tauri.conf.json`) | Borderless, transparent, always on top, no taskbar entry, not focusable. 96×24 while idle, 320×44 in the listening, speaking and error phases; re-placed bottom centre of the primary work area on every phase change. Click-through (`set_ignore_cursor_events`) except in the error phase, where a click opens the panel |
| `panel` | on open (tray, tray left click, second launch) | 420×640. Close or Esc destroys it, the process and capsule keep running. Created lazily because a hidden pre-created panel kept a second WebView2 renderer alive (design decision 7, numbers in LOG) |

IPC commands (UI → core). `build.rs` declares them in an app manifest, so a window may call only what its capability grants: the panel gets all but `panel_show`, the capsule only `panel_show`. All commands are `async`, so keychain and file calls stay off the main thread. Key values only travel UI → core:

| Command | Returns |
|---|---|
| `secret_status()` | `{gemini: bool, openrouter: bool}` |
| `secret_set(name, value)` | `()`; `name` ∈ `gemini`, `openrouter`; error codes `unknown_name`, `empty_value`, `keychain` |
| `secret_delete(name)` | `()` |
| `panel_hide()` | `()`; destroys the panel |
| `panel_show()` | `()`; capsule only, on a click in the error phase |
| `settings_get()` | `{settings, damaged, unreadable, hotkey_taken}` |
| `settings_set(settings, withdrawConsent)` | `()`; applied at once (hotkey re-registered, session restarted on a model, voice or mode change). `settings.voice_consent` is ignored; `withdrawConsent: true` withdraws consent and stops a running session. Settings are saved before the old hotkey is dropped, and a failed save keeps the old hotkey; error codes `hotkey_invalid`, `hotkey_taken`, `io` (also while `settings.json` is unreadable) |
| `voice_state()` | `{listening, phase, reason, detail, hotkey, pending, first_audio_ms}`; `pending` ∈ `consent`, `no_key` |
| `listen_set(on)` | `()`; error codes `consent` (panel shows the disclosure), `no_key` (panel opens on Settings) |
| `consent_accept()` | `()`; stores `voice_consent` and starts listening |
| `prompt_dismiss()` | `()`; "Отмена" on the disclosure |
| `transcript_get()` | `[{who, text, at}]`, at most 500 turns, memory only |

Core → UI events:

| Event | Payload |
|---|---|
| `panel-shown` | `true` when opened as Settings |
| `talker://phase` | `{phase: idle\|listening\|speaking\|error, reason, detail, hotkey}`, only on change |
| `talker://caption` | the current answer's output transcript so far, to the capsule only |
| `transcript://turn` | `{who: user\|talker, text, at}` at every `turnComplete`, to the panel only |
| `talker://latency` | hotkey release to first talker audio, ms, to the panel only |
| `audio://level` | `{mic, out}` RMS, to the capsule only, 20 Hz, only in the listening and speaking phases |
| `voice://listening` | `bool` |
| `voice://prompt` | `consent` or `no_key` |

## 3. Talker

As built in M1 (no tools yet):

- **Setup** (`talker/protocol.rs`): `model: models/<setting>`; `generationConfig.responseModalities: ["AUDIO"]` plus `speechConfig.voiceConfig.prebuiltVoiceConfig.voiceName` unless the voice setting is empty; a short Russian `systemInstruction`; `inputAudioTranscription` and `outputAudioTranscription`; `sessionResumption {handle?}`; `contextWindowCompression.slidingWindow`. Push-to-talk sets `realtimeInputConfig.automaticActivityDetection.disabled: true` and sends `activityStart` / `activityEnd`; always-listening uses server VAD. Audio goes up as `realtimeInput.audio` (base64 PCM16, `audio/pcm;rate=16000`, 40 ms chunks).
- **Session lifetime** (`voice.rs`): listening on opens the session and the output stream; listening off drops both. In push-to-talk the session stays open between presses and the microphone opens only while the hotkey is held; holding the hotkey while listening is off starts listening first. A change of model, voice or listen mode restarts the session. Consent is checked before the key, and no connection is attempted without a key.
- **Resilience** (`talker/session.rs`): `turnComplete` only ends the turn. On socket close, error or `goAway` after a session of at least 5 s the client reconnects at once with the latest `sessionResumptionUpdate.newHandle`; failed connects, and sessions that end sooner, retry after 1, 2, 4, 8 s, then every 15 s, and the capsule shows "Нет связи" until `setupComplete`. After two server refusals with a handle (a close or error once the socket is open, or an HTTP error on the upgrade) the client starts a fresh session without it; network failures (DNS, TCP, TLS, timeout) keep the handle. Audio captured while offline is dropped; control messages (`activityStart`/`activityEnd`, text) are kept and sent in order, and an activity that was open on the lost socket is opened again. An open socket is pinged every 5 s; no frame (not even the pong) for 10 s ends it, so an outage between push-to-talk turns still shows "Нет связи".
- **Echo control** (`audio/`): in speaker mode microphone chunks are dropped while talker audio plays and for 300 ms after; headphones mode never gates, and `serverContent.interrupted` flushes the playback queue.
- **Devices**: always the OS default devices. A stream error (WASAPI reports a default-device change or a lost device this way) makes the next 50 ms tick rebuild the streams. A missing microphone or speaker is retried every second and shows "Нет микрофона" / "Нет динамиков"; without a speaker talker audio is dropped, not queued.
- **Threading**: `voice.rs` runs one actor thread that owns every piece of voice state. Tray and hotkey handlers (main thread) and IPC commands send it messages and never wait on it from the main thread, so its window calls (capsule resize, panel) cannot deadlock, and keychain reads and audio device opens never block the UI.
- **Self-test**: `manox --selftest voice [--json]` (or `manox-cli`) connects with the stored key and the saved model, sends the text turn "Скажи: тест пройден", and passes when audio and a non-empty output transcript arrive within 10 s. It prints `first_audio_ms` and `connect_ms`, plays nothing, and on failure prints the server's close reason (never the key).

Planned (M2 and later):

- Function tools: `delegate_task(task)`, `cancel_task()`, `task_status()`, and `open_app(name)` for the fast path (§6).
- The talker answers a tool call immediately with `{status: started, job}`. Completion and progress are injected later as user content `[WORKER #n] …`.
- A `session_resumption` handle and `context_window_compression.sliding_window` keep the session alive across server-side disconnects.
- The receive stream ends at every `turn_complete`; this is normal, not a disconnect. **Prototype lesson:** treating it as a disconnect reconnected after every turn and killed the mic loop.
- Echo control: on speakers the mic is muted while the talker speaks; in headphones mode the mic stays open and the user can interrupt (`server_content.interrupted` flushes playback).

## 4. Orchestrator

- Only one job runs at a time, because the desktop is a single shared resource. A new `delegate_task` cancels the running job.
- Job states are `queued → running → done | failed | cancelled`. Every transition emits an event to the UI and, when relevant, to the talker.
- Cancelling kills the whole process tree: Windows `taskkill /T /F /PID`, macOS `kill -TERM -<pgid>`.
- Each job has a timeout (default 600 s) and is killed with a spoken notice when it expires.

## 5. Workers

All workers implement `trait Worker { start(task), cancel(), events() }`.

| Worker | Process | Notes |
|---|---|---|
| Claude Code | one **long-lived** `claude -p --input-format stream-json --output-format stream-json --model sonnet --allowedTools mcp__deskdive "PowerShell(Start-Process:*)"` (macOS: `Bash(open:*)`), run in an empty work dir | Starting `claude -p` per task costs 5–8 s; a warm process does not. Streaming gives step-by-step progress |
| Codex | `codex exec --json` (app-server mode once verified), with the deskdive MCP in its config | Uses the user's subscription |
| helium | built-in agent loop in Rust: OpenRouter chat completions, tools = DeskDive MCP tool list | No external CLI; cheapest and fastest per step |

Worker prompt rules (prototype lessons):

- Launch apps with the OS launcher (`Start-Process` / `open -a`), not by clicking through the Start menu.
- If DeskDive reports `paused`, call `session_resume` and continue.
- A DeskDive `reviewing` confirm card cannot be approved over MCP; tell the user to press it on screen.
- Finish with 1–3 sentences: what was done and what is on screen.

## 6. Fast path

Trivial intents ("open Notepad", "open Chrome") skip the worker: the talker calls `open_app(name)` and the core launches the app directly. Target: ≤ 1 s from end of speech to app start.

## 7. Known external issues

- DeskDive [#161](https://github.com/lymvista/DeskDive/issues/161): Windows foreground lock keeps launched windows behind. Launching through the shell avoids most of it.
- The google-genai Python SDK 3.12 used a Live API version that returned HTTP 404. Manox talks to the WebSocket directly and pins `v1beta`.
