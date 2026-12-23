# Design

## Context

See [proposal.md](proposal.md) for the reasons and the measurements. What shapes the approach:

- Tauri types appear in `main.rs` (builder, tray, windows, 12 IPC commands) and in `voice.rs` (`AppHandle`, `Emitter`, tray `MenuItem`, global shortcut, two `async_runtime::spawn` calls). `audio/`, `talker/`, `secrets.rs`, `settings.rs`, `diagnostics.rs` and `manox-cli` have none.
- `voice.rs` is an actor on its own thread. Everything else sends it messages.
- Rune runs one UI thread. Other threads change UI state with `AppHandle::update` and `OverlayHandle::update`, which queue a closure. That fits the actor.
- Rune facts below were read in the source at `080b6271e3f0d3e15b2d7c0a718265217a6a8084`. "Probe" marks what was also run on Windows.

## Goals / Non-Goals

**Goals:**

- Replace the UI layer without changing voice, audio or storage behaviour.
- Keep all Rune types inside `ui/`, so another UI library could replace it.
- Be able to stop after the gate with the Tauri app unchanged.

**Non-Goals:**

- A visual redesign, light theme or capsule position setting (M5).
- macOS runtime checks (M4). macOS must compile and pass tests, as today.
- An installer (M5).
- Replacing `keyring` with Rune's credential store: stored keys must stay readable.

## Decisions

1. **Shell features come from Rune, not from extra crates.** One event loop owns them all, and Rune can fake hotkeys in headless scripts.

   | Need | Today | With Rune | Seen in the probe |
   |---|---|---|---|
   | Tray | `tauri` tray | `Tray::new`, `TrayEvent`, `Tray::set_menu` to change the listening item | Icon created; menu clicks not tested |
   | Push-to-talk | `tauri-plugin-global-shortcut` | `AppHandle::register_hold_shortcut` (press and release), `unregister_shortcut` | Registers; a taken combination returns `Conflict`. Real key hold not tested |
   | Single instance | `tauri-plugin-single-instance` | `rune::single_instance(id)` first in `run_app`, `App::on_reopen` opens the panel | Second process exits 0, first one gets the event |
   | Capsule | WebView window | `OverlaySpec`, `OverlayInput::None` or `All`, `resize`, bottom edge | Click-through switches; focus stays in the other app |
   | Panel | WebView window | main window of a `windowless()` + `keep_running()` app | Opens and closes; the process stays |
   | Reduced motion | CSS media query | Rune reads the same Windows setting | Not tested |

   *Alternative:* the `tray-icon` and `global-hotkey` crates, which Tauri itself uses. They need a message loop on their thread and add a second owner of OS events. They remain the fallback if one Rune feature fails the gate.

2. **The capsule uses `RendererKind::Cpu`; the panel uses the GPU.** In the probe the CPU capsule needed 32 MB while listening and the GPU capsule 91 MB. The CPU renderer has no blur, which the capsule does not use. The panel calls `release_gpu_when_closed()`, so its GPU memory goes away on close. Non-Windows systems ignore the CPU setting and use the GPU.

3. **The voice actor talks to the UI through a small trait.** `voice.rs` gets `trait UiSink: Send` with one method per current event (phase, caption, level, turn, latency, listening, prompt, open panel). `ui/` implements it with Rune handles; tests use a recording fake. The hotkey goes through the same boundary, and its result decides "Сочетание занято" as now. *Alternative:* pass Rune handles into `voice.rs`; rejected, because Rune types would spread into the core.

4. **UI handlers never wait.** Rune handlers run on the UI thread. Keychain, settings and voice calls run on a worker, and the result comes back through `update`. `register_hold_shortcut` waits for the UI thread when called from another thread, so the UI thread must never wait for the voice actor. This is the same rule that fixed the M1 deadlock.

5. **An own tokio runtime** replaces `tauri::async_runtime`, created once at app start and handed to the voice actor.

6. **Levels stay events.** The capsule updates at 20 Hz only while listening or speaking and draws nothing otherwise.

