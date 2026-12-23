# Tasks: M2 — hands

Requires `m1-voice` to be archived. Build and verify on Windows. Use `agent-desktop` for the UI checks, and `Get-CimInstance Win32_Process` for process-tree checks.

## 1. Process control

- [ ] 1.1 Implement the Windows Job Object spawn plus kill in `platform/windows.rs`, and the macOS process-group variant in `platform/macos.rs` (compiles only). Test: spawn `powershell -c "Start-Process notepad; Start-Sleep 60"`, kill it, and assert that the parent and Notepad are gone within 2 s. Verify that `cargo test process_tree` passes.

## 2. Claude Code worker

- [ ] 2.1 Probe the exact CLI flags on the installed Claude Code 2.1. Run the worker command from design decision 3 by hand with a one-line task, and confirm all of these. Record the working command in ARCHITECTURE §5.
  - `system/init` lists only the deskdive MCP tools;
  - `Read` and `Write` are unavailable;
  - `Start-Process` is allowed;
  - nothing prompts.
- [ ] 2.2 Implement `workers/claude.rs`: generate `mcp.json` and the work dir, pre-spawn, wait for `init`, write the task line, read events, and close and re-spawn after the result. Show "Claude Code не найден" when the CLI is missing. Verify with a test that uses a fake `claude` script emitting a recorded stream.
- [ ] 2.3 Implement the stream-to-steps mapping (design decision 4) as a pure function, with fixtures recorded from a real run (observe, act, resume, `Start-Process`, result success and error). Verify that `cargo test claude_stream` passes.

## 3. Orchestrator

- [ ] 3.1 Implement the orchestrator actor: the `Worker` trait, states, step log, results, one-job rule (cancel before start), 600 s timeout, crash means failed, cancel on quit. Unit test it with a fake worker: replace, cancel, timeout (short timeout in test), crash, then the next job runs. Verify that `cargo test orchestrator` passes.
- [ ] 3.2 Add the `UiSink` method for job updates, and `cancel` and `list` on the orchestrator handle for the panel. Add a scene for every new job state. Add the worker consent flag and its dialog. Verify with `agent-desktop`: the first delegation shows the consent, and the job does not start before "Согласен".
- [ ] 3.3 Add `manox --selftest worker [--json]`. Verify on this machine:
  - Notepad shows "hello";
  - the result is `ok`;
  - `first_action_ms` is at most 4000 with a warm process (record the cold time as well).

## 4. Talker integration

- [ ] 4.1 Add the tool declarations, the immediate `toolResponse`, and the milestone injection queued until the talker's `turnComplete`. Update the system instruction (tools, stop words, milestones only, never claim done early). Unit test the tool-call routing and the milestone queueing with fixtures. Verify that `cargo test talker_tools` passes.
- [ ] 4.2 Verify by voice, manually or with TTS (M1 design decision 11):
  - "Открой Блокнот и напиши hello": a one-phrase confirmation, then the result is voiced after the job is done;
  - "стоп" mid-job: `cancelled`;
  - a new instruction mid-job replaces it;
  - "что ты делаешь?": the current step.

## 5. UI

- [ ] 5.1 Add the capsule worker phase (ring, `#n`, step) and the waiting-for-confirm phase in amber, with accessible names. Verify with `agent-desktop snapshot` during `--selftest worker` running in the app (or a voice delegation): the capsule name contains "задача #" and the step.
- [ ] 5.2 Add the Jobs tab (rows, expandable steps, "Отменить"). Verify with `agent-desktop`: start a long task ("открой Блокнот и напиши сто строк"), press "Отменить", the row shows `cancelled`, and no `claude`, `node` or `deskdive` process from the job remains.

## 6. Diagnostics and docs

- [ ] 6.1 Add the `claude` check to `--diagnose` (ok with version, fail or warn by selection). Verify that `manox --diagnose --json` shows `claude` `ok` on this machine.
- [ ] 6.2 Update ARCHITECTURE §4–5 (Job Object, warm process lifecycle, exact flags, event mapping) and resolve the ROADMAP open question on progress voicing (milestones only). Add a LOG entry with the warm and cold first-action times and the RAM of the warm process. Verify that the docs match the code.

## 7. Integration check

- [ ] 7.1 Run `manox --selftest worker` 10 times. Verify a success rate of at least 9/10 (PRD §6), and record it in LOG. Count failures caused by DeskDive #161 separately.
- [ ] 7.2 Run a crash-safety check: start a long job, kill `manox.exe` from Task Manager, and verify that no `claude`, `node` or `deskdive` process from the job survives (the Job Object closes them).

## Workflow follow-up

- Archive `m2-hands` before starting `m3-worker-choice`.
