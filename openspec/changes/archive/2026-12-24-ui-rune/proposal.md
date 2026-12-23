# Proposal: move the UI from WebView to Rune

Status: spec for the owner's approval. No implementation in this pull request.

## Why

Idle Manox uses 366.5 MB of RAM (working set, seven processes) against a target of less than 120 MB, and almost all of it is WebView2 (LOG 2026-12-20). The capsule is always on screen, so closing windows cannot fix this. [Rune](https://github.com/anomalyco/rune) (MIT) draws the UI natively from Rust. It can also render any screen to PNG without a display, so an agent can check its own UI work.

A throwaway probe on the development machine (Rune `080b6271`, Windows 11, Intel Iris Xe, 175 % scale) had the capsule, a panel, a tray icon and a hold hotkey, but no Manox core:

| State | Working set | CPU | Processes |
|---|---|---|---|
| Manox today, capsule only | 366.5 MB | 0.02 % | 7 |
| Probe, idle capsule, CPU renderer | 26.6 MB | 0.000 % | 1 |
| Probe, waveform at 20 Hz, CPU renderer | 30.8 MB | 0.6 % | 1 |
| Probe, waveform at 20 Hz, GPU renderer | 91.2 MB | not measured | 1 |
| Probe, panel open (GPU) | 96–116 MB | 0.13 % settled | 1 |
| Probe, panel closed again | 65.5 MB | 0.000 % | 1 |

The summed working set counts memory shared between processes more than once, which makes today's number look worse. Private memory does not have that effect and shows the same picture: 147.1 MB today, 5.3 MB for the idle probe.

## Recommendation

**Yes, before M2, with a stop/go gate as the first task group.**

- **Before M2, because the UI is at its smallest now:** about 730 lines of TypeScript and CSS. M2 adds the Jobs tab, two capsule phases and a consent dialog, M4 adds macOS work specific to Tauri (`macOSPrivateApi`, `ns_window()`), and M5 adds CSS themes and a Tauri installer. Each of these would be written twice if the move came later.
- **With a gate, because Rune is pre-release.** Group 1 puts the real capsule and Manox core on Rune in a separate binary. If a gate check fails, the change stops there, the Tauri app is untouched, and M2 starts on Tauri.
- **The cost is a delay of M2.** If hands matter more than RAM right now, the alternative is to do M2 first and accept rewriting its UI.

## What Changes

- **BREAKING (internal):** the UI becomes Rust code on Rune. `src/`, `index.html`, `package.json`, Vite, `tauri.conf.json`, `capabilities/`, `permissions/`, the IPC commands and all `tauri*` crates go away. CI and development no longer need Node for the app.
- The Rust core stays: the voice actor, talker, audio, secrets (`keyring`), settings, diagnostics, `manox-cli`. Only its links to Tauri change.
- The tray, global hotkey, single instance and windows come from Rune instead of Tauri and its plugins.
- What the user sees stays the same: phases, sizes, texts, tabs and keyboard use. Existing keys and `settings.json` keep working.
- The idle RAM requirement becomes stricter and is met: less than 60 MB after start, less than 100 MB after the panel was opened and closed.
- New headless UI check: every UI state is rendered to PNG and an element tree in CI.
- After approval and a passed gate, the M2, M4 and M5 changes are updated where they name Tauri, CSS or WebView2.

## What Rune lacks

No critical gap was found for Windows. The probe confirmed a transparent, click-through, always-on-top capsule that does not take focus, a tray icon, a hotkey conflict error, a second launch handed to the first process, and Russian names in UI Automation. These gaps remain:

| Gap | Effect on Manox | Answer |
|---|---|---|
| No releases or tags; about 7,000 commits in the last month | API and behaviour can change with every update | Pin one revision; update only in its own pull request |
| Upstream takes issues, not pull requests | We cannot land our own fixes upstream | Keep a fork as a fallback, and keep Rune types inside `ui/` |
| No Windows installer: `rune bundle` makes a portable folder, `.zip` or MSIX, and MSIX must be signed | M5 promises a per-user `.exe` installer | Write a small NSIS script in M5 |
| Larger binary: the probe alone is 31.7 MB, 11.1 MB compressed; Manox today is 6.4 MB | The 15 MB installer limit gets tight | Gate check on the real binary |
| On Windows, `rune dev` restarts the app by default; live patching has known bugs there | "Hot reload" on the development machine means rebuild and restart | Use headless PNG for fast checks. Live patching is a macOS and Linux benefit |
| The low-memory CPU renderer for the capsule exists only on Windows. Upstream had not checked it in a live window when it shipped | On macOS the capsule uses the GPU renderer, with unknown RAM | The probe ran it on Windows. Measure macOS in M4 |
| `agent-desktop` does not list the capsule, because Rune makes it a tool window | Capsule checks by `agent-desktop` stop working | Read the capsule through UI Automation directly. The panel still works with `agent-desktop` |

**Not verified:** anything on macOS (no Mac here), a real key hold and release, clicks on the tray menu, Narrator, a display change, and NVIDIA or AMD graphics. Rune's own numbers show 69.6 MB for one GPU window on an RTX 3080 Ti against 22.2 MB on Intel.

## Capabilities

### New Capabilities
- `headless-ui`: rendering every UI state without a display, and the automatic UI check in CI.

### Modified Capabilities
- `app-shell`: the idle footprint gets a stricter limit that counts all processes, and Manox must run without a web runtime.

## Impact

- **Code:** new `ui/` module; `main.rs` and `voice.rs` lose their Tauri types; the Cargo project moves from `src-tauri/` to the repository root.
- **Dependencies:** `rune` and `rune-kit` in; `tauri`, `tauri-build`, two Tauri plugins and all npm packages out.
- **Security:** the IPC boundary and its per-window permissions disappear, because there is no web page left to isolate. A typed key stays in the process that already holds it, and the field is cleared after saving.
- **CI:** `app.yml` drops the Node steps and adds the headless UI check.
- **Docs:** AGENTS.md (the "Stack: Tauri 2" rule), PRD §6, ARCHITECTURE §1–2, DESIGN, ROADMAP, LOG.
- **Other changes:** `m2-hands`, `m4-macos` and `m5-polish` need small updates.
