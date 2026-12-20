# Manox — architecture

> The Rust core does all the work: voice session, job orchestration and worker processes. The Tauri webview only displays state and sends user intents.

Requirements: [PRD.md](PRD.md).

## 1. Stack

**Tauri 2.** The Rust core and the UI (HTML/CSS/TS) run in the system webview: WebView2 on Windows, WKWebView on macOS. Tauri does not ship its own browser the way Electron does.

| Concern | Choice |
|---|---|
| Audio in/out | `cpal` (16 kHz mono PCM16 in, 24 kHz out); resample with `rubato` if the device rate differs |
| Gemini Live | `tokio-tungstenite` WebSocket to `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`, header `x-goog-api-key` |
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

Planned source layout:

```
src-tauri/src/
  main.rs          app setup, tray, windows, IPC commands
  audio/           cpal capture + playback, echo gate
  talker/          Gemini Live client, tool dispatch, resumption
  orchestrator/    job state machine, cancel, progress events
  workers/         claude.rs, codex.rs, helium.rs (trait Worker)
  platform/        #[cfg(windows)] / #[cfg(macos)] process-tree kill, app launch
  secrets.rs       keyring wrapper
src/               capsule + panel UI (TS/CSS)
```

## 3. Talker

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
