# Tasks: M0 — skeleton

Build and verify on Windows. Keep macOS branches compiling behind `#[cfg]` (they are run in M4). Use `agent-desktop` (skill `/agent-desktop`, `/agent-desktop-windows`) for UI checks. In PowerShell, quote refs: `'@s1:e3'`.

## 1. Scaffold

- [x] 1.1 Scaffold Tauri 2 with `npm create tauri-app@latest` (vanilla-ts) into the repo root (`src/`, `src-tauri/`, `package.json`). Set identifier `com.manox.app`, product `Manox`, binary `manox`. Verify that `npm run tauri dev` opens a window.
- [x] 1.2 Add the dependencies `tauri-plugin-single-instance`, `keyring` (windows-native, apple-native), `cpal`, `serde`, `serde_json`, `tokio`, and `windows-sys` (Windows only). Verify that `cargo build` and `cargo clippy -- -D warnings` pass in `src-tauri/`.
- [x] 1.3 Create the module layout from ARCHITECTURE §2 that M0 needs: `main.rs`, `secrets.rs`, `diagnostics.rs`, `i18n.rs`, and `platform/{mod,windows,macos}.rs`. Verify that `cargo check` passes.

## 2. App shell

- [x] 2.1 Configure the `capsule` window (design decision 2). Position it bottom centre from the primary monitor work area, and make it click-through while idle with `role="status"` and `aria-label="Manox: ожидание"`. Verify with `agent-desktop snapshot --app Manox` that the capsule window exists near the bottom centre, and that the foreground app did not change.
- [x] 2.2 Add the `panel` window: hidden at start, close turns into hide, Esc hides it. Verify with `agent-desktop`: open the panel, press Esc, confirm the panel window is gone while the `manox` process still runs.
- [x] 2.3 Add the tray icon and the menu "Открыть панель" / "Настройки" / "Выход" with Russian strings from `i18n.rs`. Verify manually once that each item does what the spec says. After "Выход", `Get-Process manox` returns nothing.
- [x] 2.4 Add the single-instance plugin, so that a second launch shows the panel. Verify: start `manox.exe` twice, then `agent-desktop` shows the panel, and `Get-Process manox` lists one process.
- [x] 2.5 Add `src/i18n.ts` and route all UI strings through it. Verify with `rg` that there are no Cyrillic literals in `src/` outside `i18n.ts`.

## 3. Secrets

- [x] 3.1 Implement `secrets.rs` (status, set, delete, allowed-name check) with unit tests on the `keyring` mock backend. Cover set, replace, delete, an unknown name being rejected, and a backend error being reported. Verify that `cargo test secrets` passes.
- [x] 3.2 Add the IPC commands `secret_status`, `secret_set` and `secret_delete`, and the Settings tab with fields for the Gemini and OpenRouter keys and the buttons "Сохранить" and "Удалить". Verify with `agent-desktop`:
  - type a dummy key and save;
  - the field shows "Ключ сохранён" and the snapshot does not contain the dummy value;
  - `cmdkey /list | Select-String manox` shows the entry;
  - "Удалить" removes it.
- [x] 3.3 Confirm that key values never reach logs: run the app with `RUST_LOG=trace`, save a dummy key, and `rg` the log output for the value (expect no hit).

## 4. Diagnostics

- [x] 4.1 Parse `--diagnose` and `--json` in `main()` before the Tauri builder, and attach to the parent console on Windows. Verify that `manox --diagnose` prints in PowerShell while another instance runs, and that the running instance shows no panel.
- [x] 4.2 Implement the checks `microphone`, `gemini_key`, `openrouter_key` and `deskdive`, with a 5 s limit each and the DeskDive child killed on timeout. Unit test the `tools/list` parser on a fixture captured from `deskdive mcp`. Verify that `cargo test diagnostics` passes.
- [x] 4.3 Add the line output and the JSON output plus the exit code. Verify on this machine:
  - `manox --diagnose --json` parses;
  - it reports `deskdive` `ok` with `0.4.1`;
  - the exit code is 1 with no Gemini key and 0 after saving one.

## 5. Footprint and docs

- [x] 5.1 Measure idle RAM and CPU of the Manox process tree. Use a release build, the panel hidden, and 60 s idle, then sum the working sets of `manox` and its `msedgewebview2` children. Apply design decision 7 if the result is over 120 MB. Verify that the measured numbers are written to `docs/LOG.md`.
- [x] 5.2 Update `docs/ARCHITECTURE.md` §2 (layout as built, windows, IPC commands) and `README.md` status. Add a dated entry to `docs/LOG.md`. Verify that the docs match the code (file names exist).

## 6. Integration check

- [x] 6.1 Run a release build (`npm run tauri build -- --no-bundle`), then run an `agent-desktop` walkthrough: start the app, capsule visible, second launch opens the panel, save and delete a key, Esc hides the panel, run `--diagnose --json`, then quit. Verify that all steps pass and record the result in `docs/LOG.md`.

## Workflow follow-up

- Archive `m0-skeleton` (`openspec archive m0-skeleton`) before starting `m1-voice`, because M1 adds requirements to `app-shell` and `diagnostics`.
