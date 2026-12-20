# Design: M3 — worker choice

## Context

M2 defined `trait Worker { prepare, start, cancel, name }`, the stream-to-steps mapping pattern, the process-tree kill, and the worker instructions. Codex CLI 0.177 offers `codex exec --json`, `-C <dir>`, `--skip-git-repo-check`, `--ephemeral`, `-s <sandbox>`, `-c key=value` config overrides and an experimental `app-server`. DeskDive 0.4.1 serves MCP with `deskdive mcp` (line-delimited JSON-RPC on stdio).

## Goals / Non-Goals

**Goals:**
- Two more workers behind the existing trait, with no orchestrator changes.
- Every worker reports the same step vocabulary.

**Non-Goals:**
- No Codex `app-server` warm mode. It is experimental; revisit when it is stable (ROADMAP open question).
- No per-task worker routing. The worker is a single user setting.

## Decisions

1. **Codex command.**

   `codex exec --json --skip-git-repo-check --ephemeral -C <work> -s read-only -c 'mcp_servers.deskdive.command="deskdive"' -c 'mcp_servers.deskdive.args=["mcp"]' -c approval_policy="never" <prompt>`

   The prompt is the worker rules plus the task. `approval_policy=never` means a refused command fails instead of prompting (spec: no interactive approval). The read-only sandbox blocks file writes. App launching goes through DeskDive (`desktop_act` launch), or through `Start-Process` if the sandbox allows it. Task 1.1 checks which works and records it. If the `-c` keys are deprecated in favour of a profile, write `<work>/codex.config.toml` and use `-p`. `prepare()` is a no-op (cold start per job; Codex has no warm mode yet).
2. **Codex events.** The JSON lines `item.started` and `item.completed` with item types `mcp_tool_call`, `command_execution` and `agent_message` map to steps. The last `agent_message` is the result, and `turn.failed` or `error` means failed. These are pure mapping functions with fixtures recorded from a real run.
3. **helium loop in Rust.** `rmcp` is the stdio client to `deskdive mcp`, and its `tools/list` is turned into OpenAI-style `tools` for `POST https://openrouter.ai/api/v1/chat/completions` (`reqwest` with rustls, non-streaming). The loop:
   - send the messages;
   - for each `tool_calls` entry, call `tools/call` and append a `tool` message;
   - repeat until there are no tool calls, or the 40-turn cap.

   Cancel drops the request future (`tokio::select!` on a cancel token) and kills the MCP child through the M2 platform kill. Screenshots from `desktop_observe` (image content) are passed as image parts when the model supports them, otherwise as text descriptions.
4. **Readiness probe** (Settings and diagnose share it): `which` the CLI plus `--version`; helium is ready when the OpenRouter key exists. "Not signed in" is detected only when a job fails with an auth error. There is no extra probe at startup, to keep the footprint light.
5. **Settings.** The fields are `worker: "claude"|"codex"|"helium"` and `helium_model: String`. The orchestrator reads the worker at job start, so a mid-job change does not affect the running job. Switching away from Claude closes its warm process. Switching back pre-spawns one.

## Risks / Trade-offs

- [The `google/gemini-helium` id is not on OpenRouter, or behaves differently] → The model id is a setting. The self-test reveals a 404 at once.
- [The Codex read-only sandbox blocks `Start-Process`] → Launch through DeskDive instead. Decided in task 1.1.
- [A cold Codex start makes the first action slower than 4 s] → Accepted. The PRD 4 s target is set for warm Claude Code only. Record the Codex number in LOG.
- [`rmcp` adds weight] → It is already planned in ARCHITECTURE §1. If its size hurts the 15 MB installer budget, replace it with roughly 100 lines of JSON-RPC reusing the M0 DeskDive probe code.
