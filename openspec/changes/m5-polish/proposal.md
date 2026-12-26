# Proposal: M5 — polish

> 2026-12-27: Manox no longer uses DeskDive; it has its own hands (`m2-hands`, design decision 11). This plan still names DeskDive. Revise it before starting.

## Why

After M4 Manox works on both OSes, but three v1 promises are still open:
- "open app X" must take at most 1 s, and today every app launch goes through a worker that needs seconds (PRD §6);
- the user cannot choose the theme or the capsule position (DESIGN §3);
- there is no installer (installer under 15 MB, PRD §6).

This change closes v1 and re-measures every PRD §6 metric. This is change 6 of 6. It requires `m4-macos` to be archived.

## What Changes

- Fast path: a talker tool `open_app(name)` that resolves an installed app and launches it in the core, with no worker. An unknown name falls back to `delegate_task`.
- Appearance: the theme (system, light or dark) and the capsule position (bottom centre or top centre), applied live.
- Distribution: a Windows NSIS installer (per-user) and a macOS universal `.dmg`, each under 15 MB. The version is shown in Settings. DeskDive is not bundled, and onboarding points to its install.
- Final v1 verification: all PRD §6 metrics measured on both OSes and recorded.

## Capabilities

### New Capabilities
- `fast-path`: launching installed apps directly from a spoken request without a worker.
- `appearance`: the theme and capsule placement preferences.
- `distribution`: installable packages, the size budget, versioning, and the external dependency policy.

### Modified Capabilities
- None. The `open_app` tool is owned by `fast-path`, and the theme and position settings by `appearance`.

## Impact

- Code: `fast_path.rs` (app index plus launch through `platform/`), the talker tool declaration, the themes, and the capsule placement.
- Build: installer scripts (NSIS, universal dmg), and the version from `Cargo.toml`.
- Docs: README (install), ROADMAP (v1 done, open questions resolved), PRD §6 measured values, LOG.
