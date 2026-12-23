# Design: M2 — hands

## Context

The prototype showed that a Claude Code worker with DeskDive MCP works, but it was slow cold: Notepad launched in 13 s, and `claude -p` startup alone takes 5–8 s (ARCHITECTURE §5, LOG). M1 provides the talker session, events and settings. Claude Code 2.1 supports `--input-format stream-json`, `--output-format stream-json`, `--tools`, `--allowedTools`, `--mcp-config`, `--strict-mcp-config`, `--permission-mode dontAsk` and `--append-system-prompt`.

## Goals / Non-Goals

**Goals:**
- A cancel that always wins: no orphaned processes, even if Manox crashes.
- A first action at most 4 s after delegation (warm).
- A `Worker` trait shape that M3 adds Codex and helium to without changing the orchestrator.

**Non-Goals:**
- No worker picker. Claude Code is the only worker until M3.
- No fast path `open_app`. That comes in M5.
- No approving DeskDive confirm cards over MCP. It is not possible (PRD §7).

## Decisions

1. **Orchestrator as a single tokio task (actor)** that owns all job state. Commands (`Delegate`, `Cancel`, `Status`, `Quit`) arrive on an mpsc channel from the talker and from the panel. Worker events arrive on another channel. Because there are no shared locks, the one-job rule is just a field. It reports job updates to the UI through a new `UiSink` method and sends milestone messages to the talker.
2. **`trait Worker`** has `prepare()`, `start(task, events_tx)`, `cancel()` and `name()`. `prepare()` lets Claude pre-spawn. Codex and helium can make it a no-op in M3.
3. **Warm Claude process.** The command is:

   `claude -p --input-format stream-json --output-format stream-json --verbose --model sonnet --tools "" --allowedTools mcp__deskdive "PowerShell(Start-Process:*)" --permission-mode dontAsk --mcp-config <work>/mcp.json --strict-mcp-config --append-system-prompt <rules>`

   - It runs with cwd `app_data_dir()/work`. On macOS the tool is `Bash(open:*)`.
   - `--tools ""` removes the built-in file and shell tools. The single allowed launcher pattern needs the PowerShell tool, so if `--tools ""` also hides PowerShell, use `--tools PowerShell` (macOS: `Bash`), keep the pattern-restricted `--allowedTools` and `dontAsk`, so everything else is denied. Verify which form works in task 2.1.
   - The process is spawned at startup and after every job, and waits on stdin. Readiness is the `system/init` event, which shows that the MCP servers connected.
   - A job writes one `{"type":"user","message":{"role":"user","content":[{"type":"text","text":<task>}]}}` line.
   - The job ends at the `result` event. Then the process is closed and a new one pre-spawned. This keeps context from bleeding between jobs.
4. **Stream to steps.** Each `assistant` content block is mapped:
   - `tool_use mcp__deskdive__desktop_observe` → "Смотрю на экран";
   - `desktop_act` → "Действую: <action from input>";
   - `session_resume` → "Возобновляю сессию";
   - a PowerShell `Start-Process X` → "Запускаю X";
   - a short assistant `text` → the step text itself, truncated to 80 characters.

   A tool result containing `reviewing` or a confirm-card marker sets `waiting_confirm`. The final `result.result` becomes the job result. `is_error` or a non-success subtype means `failed`. This is a pure mapping function with fixture tests from a recorded stream.
5. **Process-tree kill.**
   - **Windows:** every worker process is put into a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Cancel calls `TerminateJobObject`. If Manox itself dies, the OS closes the handle and the tree dies. Alternative considered: `taskkill /T /F` (ARCHITECTURE §4), which misses descendants re-parented after their parent died. It stays as the fallback only if assigning the Job Object fails.
   - **macOS:** spawn with `process_group(0)`, then `kill(-pgid, SIGTERM)`, and `SIGKILL` after 1.5 s.

   This lives in `platform/`.
6. **Talker integration.**
   - The tool declarations are added to the `setup`.
   - On a `toolCall`, the core answers with a `toolResponse` at once: `{status: started, job}` for `delegate_task`; the status snapshot for `task_status`; `{status: cancelled|no_job}` for `cancel_task`.
   - Milestones are sent as `clientContent` user turns with text `[WORKER #n] <state>: <text>` and `turnComplete: true`. If the talker is speaking, they are queued until its `turnComplete`, so the answer is not cut.
   - The system instruction explains the tools, the stop words, "never claim done early" and milestone-only voicing.
7. **Consent and settings.** A `worker_consent: bool` field is added to settings. The disclosure is shown in the panel the same way as the M1 consent.
8. **Timeout** uses `tokio::time::timeout` around the job, with the cancel path on expiry.

## Risks / Trade-offs

- [The talker responds to injected `[WORKER]` turns with long speech] → The system instruction says to answer milestones in one sentence. Tune during the verification tasks.
- [A pre-spawned Claude process costs RAM (node, around 150 MB) all the time] → This is accepted for the 4 s target, and it is outside the idle budget (PRD §6), which covers the Manox process only. Document it in LOG. A later setting can turn warm mode off.
- [`dontAsk` or the allowed-tools syntax may differ between Claude Code versions] → Task 2.1 verifies the exact flags against the installed 2.1 CLI. If they differ, record the working form in ARCHITECTURE §5.
- [DeskDive foreground lock #161] → Launch apps through `Start-Process` (the prompt rules), as the prototype did.

## Open Questions

- Whether a confirm-card marker is reliably visible in DeskDive 0.4.1 tool results. If it is not, `waiting_confirm` is set only when the worker's text says so. The behaviour in the spec stays the same.
