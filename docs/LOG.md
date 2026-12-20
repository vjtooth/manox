# Manox — log

## 2026-12-20 — project created

- Requested: a separate app where Gemini Live talks and another agent (Claude Code, Codex or helium) does the desktop work. It must run on Windows and macOS, be stable and fast, and stay light on weak PCs.
- Shipped: repository skeleton, `docs/SPEC.md` v1 draft (Tauri 2, architecture, performance budget, milestones M0–M5), `CLAUDE.md`.
- Same day: split `SPEC.md` into `PRD.md`, `ARCHITECTURE.md`, `DESIGN.md` and `ROADMAP.md`. Agent rules moved to `AGENTS.md`, and `CLAUDE.md` now only imports it (`@AGENTS.md`).
- Basis: the Python prototype `Obsidian/BrainMZ/01_Projects/Voice_Desk_Agent/bridge.py`. Its `--selftest` passed. The Claude Code worker with DeskDive MCP launched Notepad in 13 s, and its own observe-only run took 16 s.

## 2026-12-20 — v1 plan as OpenSpec changes

- Requested: plan the first version as separate specs, one per milestone. An orchestrated agent will build them in order and verify them with `agent-desktop`.
- Shipped: six OpenSpec changes `openspec/changes/m0-skeleton` … `m5-polish`. Each has a proposal, delta specs, a design and tasks. They must be applied and archived strictly in order, because later changes add requirements to `app-shell`, `diagnostics`, `settings` and `voice-talker`. Every task states its own check (`cargo test`, `manox --diagnose --json`, `manox --selftest voice|worker`, `agent-desktop` snapshots). Tasks marked **[Mac]** in M4 and M5 need a macOS machine.
- Verified: `openspec validate <change> --strict` passes for all six. No application code yet.

## 2026-12-20 — first commit, repository and CI

- Requested: make the first commit and the first pull request ("start of development") without writing M0 code.
- Shipped: initial commit on `main` with docs, agent rules and OpenSpec config, pushed to a private GitHub repository. The first pull request adds the six OpenSpec changes M0–M5 and a GitHub Actions workflow `.github/workflows/openspec.yml` that runs `openspec validate --all --strict` (OpenSpec 2.4.1) on every pull request and on pushes to `main`. `.gitignore` now also excludes `.env.*`, key files and `.claude/settings.local.json`.
- Verified: `openspec validate --all --strict` passes locally (6 of 6); CI result is on the pull request.

## 2026-12-20 — M0 skeleton (OpenSpec `m0-skeleton`)

