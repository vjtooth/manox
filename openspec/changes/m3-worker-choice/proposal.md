# Proposal: M3 — worker choice

> 2026-12-27: Manox no longer uses DeskDive; it has its own hands (`m2-hands`, design decision 11). This plan still names DeskDive. Revise it before starting.

## Why

PRD goal 4 says the user chooses the worker: Claude Code, Codex or helium. Some users pay for Codex rather than Claude, and the helium loop (OpenRouter + DeskDive MCP, no external CLI) is the cheapest and fastest per step. M2 built the orchestrator around a `Worker` trait, so adding these two workers is additive. This is change 4 of 6. It requires `m2-hands` to be archived.

## What Changes

- A Codex worker: `codex exec --json` per job, with DeskDive MCP configured, no interactive approvals, and progress parsed from JSON events.
- A helium worker: a built-in Rust agent loop over OpenRouter chat completions (default model `google/gemini-helium`), whose tools are the DeskDive MCP tool list over stdio.
- A worker picker in Settings (Claude Code | Codex | helium) and a helium model id field. A change applies to the next job.
- Diagnose gains `codex` and `openrouter` checks, and the worker self-test accepts `--worker`.

## Capabilities

### New Capabilities
- `codex-worker`: running desktop tasks through the Codex CLI with DeskDive MCP.
- `helium-worker`: running desktop tasks through Manox's own model loop on OpenRouter with DeskDive MCP.

### Modified Capabilities
- `settings`: adds the worker choice and the helium model id.
- `diagnostics`: adds the Codex and OpenRouter checks, and lets the self-test pick the worker.

## Impact

- New Rust modules: `workers/codex.rs`, `workers/helium.rs`, and the MCP stdio client (`rmcp` crate, ARCHITECTURE §1).
- New dependency: `reqwest` (rustls) for OpenRouter, unless the talker's HTTP stack already covers it.
- The OpenRouter key is read from the keychain and sent only in the `Authorization` header.
- Docs: ARCHITECTURE §5 (as built), ROADMAP open question on Codex streaming, LOG.
