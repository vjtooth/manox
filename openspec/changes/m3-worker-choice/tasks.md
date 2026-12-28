# Tasks: M3 — worker choice

Requires the merged code of `m2-hands`; its change is archived, so this one can be archived after it is done. Each group is its own pull request. Build and verify on Windows. Tests must not need a key, a CLI or the desktop; the runs that do are named. Each group updates the parts of ARCHITECTURE it changes.

## 1. Common ground

- [x] 1.1 Compare design "Context" with the merged code of `m2-hands` and correct this change where names or behaviour differ. Verify that `openspec validate m3-worker-choice --strict` passes.
- [x] 1.2 Move the rules, the step texts by tool name, `clip` and the work directory from `workers/claude.rs` to `workers/mod.rs`. Make the failure texts that name Claude Code fit each worker. Verify that `cargo test claude_` passes unchanged in meaning.
- [x] 1.3 Start apps from the core (design decision 1): a second message kind in `workers/ask.rs`, `launcher::allowed` checked again in the core, and no breakaway in `platform/windows.rs`. Test: a wrong token starts nothing; a refused target starts nothing; a process started this way survives the drop of the process tree. A program planted in a directory that others can write to is not started. Verify with `cargo test ask_`, `process_tree` and `launch_`.
- [x] 1.4 Add the settings `worker`, `helium_model` and `worker_consents`, and the setter for the worker in `Jobs`. Test: an old `settings.json` loads without the damage warning and without a consent; a switch during a job leaves that job on its worker. Verify with `cargo test settings_` and `cargo test jobs_`.
- [x] 1.5 Run `manox --selftest worker` with the real Claude Code: it passes, and Notepad stays open after the job. It needs the desktop of the owner, so only with their agreement.

## 2. Codex worker: built, tried, removed

- [x] 2.1 Repeat the probe of design "Context" with the installed Codex and the real hands on a test window: the tool list, a picture, a missing server. Save the event stream as a fixture without personal data. Verify that the command of decision 2 starts without a config error.
- [x] 2.2 Implement `workers/codex.rs`: command, events to steps, result, failures, and the end of the job on an unexpected tool. Test on the fixture and with a fake `codex.cmd`: all arguments arrive, also with an apostrophe in the path of the executable; a warning item does not end the job; a `command_execution` item and an unknown item type do; "Not logged in" on stderr gives its reason. Verify that `cargo test codex_` passes.
- [x] 2.3 Check by hand with the real Codex:
  - a task with a "Delete" button in a test page, answered with yes after 50 s, with no, and not at all;
  - a cancel in the middle, and a normal end: no `codex`, `node` or `manox --mcp-hands` process of the job remains, and the opened app stays.
- [x] 2.4 Run `manox --selftest worker --worker codex --json` and record `first_action_ms` and `total_ms` in LOG.
- [x] 2.5 Close the way around the question before Codex runs (design decision 1): the core answers only the hands' own process and asks about an address itself, for every worker. Test: the process of a worker, with everything in its environment, opens no address and asks nothing; an address opens only after its own yes; after a no nothing opens. A start without a result in time has its own text for the worker. Verify with `cargo test ask_` and `hands_`.

### Codex goes

One pull request, together with 5.1. Start on a letter of the coordinator, after `open-app-wait` is merged. Tasks 2.1 to 2.5 stay ticked as history and refer to the design of that time (`15ee642`); 2.5 remains in the code.

- [x] 2.6 Remove `src/workers/codex.rs`, `tests/fixtures/codex-0.180.0.jsonl`, `WORKER_CODEX_LOGIN`, `WORKER_CODEX_FOREIGN` and `worker_no_json`, and the option `--worker` of the self-test with its usage texts. Verify that `git grep -i codex -- src tests` finds only the test of 2.7, and that `cargo test claude_`, `ask_`, `hands_` and `worker_` pass without a change in their meaning.
- [x] 2.7 Remove `WorkerKind`, `worker` and `helium_model` from the settings, and make `worker_consents` a list of strings (design decision 3). Test: a file with `"worker": "codex"` and `"worker_consents": ["claude", "codex"]` loads without the damage warning, keeps hotkey, voice and the consent for Claude Code, and has no `worker` after a save; with `["codex"]` alone the first task asks. Verify with `cargo test settings_` and `cargo test voice_`.
- [x] 2.8 Remove what one worker makes unnecessary (design decision 4): `Jobs::set_worker` with its test, and the name parameter of the failure texts. Leave everything that the table marks as staying. Verify that `git diff --stat` shows no change in `src/hands.rs`, `src/workers/ask.rs` and `src/platform/`, and that `cargo test jobs_` passes.
- [ ] 2.9 Run the full local CI once on the finished commit. With the agreement of the owner, run `manox-cli --selftest worker --json` three times and record the times in LOG. They are the first live runs of Claude Code on the merged M3.
- [x] 2.10 From the reviews of PR 17: the self-test refuses unknown arguments with its usage and exit code 2, a cancel through `claude.cmd` kills its child process, and the delta for `diagnostics` matches the code. Verify with `cargo test selftest_` and `cargo test claude_`.

Groups 3 and 4 (helium, and the choice between workers) are postponed by the owner on 2026-12-28 and left this plan; see design decision 5.

## 5. Integration and docs

- [x] 5.1 In the pull request of 2.6: take Codex as a worker out of README, `AGENTS.md` (first paragraph), PRD (§2, §3, goal 4, §7), ARCHITECTURE (diagram, module list, §4), DESIGN §3 and ROADMAP (M3, the question on Codex streaming), and out of the plans `m4-macos` and `m5-polish`. helium goes from there too, except for the line "postponed" in ROADMAP. `AGENTS.md` keeps Codex as a coding agent. Add a LOG entry; older entries stay. Verify that `git grep -i codex` finds only LOG, archived changes, this change, coding agents and the test of 2.7.
- [ ] 5.2 Run the self-test 10 times with Claude Code and one task by voice with a cancel in the middle, with the agreement of the owner. The target of PRD §6 is 9 of 10. Verify that no process of a job remains, and record the rate in LOG, also when it misses the target.

## 6. Job log

A small pull request of its own, after 2.6 and before the next try by the owner.

- [ ] 6.1 Write `<app data>/jobs.log` (design decision 6): `src/job_log.rs`, called from `jobs.rs`, with the tool name, end and error from `claude.rs`. Test: a job whose task, target, typed text, result, question and error text all hold a marker word leaves no marker in the file; an unknown tool is `other`; every way to end has its reason; the file changes over at 256 KB and only one old file stays; a path that cannot be written does not stop the job. Verify with `cargo test job_log_`.
- [ ] 6.2 With the agreement of the owner, run one real job with a successful action and one that the hands refuse without a question (`open_app` with `C:\x.exe`). Verify that the log has the tools, times and one error, and nothing of the screen. Name the file in ARCHITECTURE and PRD §7, and add a LOG entry.

## Workflow follow-up

- Archive `m3-worker-choice` after groups 2, 5 and 6, and before starting `m4-macos`.
