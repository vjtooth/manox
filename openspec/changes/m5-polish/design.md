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
4. **Themes.** The panel already builds its `rune-kit` palette from `cx.system_dark()`; the setting replaces that value. "System" keeps it. The capsule gets a light and a dark set of its few colours. The setting reaches both through `AppHandle::update` and `OverlayHandle::update`.
5. **Capsule position** recomputes from the monitor work area, which Rune does for `ScreenEdge::Bottom` and `ScreenEdge::Top`.
6. **Bundles.**
   - An NSIS script (`RequestExecutionLevel user`, LZMA) for Windows, and for macOS the `Manox.app` of M4, joined from both architectures with `lipo` and packed with `hdiutil`. No web runtime is needed.
   - Size levers if the budget is exceeded: `lto=true`, `codegen-units=1` and fewer Rune features. The profile already uses `opt-level="s"`, thin LTO and `strip`. Keep `panic="unwind"`: a UI panic must not end voice.
   - Measure first.
7. **Version.** A single source: `Cargo.toml`. `build.rs` passes it to `manox.rc`, and the installer script gets it as a define. `--version` is handled in `main()` like `--diagnose`. v1 is `1.0.0`.

## Risks / Trade-offs

- [The 1 s budget is eaten by the talker deciding on a tool call] → Measure the stages (speech end, tool call, launch, window). If the model's tool-call latency dominates, tune the system instruction ("for opening apps call `open_app` at once, without speaking first").
- [A universal macOS binary roughly doubles the size] → If the dmg is over 15 MB, ship separate arm64 and x64 dmgs and record the deviation.
- [Unsigned installers are blocked by corporate policy] → Out of scope for personal v1. Signing stays an open question.

## Open Questions

- Code-signing certificates (Windows EV/OV, Apple Developer ID). Signing does not change the specs or tasks of this change. It is a release step added when certificates exist.
