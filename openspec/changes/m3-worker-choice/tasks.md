# Tasks: M3 — worker choice

Requires `m2-hands` to be archived. Build and verify on Windows.

## 1. Codex worker

- [ ] 1.1 Probe Codex 0.177 by hand with design decision 1. Confirm:
  - DeskDive MCP tools are listed;
  - no approval prompt blocks;
  - whether `Start-Process` works under `-s read-only`.

  Record the working command and the JSON event types in ARCHITECTURE §5, and save the event stream as a test fixture.
- [ ] 1.2 Implement `workers/codex.rs` (spawn with the platform kill, the event mapping, the result, "Codex не найден"). Unit test the mapping on the recorded fixture. Verify that `cargo test codex` passes.
- [ ] 1.3 Verify that `manox --selftest worker --worker codex --json` passes on this machine, and record the timings in LOG.

## 2. helium worker

- [ ] 2.1 Add the MCP stdio client (`rmcp`, or the small JSON-RPC client from design decision 3) to `deskdive mcp`: `tools/list` and `tools/call`. Verify with a test against the real `deskdive mcp` (ignored by default, run on this machine) that lists `desktop_observe` and `desktop_act`.
- [ ] 2.2 Implement `workers/helium.rs`: the loop, the 40-turn cap, retry once, cancel through `select!`, and the key read from the keychain only into the header. Unit test with a mock HTTP server: tool-call round trip, cap reached, 429 twice means failed with "429", cancel mid-request. Verify that `cargo test helium` passes.
- [ ] 2.3 Verify that `manox --selftest worker --worker helium --json` passes with a real OpenRouter key. If the model id is rejected, fix the default and record it in LOG.

## 3. Settings and diagnostics

- [ ] 3.1 Add the settings fields `worker` and `helium_model`, a readiness probe per worker, and the Settings UI (a radio group with status text, plus the model field). Switching to or from Claude stops or pre-spawns the warm process. Verify with `agent-desktop`:
  - the options show their readiness;
  - switching to helium mid-job leaves the running job on Claude Code (check its Jobs row) and runs the next job on helium.
- [ ] 3.2 Add the `codex` check, the selection-aware `openrouter_key` and `claude` statuses, and `--worker` for the self-test. Verify that `manox --diagnose --json` reports `codex` `ok`, and that the exit code becomes 1 when helium is selected without a key.

## 4. Docs and integration

- [ ] 4.1 Update ARCHITECTURE §5 (all three workers as built), resolve the ROADMAP Codex open question (per-job `exec`, `app-server` deferred), and add a LOG entry. Verify that the docs match the code.
- [ ] 4.2 Integration: for each worker, run the self-test 5 times and one voice-delegated task with a cancel mid-way. Verify no orphaned processes (`Get-CimInstance Win32_Process` for codex, node and deskdive), and record the success rates in LOG.

## Workflow follow-up

- Archive `m3-worker-choice` before starting `m4-macos`.
