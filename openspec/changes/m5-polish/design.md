# Design: M5 — polish

## Context

The talker tool plumbing (M2), the settings (M1) and the per-OS launch helpers (`platform/`, M2 and M4) already exist. ARCHITECTURE §6 defines the fast path. The ROADMAP open question "bundle DeskDive?" is resolved here: do not bundle (installer budget, independent release cycle).

## Goals / Non-Goals

**Goals:**
- Fast launch for the common case (`open_app` at most 1 s).
- Installers under the 15 MB budget.
- A final, measured v1.

**Non-Goals:**
- No code signing or notarisation. They need paid certificates (open question). Unsigned builds show SmartScreen or Gatekeeper warnings, which the README documents.
- No auto-update.
- No extra locales. Russian only in v1.

## Decisions

1. **App index.** It is built lazily on the first `open_app` and cached in memory, and rebuilt when a lookup misses (an app was installed since). On Windows, scan `.lnk` files under `%ProgramData%\Microsoft\Windows\Start Menu\Programs` and `%AppData%\Microsoft\Windows\Start Menu\Programs` (display name = file stem). Store apps are reached by falling back to `shell:AppsFolder` through `Get-StartApps` only when the `.lnk` index misses. On macOS, list the `.app` bundles in the three directories. There is no background scan, which keeps idle CPU low.
2. **Matching:** normalise (lowercase, trim, drop ".exe"/".app"), then use exact, then prefix, then substring. Ties go to the shortest name. The model is told to pass the app's real (usually English) name. Russian names ("Блокнот") resolve because Windows Start menu entries are localised on a Russian OS. Otherwise the model translates. There is no alias table.
3. **Launch** through `platform`: on Windows `ShellExecuteW` on the `.lnk` (or `explorer shell:AppsFolder\<AUMID>`); on macOS `open -a <path>`. Shell launch works around the foreground lock (#161). The tool answers `{status:"opened", app}` or `{status:"not_found"}`.
4. **Themes** are CSS custom properties on `:root[data-theme]`. "System" follows `prefers-color-scheme`. The core pushes the setting through an event, and both windows apply it.
5. **Capsule position** recomputes from the monitor work area, reusing the M0 placement function with a top or bottom anchor.
6. **Bundles.**
   - Tauri `bundle.targets: ["nsis","dmg"]`, NSIS `installMode: "currentUser"`, WebView2 `downloadBootstrapper`, and a macOS `universal-apple-darwin` build.
   - Size levers if the budget is exceeded: `opt-level="s"`, `lto=true`, `codegen-units=1`, `strip=true`, `panic="abort"` in the release profile.
   - Measure first.
7. **Version.** A single source: `Cargo.toml` version feeds `tauri.conf.json` (`version` from `../src-tauri/Cargo.toml`). `--version` is handled in `main()` like `--diagnose`. v1 is `1.0.0`.

## Risks / Trade-offs

- [The 1 s budget is eaten by the talker deciding on a tool call] → Measure the stages (speech end, tool call, launch, window). If the model's tool-call latency dominates, tune the system instruction ("for opening apps call `open_app` at once, without speaking first").
- [A universal macOS binary roughly doubles the size] → If the dmg is over 15 MB, ship separate arm64 and x64 dmgs and record the deviation.
- [Unsigned installers are blocked by corporate policy] → Out of scope for personal v1. Signing stays an open question.

## Open Questions

- Code-signing certificates (Windows EV/OV, Apple Developer ID). Signing does not change the specs or tasks of this change. It is a release step added when certificates exist.
