# Tasks: M2 — hands

Requires `m1-voice` and `ui-rune` to be archived. Build and verify on Windows. Use `agent-desktop` for the UI checks, and `Get-CimInstance Win32_Process` for process-tree checks.

## 1. Process control

- [x] 1.1 Implement the Windows Job Object spawn plus kill in `platform/windows.rs`, and the macOS process-group variant in `platform/macos.rs` (compiles only). Test: a grandchild whose parent already exited is gone within 2 s of the kill. Verify that `cargo test process_tree` passes.

## 2. Claude Code worker

- [x] 2.1 Probe the exact CLI flags on the installed Claude Code 2.1. Run the worker command from design decision 3 by hand with a one-line task, and confirm all of these. Record the working command in ARCHITECTURE §5.
  - `system/init` lists only our MCP tools;
  - `Read` and `Write` are unavailable;
  - nothing prompts.

  Done 2026-12-22: see design decision 3. No warm process, and `open_app` instead of PowerShell.
- [ ] 2.2 Implement `workers/claude.rs`: generate `mcp.json` and the work dir, start one process per job, write the task line, read events until the result. Show "Claude Code не найден" when the CLI is missing. Verify with a test that uses a fake `claude` script emitting a recorded stream.

  Built, and used in every live job, for example the 10 self-test runs of 8.5. Open: the test with a fake `claude` script was not written. The tests cover the missing CLI, the arguments and single messages of the stream.
- [x] 2.3 Implement the stream-to-steps mapping (design decision 4) as a pure function, with messages in the form of a real run (look, write, open_app, result success and error). Verify that `cargo test claude_stream` passes.

## 3. Orchestrator

- [x] 3.1 Implement the orchestrator: the `Worker` trait, states, step log, results, one-job rule (cancel before start), 600 s timeout, crash means failed, cancel on quit. Unit test it with a fake worker: replace, cancel, timeout (short timeout in test), crash, then the next job runs. Verify that `cargo test jobs` passes.
- [x] 3.2 Add `UiSink::job` for job updates and give the panel the `Jobs` handle for "Отменить". Stop the running job on quit. Add the worker consent flag and its dialog (`Prompt::WorkerConsent`), with a scene. Verify that `cargo test voice_first_task` passes: the first delegation asks for consent, no job exists before it is accepted, and declining drops the task.
- [x] 3.3 Add `manox --selftest worker [--json]`. Verify on this machine:
  - Notepad shows "hello";
  - the result is `ok`;
  - `first_action_ms` is at most 4000;
  - Notepad stays open after the job.

## 4. Talker integration

- [x] 4.1 Add the tool declarations, the immediate `toolResponse`, and the milestone injection queued until the talker's `turnComplete`. Update the system instruction (tools, stop words, milestones only, never claim done early). Unit test the tool-call routing and the milestone queueing with fixtures. Verify that `cargo test talker_tools` passes.
- [ ] 4.2 Verify by voice, manually or with TTS (M1 design decision 11):
  - "Открой Блокнот и напиши hello": a one-phrase confirmation, then the result is voiced after the job is done;
  - "стоп" mid-job: `cancelled`;
  - a new instruction mid-job replaces it;
  - "что ты делаешь?": the current step.

  Checked 2026-12-26, still with DeskDive and with TTS instead of a voice through the air: the first two. Open: the replacement and the question.

## 5. UI

- [x] 5.1 Add the capsule job line in Rune (ring, `#n`, step) and the waiting-for-confirm state in amber, with accessible names. Add a scene for each: starting, running, reduced motion, confirm, with a caption, with an error. Verify that `cargo test ui_` passes and the rendered images look right.
- [x] 5.2 Add the Jobs tab in Rune (rows, expandable steps, "Отменить" on the active job). Add a scene for every job state. Verify that `cargo test ui_` passes and the rendered images look right.
- [ ] 5.3 Check the live UI with `agent-desktop`:
  - the first delegation shows the worker consent, and the job does not start before "Согласен";
  - during a job the capsule name contains "задача #" and the step;
  - start a long task ("открой Блокнот и напиши сто строк") and press "Отменить": the row shows "Отменена", and no `claude`, `node` or `manox --mcp-hands` process from the job remains;
  - pick "Выход" during a job: no process from the job remains;
  - move the mouse and type during a job: the job goes on.

  Checked 2026-12-26, still with DeskDive: all but the last one.