7. **Layout.** `src-tauri/` moves to the repository root with `git mv` as the last code step, when the TypeScript `src/` is gone. UI code lives in `src/ui/{mod,capsule,panel,scenes}.rs`, texts in `src/i18n.rs`. The window icon and Windows app manifest, which `tauri-build` embeds today, move to a small `build.rs`.

8. **Dependency pin.** `rune` and `rune-kit` use one full commit hash, with only the features Manox needs. An update is its own pull request that shows the new and old PNGs. The URL is our fork `github.com/vjtooth/rune`, so the build does not depend on the upstream repository; the commit itself is upstream's.

9. **Headless check.** Rune's `tooling` feature adds `--list-scenes`, `--snap`, `--tree` and `--window`. With the reduced feature set Manox needs, debug builds do not include it on their own: in the probe the flags were silently ignored and the normal app started. So Manox gets a cargo feature `ui-check` that turns it on, used by developers and CI and never by the release build. With it, the probe rendered the panel in 0.9 s including start, and the capsule through `--window`. Rune still runs the code before `App::run`, so the tray, single instance and core must not start in a headless run. Each scene is plain sample state, set without touching the core. A Rust test walks every scene and checks names, overflow and window bounds. A CI step writes the PNGs and uploads them. There is no pixel comparison: text rendering differs between machines, and the reviewer looks at the images.

10. **Order in the roadmap.** After M1 and before M2, for the reasons in the proposal. *Before M5 only* was considered and rejected: the UI would be written in TypeScript for M2 and rewritten together with macOS and installer work.

## Gate

Group 1 of [tasks.md](tasks.md) decides stop or go. All must hold on the development machine with the real core linked in, release build:

| Check | Go when |
|---|---|
| Idle RAM after start | < 60 MB working set |
| Idle RAM after panel use | < 100 MB working set |
| Idle CPU | < 1 % over 60 s |
| Compressed size (NSIS uses LZMA) | < 14 MB |
| Push-to-talk by a real key, 20 times | 20 presses and 20 releases, no stuck key |
| Tray menu | every item works; the listening text changes |
| Accessibility | every panel control and the capsule phase is named in UI Automation; Narrator reads the key field |
| Panel by keyboard | Tab, Shift+Tab, Enter, Space, Esc reach everything |
| Russian input | typing and pasting in a text field works, also after a layout switch |
| Second screen or scaling change | the capsule returns to the bottom centre of the primary screen |

One failed row means: file the issue upstream, try the fallback from decision 1 or 2 for at most a day, then stop and report to the owner.

## Risks / Trade-offs

- [Rune changes daily and has no stable release] → Pinned revision, separate update pull requests, Rune types only in `ui/`.
- [Rune is abandoned or changes direction] → MIT licence and a fork; the core does not depend on it, so the loss is limited to `ui/`.
- [A bug in one part of the UI can now stop voice, because everything is one process] → Today the webview is separate, and a crash there leaves the core running. The release profile uses `panic = "abort"`, so a UI panic ends Manox. Change it to unwinding with Rune's `recover_panics`, and measure the size in the gate.
- [The compressed app comes close to 15 MB] → Size-optimised profile and fewer Rune features. If it still fails, the owner decides whether to raise the limit.
- [Longer builds: the probe needed 7 min 20 s for a cold release build] → CI cache. Debug builds are what developers and the headless check use.
- [`agent-desktop` cannot see the capsule] → A small UI Automation script for capsule checks; the headless element tree covers the rest.
- [macOS stays unproven until M4] → CI keeps compiling and testing it. M4 measures RAM and full-screen behaviour first.

## Migration Plan

1. Gate in a separate binary next to the Tauri app.
2. Build the full UI there until it matches M1.
3. Switch `manox` to it, delete the Tauri parts, move the project to the root.
4. Update the docs and the open M2, M4 and M5 changes.

Rollback before step 3 is deleting the new binary. After step 3 it is reverting the pull request: settings and keys keep their format in both directions.
