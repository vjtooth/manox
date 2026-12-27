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
- No pointer, no keyboard shortcuts, no clicks by position.

## Decisions

1. **Orchestrator (`jobs.rs`)**: a mutex-guarded job list plus one tokio task per job. Cancel, replace and timeout all drop the worker's future, which kills its process tree. An async "desktop" lock is held while a tree exists, so a new job starts only after the old tree is dead. (Planned as an actor; dropping futures needs less code.) Every change goes as a message to the voice actor, which passes the whole job to the panel (`UiSink::job`), the job line to the capsule (`PhaseInfo::job`) and milestones to the talker. One path keeps the updates in order.
2. **`trait Worker`** has one method, `run(task, progress) -> Future<Result<summary, reason>>`. `prepare()` and `cancel()` are not needed: there is no warm process, and cancel is drop.
3. **One process per job, not a warm one.** Probed on 2026-12-22, still with DeskDive, with Claude Code 2.1.356 (the prototype had measured 5-8 s of startup):
   - Start to first DeskDive call: cold 1.4-1.8 s (5 runs), warm 0.8-1.2 s (3 runs). Both are under the 4 s target.
   - DeskDive 0.4.1 allows one acting process (`runtime.lock`). A warm worker would hold it all the time: DeskDive would be blocked in other programs and `--diagnose` would fail.
   - A warm process also costs about 150 MB.

   The command, run in `<app data>/work`:

   `claude -p --verbose --model sonnet --input-format stream-json --output-format stream-json --tools "" --allowedTools mcp__manox --permission-mode dontAsk --mcp-config mcp.json --strict-mcp-config --setting-sources "" --disable-slash-commands --no-session-persistence --append-system-prompt <rules>`

   - `system/init` arrives only after the first input line, so it cannot signal readiness. It is used to detect hands that failed to start.
   - PowerShell with the pattern `PowerShell(Start-Process:*)` was rejected: Claude Code also runs read-only commands (`Get-Content`, `Get-Date`) without a matching rule, so the worker could read files. `open_app` (`launcher.rs`) replaces it and works the same on macOS.
4. **Stream to steps.** Each `assistant` content block is mapped:
   - `look`, `windows`, `picture` → "Смотрю на экран";
   - `press`, `write`, `key`, `scroll` → their own short lines;
   - `open_app X` → "Запускаю X";
   - typed text is never repeated in a step;
   - a short assistant `text` → the step text itself, truncated to 80 characters.

   Questions do not come from the stream (decision 11).
5. **Process-tree kill.**
   - **Windows:** every worker process is started suspended, put into a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, then resumed. `open_app` starts apps with `CREATE_BREAKAWAY_FROM_JOB`, so they survive the job. That needs `JOB_OBJECT_LIMIT_BREAKAWAY_OK`, which Windows grants to the whole job, not to one process. Accepted: only claude and Manox run in the job, and the worker has no shell. Cancel calls `TerminateJobObject`. If Manox itself dies, the OS closes the handle and the tree dies. Alternative considered: `taskkill /T /F` (ARCHITECTURE §4), which misses descendants re-parented after their parent died.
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
11. **Own hands instead of DeskDive** (2026-12-27, the owner's decision). DeskDive 0.4.1 showed its own window and card, paused when the hand reached for the card, and could not be resumed over MCP, so an approved action still ended the job. Considered:
   - Freefall as a product: needs its own Python brain. Its Windows client is Rust under MIT, so parts of it are adapted.
   - Dive Makeup: its own approval window again, seven processes, and another toolchain.
   - `agent-desktop`: a separate program to install, without keys in the background.

   The hands run as `--mcp-hands` in the job's process tree, not in the core: a hanging app cannot block Manox, and a cancel stops them at once. They ask the core over a loopback connection, because their stdio belongs to Claude Code. The permission is decided from the live control by a list of words and places, and asks when in doubt. A spoken yes is not accepted: the microphone cannot tell the user from a video.

## Risks / Trade-offs

- [The talker responds to injected `[WORKER]` turns with long speech] → The system instruction says to answer milestones in one sentence. Tune during the verification tasks.
- [`dontAsk` or the allowed-tools syntax may differ between Claude Code versions] → Task 2.1 verifies the exact flags against the installed 2.1 CLI. If they differ, record the working form in ARCHITECTURE §5.
- [The list of risky words is not complete, and a page can name a button as it likes] → Unnamed controls, Enter, the desktop shell and every button on a checkout, payment or security page ask in any case. The user sees every step and can stop the job.
- [One yes for a site covers its ordinary presses, typing and addresses until the job ends] → This risk grew on 2026-12-27, by the decision of the owner: one task asked at nearly every step, and a user who is asked all the time stops reading. On an allowed site the worker can now change a basket, a filter, a switch or a saved entry without a question of its own. Kept every time: consequences by name, the bare yes of a dialog, accounts, access and payments, and sensitive addresses. An unknown dialog button asks once per button and site; the yes also counts for a button of the same name in another dialog there.
- [A checkout is known only by words] → Not noticed: a checkout in another language (French, Spanish, Italian, Polish), a one-page checkout whose address does not tell it, if the name of the button does not either, and a link with an unknown name at the checkout. Accepted for v1.
- [Names and addresses are judged by lists of words, and such lists are never complete] → A class of risk, accepted for v1 on 2026-12-27: on a site the user has allowed, a page or a worker that is tricked by a page can find a name or an address that the lists do not know. Another site still asks. New ways around the lists are rated, not patched one by one. What must not pass without a question: buying, paying, deleting, giving access or carrying text away through an ordinary button or link that is not disguised on purpose.
- [A question about a payment does not show the sum] → Accepted for v1: it names the button and the site only.
- [An address on an allowed site can lead on to another site and carry text there, or do something at once] → It asks every time if a parameter names another host, also in `%` codes or without `https://`, or if a short part has a word such as delete, logout or send. So does a host in the path after a word such as redirect. Accepted: a host disguised on purpose, such as `evil.example%5C@www.amazon.de`, another site named in the path without such a word or by a code, an action or a file whose address does not tell it, and a link on the page, whose address the hands do not see.
- [Chromium takes the front for 60 to 120 ms on some actions] → The previous window gets it back. Keys typed in that moment can go astray.
- [An outer job object forbids breakaway, for example in some terminals] → The app starts inside the tree and closes with the job. This does not affect Manox started normally.
- [The worker can open any web page, with data in the address] → The first address on every site asks, except a bare domain of at most 30 characters and plain searches at known engines. Accepted: a domain name can still carry a word or two, and the search engine sees the search.
- [Text can leave through a page: a field is readable for the page at once, before anything is sent] → The first text on each site asks. Accepted: after the yes everything typed on that site during the job is covered, also text from other windows. The same yes now also comes from a press or an address, so it can be given before any typing; the question names all three. A frame of another site asks separately. Which link is pressed can also carry a little information.
- [A page can react to a key or move the focus after the last check] → The focus is checked right before the key is sent. Accepted: the moment in between; a page can press its own buttons without us anyway.
- [An app with its own command line that names it neither terminal nor console] → Accepted: Enter and line breaks ask there, but typing does not.
- [Another program of the same user connects to the question port and blocks it] → Accepted: every answer is then a no.
- [A minimized window that was read stays open] → Accepted: minimizing it after every look would flicker.
- [In always-listening mode any speech the microphone hears lifts the task block of decision 10, for example a video on a page the worker opened] → Accepted. The microphone cannot tell who speaks. Push-to-talk, the default, needs a key press.

## Open Questions

- How well the hands work in apps other than Notepad and Edge.
