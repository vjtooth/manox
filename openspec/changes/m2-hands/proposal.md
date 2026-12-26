# Proposal: M2 — hands

## Why

After M1 the talker can talk but cannot do anything. The point of Manox is that a capable worker (Claude Code with DeskDive MCP) runs multi-step desktop tasks while the talker keeps talking (PRD §2, goals 2–3). This change adds the orchestrator, the Claude Code worker, the talker's task tools and the progress UI. This is change 3 of 6. It requires `m1-voice` and `ui-rune` to be archived. The UI parts are Rune code in `src/ui/`.

## What Changes

- An orchestrator that runs one job at a time. A new task cancels the running one. The job states are `queued → running → done | failed | cancelled`, plus a waiting-for-confirm sub-state. It also keeps a step log, a 600 s timeout and process-tree kill.
- A Claude Code worker: one `claude -p` stream-json process per job, with only DeskDive MCP and Manox's own `open_app` tool allowed. Its stream is parsed into Russian step lines and a final 1–3 sentence result.
- Talker tools `delegate_task`, `cancel_task` and `task_status`. Milestones are injected back as `[WORKER #n] …` and spoken.
- Capsule worker phases (running, waiting for confirm) and a panel Jobs tab with a Cancel button.
- A first-use consent: screenshots go to the worker's provider.
- A `claude` check in diagnose, and `manox --selftest worker`.

## Capabilities

### New Capabilities
- `job-orchestrator`: the job lifecycle (one at a time, cancel, timeout, states, steps, results, consent).
- `claude-worker`: running desktop tasks through a Claude Code process per job with DeskDive MCP.

### Modified Capabilities
- `voice-talker`: adds the task tools, worker milestone reporting and stop words.
- `app-shell`: adds the capsule worker phases and the panel Jobs tab.
- `diagnostics`: adds the Claude Code check and the worker self-test.

## Impact

- UI: `src/ui/{mod,capsule,panel,scenes}.rs`, `UiSink::job`, `Prompt::WorkerConsent`, strings in `i18n.rs`.
- New Rust modules: `jobs.rs`, `launcher.rs`, `workers/{mod,claude,selftest}.rs`, and the `platform/` process-tree kill (a Windows Job Object; a macOS process group stub).
- Work dir: `app_data_dir()/work` (empty) and a generated `mcp.json` for DeskDive.
- Cost: Claude Code jobs use the user's Claude subscription.
- Docs: ARCHITECTURE §4–5 (as built), LOG, ROADMAP open question on progress voicing (confirmed: milestones only).
