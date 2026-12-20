# AGENTS.md — Manox

Manox is a Windows and macOS desktop app. Gemini Live is the voice that talks with the user, and a worker agent (Claude Code, Codex or a helium loop) operates the desktop through the DeskDive MCP server. This file is the operating manual for every coding agent (Claude Code, Codex, others) working in this repository.

## Read first

| Doc | What it holds |
|---|---|
| [docs/PRD.md](docs/PRD.md) | Problem, user, goals, non-goals, success metrics |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Stack, components, talker, orchestrator, workers |
| [docs/DESIGN.md](docs/DESIGN.md) | Capsule, panel, tray, voice UX |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Milestones M0–M5, open questions |
| [docs/LOG.md](docs/LOG.md) | Dated change log |

## Rules

- Stack: Tauri 2. All logic lives in the Rust core (`src-tauri/`). The UI (`src/`) only displays state and sends user intents. Do not put voice, worker or job logic in TypeScript.
- Cross-platform: every feature needs a plan for both Windows and macOS. Put platform-specific code behind `#[cfg(target_os = ...)]` in `src-tauri/src/platform/`.
- Secrets live in the OS keychain (`keyring`). Never write them to config files, logs, argv or the UI.
- Light footprint is a requirement (PRD §6). Do not add a heavy dependency, a frontend framework or a background polling loop without measuring the cost.
- Run one worker job at a time. Cancelling a job kills the whole process tree.
- Do not write application code until the user explicitly says to start.
- Docs after a change: update the affected doc (PRD, ARCHITECTURE, DESIGN or ROADMAP) when behaviour or structure changes. Add a dated entry to `docs/LOG.md` describing what was requested, what shipped and how it was verified, in the same commit or the next one.
- Use English for code, comments and docs. User-facing strings are localised, with Russian first.
