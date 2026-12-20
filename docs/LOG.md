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
