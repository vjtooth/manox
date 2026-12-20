# Manox — log

## 2026-12-20 — project created

- Requested: a separate app where Gemini Live talks and another agent (Claude Code, Codex or helium) does the desktop work. It must run on Windows and macOS, be stable and fast, and stay light on weak PCs.
- Shipped: repository skeleton, `docs/SPEC.md` v1 draft (Tauri 2, architecture, performance budget, milestones M0–M5), `CLAUDE.md`.
- Same day: split `SPEC.md` into `PRD.md`, `ARCHITECTURE.md`, `DESIGN.md` and `ROADMAP.md`. Agent rules moved to `AGENTS.md`, and `CLAUDE.md` now only imports it (`@AGENTS.md`).
- Basis: the Python prototype `Obsidian/BrainMZ/01_Projects/Voice_Desk_Agent/bridge.py`. Its `--selftest` passed. The Claude Code worker with DeskDive MCP launched Notepad in 13 s, and its own observe-only run took 16 s.
