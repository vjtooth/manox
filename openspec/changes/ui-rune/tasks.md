# Tasks

Start only after the owner approved this change. Work on Windows and keep the macOS branches compiling.

## 1. Gate (stop or go)

- [x] 1.1 Pin `rune` to one `dev` commit, create the fork as a fallback, and add a second binary `manox-rune` that links the real core. Verify that `cargo build` passes on Windows and macOS in CI and that the Tauri `manox` still builds and runs.
- [x] 1.2 In `manox-rune`, show the capsule (idle and listening), a panel with one key field, the tray, the hold hotkey and the single instance. Verify each by hand once and with a UI Automation script for the names.
- [x] 1.3 Run every row of the gate table in design.md on the release build, including unwinding panics. Record the numbers in LOG. **Stop here and report to the owner if a row fails.**

## 2. Core without Tauri

- [x] 2.1 Add the `UiSink` trait and move the events, window calls and hotkey calls of `voice.rs` behind it. Verify with a recording fake: the existing voice tests pass, and new tests cover phase, caption, prompt and "Сочетание занято".
- [x] 2.2 Replace `tauri::async_runtime` with an own tokio runtime. Verify that `cargo test` passes and that `voice.rs`, `audio/` and `talker/` contain no `tauri`.

## 3. UI on Rune

- [x] 3.1 Move all UI texts to `i18n.rs`. Verify that the CI search finds no Cyrillic in `ui/`.
- [ ] 3.2 Build the capsule: idle, listening, speaking and error phases, caption, reduced motion, bottom centre, click-through except on error. Verify with scenes, a UI Automation script for the four names, and a click test on the error phase.
- [ ] 3.3 Build the panel frame and the Conversation tab: listening button, status line, consent, latency, turns with times. Verify with scenes and one spoken question that appears in the tab.
- [ ] 3.4 Build the Settings tab: keys (hidden input, cleared after saving), model, voice, hotkey, mode, headphones, consent withdrawal, damaged-file warnings. Verify with `agent-desktop`: save and delete a dummy key, change each setting and restart. The dummy key is in no log, file or accessibility snapshot.
- [ ] 3.5 Connect the tray, hotkey, single instance and quit. Verify headed: every tray item works, a second launch focuses the panel, and "Выход" leaves no Manox process.

## 4. Headless check

- [x] 4.1 Add the cargo feature `ui-check` and scenes for every phase, tab, prompt and error, and a test that checks names, cut-off text and window bounds in each. Verify that the test passes, that it fails when a name is removed or a text is made too long, and that a headless run creates no tray icon and a release build ignores the options.
- [x] 4.2 Add the CI step that renders all scenes on Windows and uploads the PNGs. Verify that the artifact of the pull request holds one PNG per scene.
- [x] 4.3 Describe the check and the edit-render-look loop in AGENTS.md. Verify that the commands work as written.

## 5. Switch and clean up

- [ ] 5.1 Make the Rune UI the `manox` binary. Delete the TypeScript UI, npm files, Tauri config, capabilities, permissions, IPC commands and `tauri*` crates; embed the icon and manifest in `build.rs`. Verify that `cargo tree` shows no `tauri`, `wry` or `webview2` crate, and that the icon shows in Explorer.
- [x] 5.2 Move the project from `src-tauri/` to the repository root and update CI. Verify that both CI jobs pass, including `--diagnose --json` and `--selftest voice --json`.
- [x] 5.3 Update AGENTS.md (stack rule, paths), PRD §6 (RAM target), ARCHITECTURE §1–2, DESIGN and ROADMAP. Verify that no doc describes the webview as current.
- [x] 5.4 Update the open changes: `m2-hands` (IPC and event names), `m4-macos` (`macOSPrivateApi`, `ns_window()`, npm and `tauri build` in CI), `m5-polish` (CSS themes, NSIS script instead of the Tauri bundler, no WebView2 step). Verify with `openspec validate --all --strict`.

## 6. Integration check

- [ ] 6.1 Repeat the M1 walkthrough on the release build with a real key: consent, push-to-talk, always listening, network cut for 20 s, stop listening, median latency of 10 turns at most 1 s. Record the results in LOG.
- [ ] 6.2 Measure idle RAM and CPU after start and after panel use, and check the process tree with the panel open. Verify against the `app-shell` delta and record the numbers in LOG.
- [ ] 6.3 Start the new version with the settings and key of the old one. Verify that the hotkey, consent and key are kept.

## Workflow follow-up

- Archive `ui-rune` before starting `m2-hands`.