- Requested: implement milestone M0 through `/opsx:apply m0-skeleton`, verify it, and open a pull request. M1+ untouched; the change is not archived yet.
- Shipped:
  - Tauri 2 app (vanilla TS, npm), identifier `com.manox.app`, product `Manox`, binary `manox`. Rust modules `main.rs`, `secrets.rs`, `diagnostics.rs`, `i18n.rs`, `platform/{mod,windows,macos}.rs`.
  - Capsule window: 96×24 logical, bottom centre of the primary work area, always on top, no taskbar entry, not focusable, click-through while idle, accessible name "Manox: ожидание" (`role="status"`).
  - Panel with the Settings section (Gemini and OpenRouter keys, "Сохранить" / "Удалить", state "Ключ сохранён" / "Ключ не задан", Russian errors). Esc and close destroy the panel; the process and capsule keep running. Tray menu "Открыть панель" / "Настройки" / "Выход", left click opens the panel. Single instance: a second launch shows the panel.
  - Keys in the OS keychain (service `manox`, accounts `gemini_api_key`, `openrouter_api_key`), IPC `secret_status` / `secret_set` / `secret_delete` / `panel_hide`. Values never travel core → UI.
  - `manox --diagnose [--json]`: `microphone`, `gemini_key`, `openrouter_key` (warn), `deskdive` (MCP `initialize` + `tools/list`, version from `serverInfo`), 5 s limit each, DeskDive child killed on timeout, exit code 0/1. Output on stdout is read as bytes, so a log line in a legacy code page cannot break the probe.
  - Windows: `AttachConsole(ATTACH_PARENT_PROCESS)` for `--diagnose`; `AllowSetForegroundWindow(ASFW_ANY)` at start so a user-started second launch can hand focus to the running instance.
  - CI `.github/workflows/app.yml`: Windows (UI typecheck + build, Cyrillic-literal check, `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `--diagnose --json` shape) and macOS (clippy + tests, compile check until M4).
- Verified (Windows 11, release build):
  - `cargo test`: 11 passed (secrets on the `keyring` mock: set, replace, delete, unknown name, empty value, backend error; diagnostics: `tools/list` parser on the captured DeskDive 0.4.1 fixture, log-line skipping, missing tools, missing program, hanging server → "таймаут"). `cargo clippy --all-targets -- -D warnings` clean. `rg` finds no Cyrillic in `src/` outside `i18n.ts`.
  - `agent-desktop`: capsule window at x 1324, y 1645, 232×64 px on a 2880 px wide display (centred, 21 px above the taskbar); extended style has `WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE`; the foreground window did not change at start. Second launch: panel window appears, one `manox` process. Every panel button and input has a non-empty name. Saving a dummy key: state "Ключ сохранён", input empty, the dummy value is not in the UIA snapshot, `cmdkey /list` shows `gemini_api_key.manox`. "Удалить" removes the entry. Empty input shows "Введите ключ.". Close removes the panel window while the process and capsule keep running.
  - `manox --diagnose --json` while the app runs: parses, `deskdive` ok "DeskDive 0.4.1, инструментов: 6", exit 1 without a Gemini key and 0 with one; the running instance shows no panel; the dummy key is not in the output. Run with `RUST_LOG=trace`: no hit for the dummy value in stdout/stderr or anywhere under `%LOCALAPPDATA%\com.manox.app` (WebView2 profile included).
  - Browser check of the panel UI (Vite + mocked Tauri IPC, Playwright): Esc sends `panel_hide`, Tab reaches every input and button, save clears the input.
  - Footprint, 60 s idle then 60 s sample, sum over `manox` and its `msedgewebview2` children:
    - panel pre-created and hidden: 8 processes, working set 432.4 MB, private 173.5 MB, CPU 0.003 %;
    - lazy panel (design decision 7, now shipped), capsule only: 7 processes, working set 366.5 MB, private 147.1 MB, CPU 0.02 %.
    The CPU target (< 1 %) is met. The RAM target (< 120 MB) is not met even with the capsule alone; WebView2's shared runtime processes dominate. The target is unchanged and raised for M5.
- Headed check (owner approved, `agent-desktop --headed`, release build): the tray context menu shows "Открыть панель", "Настройки", "Выход". "Открыть панель" opens the panel focused; Esc closes it while the process and capsule keep running. "Настройки" opens the panel focused with the "Настройки" heading focused. A second launch with the panel closed opens it focused, one `manox` process. "Выход" with the panel open: `Get-Process manox` returns nothing and no `msedgewebview2` with the `com.manox.app` profile remains (7 before).
- Note on headless runs: without `--headed`, a panel opened by a second launch from a background shell appears without focus (Windows foreground lock), and Esc cannot be sent.
- In PowerShell the release binary (GUI subsystem) is not awaited unless its output is piped: use `manox --diagnose | Out-Host` to get `$LASTEXITCODE`.

## 2026-12-20 — M0 review and security fixes (PR #2)

- Requested: fix two low security findings and five review comments on PR #2.
- Shipped:
  - `build.rs` declares an app manifest (`secret_status`, `secret_set`, `secret_delete`, `panel_hide`), so commands are opt-in per capability. `capabilities/panel.json` grants the four commands to the `panel` window only; `capabilities/capsule.json` gives the capsule `core:default` and nothing else. The old shared `default.json` is gone.
  - `secrets.rs` `is_set`: the value read to test existence is dropped at once (keyring 3 has no portable existence check), with a note that on macOS this read can show a keychain prompt. A non-UTF-8 stored value (`BadEncoding`) now counts as set, not as an error.
  - The secret IPC commands are `async`, so keychain calls run off the main thread.
  - New console-subsystem binary `manox-cli` (`manox-cli --diagnose [--json]`, 0.6 MB), built by the normal `tauri build`. cmd and PowerShell wait for it and keep its exit code; `manox --diagnose` still works but, as a GUI-subsystem exe, is not awaited.
  - DeskDive lookup on Windows searches PATH × PATHEXT, so `deskdive.cmd` / `.bat` shims are found. Empty or relative PATH entries are skipped, so nothing is picked up from the current directory (CWE-427, found by an automated security review). After the probe, the whole process tree is killed (`taskkill /T /F`), because a shim runs DeskDive as a grandchild.
  - CI runs `manox-cli --diagnose --json` in pwsh and asserts exit code 1 and the check ids.
  - ROADMAP: M4 note on `macOSPrivateApi` plus the `macos-private-api` feature for the transparent capsule.
- Verified:
  - `cargo test`: 13 passed (new: `BadEncoding` counts as set; a temporary `fakedd.cmd` shim is found via PATHEXT, probed to `ok` with version 0.4.1, and its `ping` grandchild is gone afterwards). `cargo clippy --all-targets -- -D warnings` clean on both binaries.
  - Resolved ACL (`gen/schemas/capabilities.json`): capsule `["core:default"]`, panel `core:default` + the four `allow-*` permissions.
  - Release build, `agent-desktop` headless: the panel saves a dummy Gemini key ("Ключ сохранён", `cmdkey` lists `gemini_api_key.manox`, value absent from the UIA snapshot) and deletes it ("Ключ не задан", entry gone).
  - Release `manox-cli` in PowerShell without a pipe: `$LASTEXITCODE` 1 without a Gemini key, 0 with one, 1 again after delete.
