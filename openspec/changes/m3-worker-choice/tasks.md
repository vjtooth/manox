# Tasks: M3 — worker choice

Requires the merged code of `m2-hands`; its change is archived after PR 9, and this one only after that. Each group is its own pull request. Build and verify on Windows. Tests must not need a key, a CLI or the desktop; the runs that do are named. Each group updates the parts of ARCHITECTURE it changes.

## 1. Common ground

- [x] 1.1 Compare design "Context" with the merged code of `m2-hands` and correct this change where names or behaviour differ. Verify that `openspec validate m3-worker-choice --strict` passes.
- [x] 1.2 Move the rules, the step texts by tool name, `clip` and the work directory from `workers/claude.rs` to `workers/mod.rs`. Make the failure texts that name Claude Code fit each worker. Verify that `cargo test claude_` passes unchanged in meaning.
- [x] 1.3 Start apps from the core (design decision 1): a second message kind in `workers/ask.rs`, `launcher::allowed` checked again in the core, and no breakaway in `platform/windows.rs`. Test: a wrong token starts nothing; a refused target starts nothing; a process started this way survives the drop of the process tree. A program planted in a directory that others can write to is not started. Verify with `cargo test ask_`, `process_tree` and `launch_`.
- [x] 1.4 Add the settings `worker`, `helium_model` and `worker_consents`, and the setter for the worker in `Jobs`. Test: an old `settings.json` loads without the damage warning and without a consent; a switch during a job leaves that job on its worker. Verify with `cargo test settings_` and `cargo test jobs_`.
- [ ] 1.5 Run `manox --selftest worker` with the real Claude Code: it passes, and Notepad stays open after the job. It needs the desktop of the owner, so only with their agreement.

## 2. Codex worker

- [ ] 2.1 Repeat the probe of design "Context" with the installed Codex and the real hands on a test window: the tool list, a picture, a missing server. Save the event stream as a fixture without personal data. Verify that the command of decision 2 starts without a config error. (Done on 2026-12-27 with a stand-in for the hands, all but the real hands on a test window, which needs the desktop of the owner.)
- [x] 2.2 Implement `workers/codex.rs`: command, events to steps, result, failures, and the end of the job on an unexpected tool. Test on the fixture and with a fake `codex.cmd`: all arguments arrive, also with an apostrophe in the path of the executable; a warning item does not end the job; a `command_execution` item and an unknown item type do; "Not logged in" on stderr gives its reason. Verify that `cargo test codex_` passes.
- [ ] 2.3 Check by hand with the real Codex:
  - a task with a "Delete" button in a test page, answered with yes after 50 s, with no, and not at all;
  - a cancel in the middle, and a normal end: no `codex`, `node` or `manox --mcp-hands` process of the job remains, and the opened app stays.
- [ ] 2.4 Run `manox --selftest worker --worker codex --json` and record `first_action_ms` and `total_ms` in LOG.
- [x] 2.5 Close the way around the question before Codex runs (design decision 1): the core answers only the hands' own process and asks about an address itself, for every worker. Test: the process of a worker, with everything in its environment, opens no address and asks nothing; an address opens only after its own yes; after a no nothing opens. A start without a result in time has its own text for the worker. Verify with `cargo test ask_` and `hands_`.

## 3. helium worker

- [ ] 3.1 Add `reqwest` (design decision 6). Verify that a debug and a release build connect to `https://openrouter.ai/api/v1/models` without a rustls provider panic, that the talker still connects, and record the size of the release exe before and after.
- [ ] 3.2 Add the client for the hands: `initialize`, `tools/list`, `tools/call`, and an error when the process ends. Verify with a test against `--mcp-hands` that lists its tools without touching a window.
- [ ] 3.3 Implement `workers/helium.rs` (design decisions 5 to 7). Test with a local mock server and fake hands: a round trip with two tool calls in one answer; a picture; invalid arguments; the cap; 429 twice; 402 without a repeat; an error inside HTTP 200; an empty answer; a cancel during a request; the key only in the header; `data_collection` is `deny`. Verify that `cargo test helium_` passes.
- [ ] 3.4 Run `manox --selftest worker --worker helium --json` with a real key, and one task with a question. Record times, tokens and cost in LOG. If the default model has no provider that denies collection, stop and ask the owner.

## 4. Settings, consent, diagnostics

- [ ] 4.1 Let the voice actor set the worker of `Jobs` from the settings, in the same step as the consent per worker (design decision 8): texts that name the receiver, the drop of a waiting task on a switch, and the withdrawal for all. Verify with `cargo test voice_`: the first task after a switch asks, and a consent for Claude Code does not cover helium.
- [ ] 4.2 Add readiness (design decision 10), the worker picker with its status lines and the model field to the Settings tab. Add scenes: each worker selected, checking, not found, not signed in, no key, and the disclosure for Codex and for helium. Verify that `cargo test ui_` passes and the rendered images look right.
- [ ] 4.3 Add the `codex` check, judge `claude`, `codex` and `openrouter_key` by the selected worker, and add `--worker helium` (`claude` and `codex` came with group 2). Verify that `manox-cli --diagnose --json` reports `codex` `ok` on this machine, and exits with 1 when helium is selected without a key.
- [ ] 4.4 Check the live panel with `agent-desktop`: the three options with their status; a switch to helium during a Claude Code job leaves that job running, and the next task asks for the new consent.

## 5. Integration and docs

- [ ] 5.1 Run the self-test 10 times for each worker and one task by voice with a cancel in the middle. The target of PRD §6 is 9 of 10. Verify that no process of a job remains, and record the rates in LOG, also when a worker misses the target.
- [ ] 5.2 Update PRD §7, DESIGN §3 and ROADMAP (the question on Codex streaming: one process per job, `app-server` left out), and check ARCHITECTURE against the code. Add a LOG entry. Verify that no doc still says that window contents go to Anthropic only.

## Workflow follow-up

- Archive `m3-worker-choice` before starting `m4-macos`.