- [x] 5.4 Add the withdrawal of the worker consent to Settings, with scenes for both states. Verify that `cargo test voice_late_worker_consent` passes: withdrawing stops the job, and the next task asks again.
- [x] 5.5 Hide the capsule while there is no voice phase and no job. Verify with `cargo test capsule_` and `cargo test ui_`.
- [x] 5.6 Tap to talk: a short press keeps listening until silence. Verify with `cargo test voice_tap`.
- [ ] 5.7 Check 5.5 and 5.6 by hand: no capsule after start; a tap and a hold both get an answer; the tapped turn ends by itself.

  Partly seen 2026-12-26 in the first run by the owner: a tap started a turn, and the capsule appeared and hid. Open: no capsule after start, a hold, and the end of a tapped turn.
- [x] 5.8 New mark for the exe and the tray, with a look per state. Verify with `cargo test tray_` and by looking at the images.
- [ ] 5.9 Check the tray icon by hand in every state, and measure the CPU while it moves.

## 6. Diagnostics and docs

- [x] 6.1 Add the `claude` check to `--diagnose` (ok with version, fail or warn by selection). Verify that `manox --diagnose --json` shows `claude` `ok` on this machine.
- [x] 6.2 Update ARCHITECTURE §4–5 (Job Object, process lifecycle, exact flags, event mapping) and resolve the ROADMAP open question on progress voicing (milestones only). Add a LOG entry with the first-action times. Verify that the docs match the code.

## 7. Integration check

- [x] 7.1 Run `manox --selftest worker` 10 times. Verify a success rate of at least 9/10 (PRD §6), and record it in LOG. Done with DeskDive; see 8.5.
- [x] 7.2 Run a crash-safety check: start a long job, kill `manox.exe` from Task Manager, and verify that no process from the job survives (the Job Object closes them).

## 8. Own hands instead of DeskDive

- [x] 8.1 `hands.rs` and `platform/windows/hands.rs`: tools, private windows, background work. Verify with `cargo test hands_` and by hand on Notepad and a page in Edge behind another window.
- [x] 8.2 The question: rules, `workers/ask.rs`, `Jobs::answer`, capsule and Jobs tab, with scenes. Verify with `cargo test hands_ask`, `ask_`, `jobs_`, `ui_`, and with the real Claude Code for a yes and a no.
- [x] 8.3 Remove DeskDive from the code, the texts, `--diagnose` and CI.
- [x] 8.4 Check by hand: a voice task with a question, "Разрешить" and "Нет" in the real capsule, typing in another window meanwhile. Done by the owner 2026-12-27 on the build of main `5ffd05a`, with a spoken task over Ctrl+Alt+Space, and also without an answer for 60 s: all passed.
- [x] 8.5 Run `manox --selftest worker` 10 times with the new hands: at least 9 pass. Done 2026-12-27 on the code of `0d93f7f`: 10 of 10.
- [x] 8.6 Close the findings of the security and correctness reviews of PR 4. Verify with `cargo test hands_`, `jobs_`, `ui_`, and live on a test page in Edge, a harmless download, the terminal of VS Code, and a late answer with the real Claude Code.
- [x] 8.7 Fewer questions: Manox asks only before what is hard to undo. Verify with `cargo test hands_`, which counts the questions of real tasks in three languages. The first version, one yes per site (PR 9), did not help the owner, because every spoken task is a new job.
- [ ] 8.8 A live run of the new rule by the owner: basket, mail, order up to the last button, Notepad. In Explorer: folders and documents open without a question, a program and a shortcut ask, also with "Open" and with hidden endings.

  Open. The owner started the build of `aecfd2f` and on 2026-12-28 had PR 12 merged, but gave no separate result for the three checks asked for (a folder, an installer, the basket). The last commit of the PR, `e062b59`, is newer than that build.

## Workflow follow-up

- Archived on 2026-12-28 with 2.2, 4.2, 5.3, 5.7, 5.9 and 8.8 open. They stand in the risks of the design and in ROADMAP.

- Archive `m2-hands` before starting `m3-worker-choice`.
