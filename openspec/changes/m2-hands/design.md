# Design: M2 — hands

## Context

The prototype showed that a Claude Code worker with DeskDive MCP works, but it was slow cold: Notepad launched in 13 s, and `claude -p` startup alone takes 5–8 s (ARCHITECTURE §5, LOG). M1 provides the talker session, events and settings. Claude Code 2.1 supports `--input-format stream-json`, `--output-format stream-json`, `--tools`, `--allowedTools`, `--mcp-config`, `--strict-mcp-config`, `--permission-mode dontAsk` and `--append-system-prompt`.

## Goals / Non-Goals

**Goals:**
- A cancel that always wins: no orphaned processes, even if Manox crashes.
- A first action at most 4 s after delegation.
- A `Worker` trait shape that M3 adds Codex and helium to without changing the orchestrator.

**Non-Goals:**
- No worker picker. Claude Code is the only worker until M3.
- No fast path `open_app`. That comes in M5.
- No approving DeskDive confirm cards over MCP. It is not possible (PRD §7).

## Decisions

1. **Orchestrator (`jobs.rs`)**: a mutex-guarded job list plus one tokio task per job. Cancel, replace and timeout all drop the worker's future, which kills its process tree. An async "desktop" lock is held while a tree exists, so a new job starts only after the old tree is dead. (Planned as an actor; dropping futures needs less code.) Every change goes as a message to the voice actor, which passes the whole job to the panel (`UiSink::job`), the job line to the capsule (`PhaseInfo::job`) and milestones to the talker. One path keeps the updates in order.
2. **`trait Worker`** has one method, `run(task, progress) -> Future<Result<summary, reason>>`. `prepare()` and `cancel()` are not needed: there is no warm process, and cancel is drop.
3. **One process per job, not a warm one.** Probed on 2026-12-22 with Claude Code 2.1.356 (the prototype had measured 5-8 s of startup):
   - Start to first DeskDive call: cold 1.4-1.8 s (5 runs), warm 0.8-1.2 s (3 runs). Both are under the 4 s target.
   - DeskDive 0.4.1 allows one acting process (`runtime.lock`). A warm worker would hold it all the time: DeskDive would be blocked in other programs and `--diagnose` would fail.
   - A warm process also costs about 150 MB.

   The command, run in `<app data>/work`:

   `claude -p --verbose --model sonnet --input-format stream-json --output-format stream-json --tools "" --allowedTools mcp__deskdive mcp__manox --permission-mode dontAsk --mcp-config mcp.json --strict-mcp-config --setting-sources "" --disable-slash-commands --no-session-persistence --append-system-prompt <rules>`

   - `system/init` arrives only after the first input line, so it cannot signal readiness. It is used to detect a DeskDive server that failed to start.
   - PowerShell with the pattern `PowerShell(Start-Process:*)` was rejected: Claude Code also runs read-only commands (`Get-Content`, `Get-Date`) without a matching rule, so the worker could read files. `open_app` (`launcher.rs`, `--mcp-launcher`) replaces it and works the same on macOS.
4. **Stream to steps.** Each `assistant` content block is mapped:
   - `tool_use mcp__deskdive__desktop_observe` → "Смотрю на экран";
   - `desktop_act` → "Действую: <action from input>";
   - `open_app X` → "Запускаю X";
   - typed text is never repeated in a step;
   - a short assistant `text` → the step text itself, truncated to 80 characters.

   A tool result that reports `reviewing` sets `waiting_confirm`. Only `desktop_act`, `open_app` or a result that no longer reports it ends the wait; looking at the screen does not. A result that reports `paused`, `terminated` or `editing` ends the job (decision 11). When a card was open at that moment, or the worker finishes with an open card, the reason is that DeskDive did not go on after the card: it closes an unanswered card after 10 s and pauses. `paused` and `editing` do not end the job within 12 s after a card was last reported, because approving it takes a hand on the mouse. A declined card looks the same over MCP, so until DeskDive is `ready` nothing may start: `open_app` refuses while `work/hold` exists, and a timer ends the job. Only an explicit `ready` lifts this. Accepted: an `open_app` sent in the same message as the action that opens the card can still run. It needs no approval of its own, and it was decided before the card. The final `result.result` becomes the job result. `is_error` or a non-success subtype means `failed`. This is a pure mapping function with fixture tests from a recorded stream.
5. **Process-tree kill.**
   - **Windows:** every worker process is started suspended, put into a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, then resumed. `open_app` starts apps with `CREATE_BREAKAWAY_FROM_JOB`, so they survive the job. That needs `JOB_OBJECT_LIMIT_BREAKAWAY_OK`, which Windows grants to the whole job, not to one process. Accepted: only claude, deskdive and Manox run in the job, and the worker has no shell. Cancel calls `TerminateJobObject`. If Manox itself dies, the OS closes the handle and the tree dies. Alternative considered: `taskkill /T /F` (ARCHITECTURE §4), which misses descendants re-parented after their parent died.
   - **macOS:** spawn with `process_group(0)`, then `kill(-pgid, SIGTERM)`, and `SIGKILL` after 1.5 s. The leader is reaped while waiting; as a zombie it would keep the group alive for the whole 1.5 s.

   This lives in `platform/`. The wait blocks, so each job runs on its own thread and not on the two runtime threads that also carry audio and the WebSocket.
