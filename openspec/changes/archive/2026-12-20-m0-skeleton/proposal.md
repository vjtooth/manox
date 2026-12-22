# Proposal: M0 — skeleton

## Why

Manox has docs and no code yet. Every later milestone (voice, hands, worker choice, macOS, polish) needs a running Tauri 2 app first. It must have a tray, a capsule and a panel, keep keys in the OS keychain, and include a diagnostic command that tells whether the machine is ready. This is change 1 of 6 (M0–M5 in `docs/ROADMAP.md`). They run in order, and each is archived before the next starts.

## What Changes

- Scaffold the Tauri 2 app: Rust core in `src-tauri/`, vanilla TS + CSS UI in `src/`.
- Run as a single instance. A second launch opens the panel of the running instance.
- Add a tray icon with a menu: open panel, settings, quit.
- Add a capsule window: bottom centre, always on top, click-through while idle (idle phase only in M0).
- Add a panel window with a Settings tab for the Gemini and OpenRouter keys. Esc hides it.
- Store keys in the OS keychain, and never show or log them after saving.
- `manox --diagnose [--json]` checks the microphone, the keys and DeskDive, and exits with a status code.
- Use Russian-first localised strings, and give every control an accessible name, so `agent-desktop` can verify the UI.
- Measure the idle footprint baseline against PRD §6.

## Capabilities

### New Capabilities
- `app-shell`: process lifecycle (single instance, quit), tray, capsule and panel windows, localisation, accessibility, idle footprint.
- `secrets`: storing, replacing and deleting API keys in the OS keychain without ever exposing them.
- `diagnostics`: the `manox --diagnose` command-line check of machine readiness.

### Modified Capabilities
- None. There are no specs yet.

## Impact

- New code: `src-tauri/` (Rust core), `src/` (UI), `package.json`, `src-tauri/tauri.conf.json`.
- New dependencies: `tauri` 2 (tray feature), `tauri-plugin-single-instance`, `keyring` 3, `cpal` (device probe only), `serde`/`serde_json`, `tokio`; on Windows `windows-sys` (console attach).
- Docs: `docs/ARCHITECTURE.md` (layout as built), `docs/LOG.md`.
- Verification: `cargo test`, `manox --diagnose --json`, `agent-desktop` snapshots of the Manox windows.
