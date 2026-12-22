# Design: M0 — skeleton

## Context

The repo holds docs only (see proposal.md, Why). The toolchain on the dev machine (Windows 11): Rust 1.99, Node 25 / npm 11, DeskDive 0.4.1, agent-desktop 1.4.1. M0–M3 are built and verified on Windows. The macOS branches must compile behind `#[cfg(target_os = "macos")]` from the start, but they are run and verified in M4.

## Goals / Non-Goals

**Goals:**
- A minimal Tauri 2 app that later milestones extend without restructuring.
- Every surface can be verified by `agent-desktop` and by `manox --diagnose --json`, so the orchestrated build can check itself.

**Non-Goals:**
- No audio streaming, talker, workers or settings file. Those come in M1 and M2.
- No empty Conversation or Jobs tabs. Each tab arrives with its milestone.
- No installers. Those come in M5.

## Decisions

1. **Scaffold with `create-tauri-app`, template `vanilla-ts`, npm.** This gives the smallest frontend (DESIGN, PRD §6). Alternative considered: a framework template (React or Svelte). Rejected by AGENTS.md (no frontend framework). Identifier `com.manox.app`, product name `Manox`, binary `manox`.
2. **Two windows declared in `tauri.conf.json`.**
   - `capsule`: `decorations:false`, `transparent:true`, `alwaysOnTop:true`, `skipTaskbar:true`, `focus:false`, `resizable:false`, `shadow:false`. The Rust core positions it at startup from the primary monitor's work area, and calls `set_ignore_cursor_events(true)` while idle.
   - `panel`: normal window, `visible:false` at start, 420×640. `CloseRequested` is turned into a hide. A keydown listener for Esc in `src/` sends the `panel_hide` intent.
   - If the footprint budget fails, decision 7 applies.
3. **Tray** uses the Tauri 2 `tray-icon` feature with a Rust-built menu. Menu strings come from `src-tauri/src/i18n.rs`.
4. **Single instance** uses `tauri-plugin-single-instance`. Its callback shows and focuses the panel. The `--diagnose` argument is handled in `main()` before the Tauri builder runs, so diagnose never reaches the plugin and never touches a running instance.
5. **Console output on Windows.** The release binary uses the `windows` subsystem, so `--diagnose` calls `AttachConsole(ATTACH_PARENT_PROCESS)` (`windows-sys`) before printing. This lives in `src-tauri/src/platform/windows.rs`. On macOS it is a no-op.
6. **Secrets** use `keyring` 3 with the `windows-native` and `apple-native` features, service `manox`, accounts `gemini_api_key` and `openrouter_api_key`. IPC commands:
   - `secret_status() -> {gemini: bool, openrouter: bool}`
   - `secret_set(name, value)`
   - `secret_delete(name)`

   Key values cross IPC only from UI to core, never back. `name` is checked against the two allowed accounts, because it crosses a trust boundary. Unit tests use the `keyring` mock credential builder.
7. **Footprint.** WebView2 is the main RAM cost. The panel is created lazily on first open and destroyed on hide, if the measured idle RAM with a pre-created hidden panel exceeds 120 MB. The capsule webview stays alive. Measure first, then pick.
8. **DeskDive check** spawns `deskdive mcp` and writes the JSON-RPC lines `initialize`, `notifications/initialized` and `tools/list`. It reads stdout until the `tools/list` response arrives or 5 s pass, then kills the child. The version comes from `serverInfo.version` in the `initialize` response (one process instead of a second `deskdive --version` run). The response parser is a pure function with a unit test on a captured fixture.
9. **Microphone check** uses `cpal` `default_input_device()` plus `default_input_config()`. The detail is the device name and sample rate. `cpal` is added now because M1 needs it anyway.
10. **Localisation.** There are two tiny tables: `src-tauri/src/i18n.rs` for the tray and CLI, and `src/i18n.ts` for the UI. Both are key → Russian string. There is no i18n library (light footprint).
11. **Accessibility.** The UI uses native `<button>`, `<input>` and `<label for>` elements, plus `aria-label` where the visible text is not enough. The capsule root has `role="status"` and an `aria-label` with the phase text. WebView2 and WKWebView expose these elements to UIA and AX, which is what `agent-desktop` reads.

## Risks / Trade-offs

- [The transparent always-on-top capsule flickers, or takes focus on some Windows builds] → Use `focus:false` and show it with `show()` without `set_focus()`. Verify with `agent-desktop` that the foreground window does not change.
- [WebView2 alone takes more than 120 MB] → Use the lazy panel (decision 7). If the capsule alone exceeds the budget, record the measurement in LOG and raise it in M5. Do not silently change the target.
- [`deskdive mcp` prints log lines on stdout before the JSON] → The parser skips lines that are not JSON.
- [Tray menu is hard to reach with `agent-desktop`] → Verify the tray items through the actions they trigger. A second launch and Settings are reachable without the tray. Do a manual tray check once.

## Open Questions

- Real WebView2 idle RAM on the reference machine. This decides decision 7 and is measured in the tasks.
