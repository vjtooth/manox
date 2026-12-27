# Proposal: M3 — worker choice

> Revised 2026-12-27 for Manox's own hands. The first version was written for DeskDive.

## Why

PRD goal 4 says the user chooses the worker: Claude Code, Codex or helium. Today only Claude Code works, so a user who pays for Codex, or has neither CLI, cannot give Manox any task. The hands (`m2-hands`) are a plain MCP server inside Manox and do not depend on the worker, so another worker is only another brain for the same hands.

The goal holds without DeskDive. One old argument does not: helium is not shown to be the cheapest or fastest worker. Its lasting advantage is that it needs no external CLI and no subscription, only an OpenRouter key.

This is change 4 of 6. It requires `m2-hands`, which is merged and is archived after PR 9.

## What Changes

- A Codex worker: one `codex exec --json` process per job, with the hands as its MCP server, Codex's own tools switched off, and its events turned into steps.
- A helium worker: a small model loop in Manox over OpenRouter chat completions (default model `google/gemini-helium`, until the cost of a real job is measured), whose tools are the tool list of the hands.
- The same hands, questions, private windows and rules for all three workers. The code that decides what asks the user does not change.
- Apps opened with `open_app` are started by the Manox core, not by the hands. Codex keeps its MCP servers in a process group that takes their children down with it, so a Notepad opened the present way would close with the job.
- A worker picker in Settings with the readiness of each worker, and a field for the helium model. A change applies to the next job.
- Consent per worker, because window contents go to another company: Anthropic, OpenAI, or OpenRouter and the provider of the chosen model.
- `--diagnose` gains `codex` and judges `claude`, `codex` and `openrouter_key` by the selected worker. `--selftest worker` accepts `--worker`.

## Capabilities

### New Capabilities
- `codex-worker`: running desktop tasks through the user's Codex CLI with the hands of Manox.
- `helium-worker`: running desktop tasks through Manox's own model loop on OpenRouter with the hands of Manox.

### Modified Capabilities
- `settings`: adds the worker choice, the readiness of each worker and the helium model id.
- `job-orchestrator`: the worker consent names the receiver of the window contents and is given per worker.
- `diagnostics`: adds the Codex check, judges the OpenRouter key by selection, and lets the self-test pick the worker.

`job-orchestrator` is created by `m2-hands`; it is in `openspec/specs/` once that change is archived.

## Impact

- New Rust modules: `workers/codex.rs`, `workers/helium.rs`. Shared parts of `workers/claude.rs` (rules, step texts, work directory) move to `workers/mod.rs`.
- Changed: `workers/ask.rs` and `hands.rs` (starting apps through the core), `platform/windows.rs` (no breakaway from the process tree any more), `jobs.rs` (the worker can be replaced between jobs), `voice.rs`, `settings.rs`, `diagnostics.rs`, `workers/selftest.rs`, `ui/panel.rs`, `ui/scenes.rs`, `i18n.rs`, both `main` files.
- New dependency: `reqwest`, for HTTPS requests to OpenRouter. No MCP library: the client side is a few JSON lines over stdio.
- After the update Manox asks for the Claude Code consent once more.
- Cost: Codex jobs use the user's ChatGPT plan or API account, helium jobs their OpenRouter balance.
- Docs: PRD §7 (receivers of window contents), ARCHITECTURE §1, §2, §4 and §5, DESIGN §3, ROADMAP, LOG.