6. **Talker integration.**
   - The tool declarations are added to the `setup`.
   - On a `toolCall`, the core answers with a `toolResponse` at once: `{status: started, job}` for `delegate_task`; the status snapshot for `task_status`; `{status: cancelled|no_job}` for `cancel_task`.
   - Milestones are sent as `clientContent` user turns with text `[WORKER #n] <state>: <text>` and `turnComplete: true`. If the talker is speaking, they are queued until its `turnComplete`, so the answer is not cut.
   - The system instruction explains the tools, the stop words, "never claim done early" and milestone-only voicing.
7. **Consent and settings.** A `worker_consent: bool` field is added to settings. The disclosure is `Prompt::WorkerConsent`, shown in the panel in the same dialog as the M1 consent. "Отмена" or Esc drops the waiting task and tells the talker. A task that has waited for 2 minutes no longer starts, because the user may have moved on. The panel keeps both disclosures when both are open. The consent is withdrawn in Settings, like the voice consent; that also stops the running job.
8. **Timeout** uses `tokio::time::timeout` around the job, with the cancel path on expiry.

9. **UI in Rune** (`src/ui/`, after `ui-rune`).
   - **Capsule:** the voice phase and the job are one text line each, so it is 320×44 or 320×68, and hidden without a line: an empty pill covered other windows and told the user nothing. The ring is the `Loader` of `rune-kit`, limited to 15 fps because the CPU draws the capsule; it stands still under reduced motion.
   - **Tap to talk:** a short press of the push-to-talk hotkey keeps listening until the user stops speaking (`Tap` in `voice.rs`, by microphone level); holding it works as before. Server voice detection is not used, because it is fixed per session in `setup` and holding needs it off.
   - **Jobs tab:** the panel state keeps the last 50 jobs, as it keeps the transcript, so the core needs no list call. The step log is a `Collapsible`. Elapsed seconds come from the panel's `poll` hook, which asks for a wake-up once a second only while the Jobs tab is selected and a job is active.
   - **"Отменить"** calls `Jobs::cancel_job(n)` on the runtime, not through the voice actor, so it works while the actor waits for an audio device.
   - **Quit:** Rune ends the process without returning from `run`, so `Jobs::stop` runs in Rune's `fast_exit` callback (3 s at most, windows already hidden).
   - Every job state has a headless scene.
10. **Worker text and task starts.** Worker text can carry instructions from the screen. After a report or a `task_status` answer the core refuses `delegate_task` until the user speaks. A hotkey press during that turn lifts the block only when the server has ended the turn with `turnComplete` (`interrupted` is not enough), because its tool calls can still arrive. A lost connection does not lift it: the report can be delivered after the reconnect.
11. **A pause ends the job.** DeskDive 0.4.1 pauses when the user touches the mouse or keyboard, stops on a double Esc, and can only be resumed by the user on the desktop. Its MCP tool `session_resume` only reads the state. It can also pause for a technical reason, and MCP does not tell the two apart. So the worker gets no rule about it: Manox ends the job as `failed`, and the talker is told. DeskDive ignores synthetic input, so only a hand can cause this pause. Not tested: a real press of the push-to-talk hotkey during a job is also a key press and may pause it. Holding the job was considered, but then a running worker would wait next to a user who has taken over.

## Risks / Trade-offs

- [The talker responds to injected `[WORKER]` turns with long speech] → The system instruction says to answer milestones in one sentence. Tune during the verification tasks.
- [`dontAsk` or the allowed-tools syntax may differ between Claude Code versions] → Task 2.1 verifies the exact flags against the installed 2.1 CLI. If they differ, record the working form in ARCHITECTURE §5.
- [DeskDive foreground lock #161] → Launch apps through `open_app` (ShellExecute).
- [An outer job object forbids breakaway, for example in some terminals] → The app starts inside the tree and closes with the job. This does not affect Manox started normally.
- [The worker can open any web page, with data in the address] → Accepted. It controls the browser and the keyboard anyway, so a filter in `open_app` would not stop it. The worker prompt treats screen text as data, and the user sees every step.
- [In always-listening mode any speech the microphone hears lifts the task block of decision 10, for example a video on a page the worker opened] → Accepted. The microphone cannot tell who speaks. Push-to-talk, the default, needs a key press.

## Open Questions

- Whether a confirm-card marker is reliably visible in DeskDive 0.4.1 tool results. If it is not, `waiting_confirm` is set only when the worker's text says so. The behaviour in the spec stays the same.
