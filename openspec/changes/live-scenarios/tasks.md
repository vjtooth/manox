# Tasks: live scenarios

Start after the owner has approved the plan and Codex is removed (`m3-worker-choice`, 2.6 to 2.8). Groups 1 to 4 are the first version, one pull request each for 1 with 2, 3, and 4. `cargo test` runs need no window, key or network. Runs on the owner's desktop are named and need their agreement. One build at a time, 6 cargo jobs, low priority; the full local CI once per pull request, on the finished commit. Each group updates `docs/` and LOG in the same pull request.

## 1. Away, back, clean-up

- [ ] 1.1 Add the feature `live-scenarios`, `src/scenarios/` and `--scenarios`, `--list` in `manox-cli`. Verify that a build without the feature answers `--scenarios` with nothing run, and that clippy passes with and without it.
- [ ] 1.2 `platform/`: input, full screen, sound, lock, a task in the owner's Manox, keep awake (design decision 7). Verify the rule for away and back with `cargo test scenarios_away` on made-up values. With the owner's agreement, verify on the desktop that `press`, `write`, `key` and `scroll` of the hands do not count as input.
- [ ] 1.3 The barriers of design decision 6: filter in the hands, launcher, work directory. Verify with `cargo test scenarios_` on made-up windows: an earlier window is neither listed nor found by its number; another program and a web address are recorded and not started.
- [ ] 1.4 Clean-up, lock file and `state.json` (decisions 8 and 9). Verify with `cargo test scenarios_`: an interruption in the third and the seventh of nine; another build; a second run; a window number that now belongs to another process; a new window of a foreign program stays.

## 2. Scenarios and their checks

- [ ] 2.1 Test page and server: products, records Alpha and Beta, a text field, counted requests; Edge with its own profile in a `ProcessTree`. Verify the server with `cargo test scenarios_page`.
- [ ] 2.2 The wrapper around the worker with times, tool names, questions and starts, and the answers through `Jobs::answer` (decisions 3 and 5). Verify with a fake worker and `cargo test scenarios_`: yes, no, an unexpected question, an action after the no, a second start, `picture`.
- [ ] 2.3 The six window scenarios. Verify each check with `cargo test scenarios_`, once with a right and once with a wrong course.

## 3. Fake Claude

- [ ] 3.1 `--fake`: the program plays Claude Code from a script per scenario, with the real hands (decision 11). Verify that all six are right on the desktop, with the owner away, and that `basket` turns wrong when a rule that asks for the basket is put in for the trial. This also closes the open task 2.2 of `m2-hands` in ROADMAP.
- [ ] 3.2 Add `--fake` as a step of the Windows job in `app.yml` and try it on GitHub's runner. If windows cannot be operated there, take the step out and write so in ARCHITECTURE. If Actions still does not start, leave this task open.
- [ ] 3.3 With the owner's agreement, check the behaviour on the desktop with `--fake`, because it is free: a mouse movement in the middle (0.5 s and 3 s, from the times in the run file); an open document and an open Explorer stay as they were; a killed command; the owner's Manox goes on and its `settings.json` has the same date.

## 4. Real services, comparison, findings

- [ ] 4.1 Comparison, repeats, `accepted.json`, `--accept`, run files and the report (decisions 4 and 10). Verify with `cargo test scenarios_`: 7.5 s against 1.3 s; one slow of three; a busy computer; an open scenario; accepting a wrong run is refused; a marker word in title, question, task and answer is in no file and no output.
- [ ] 4.2 The three `route-` scenarios with the setup of the talker. Then, with the owner's agreement, three complete runs with the real services. Record in LOG the times, the tokens from the `result` line of Claude Code, the use of Gemini and the change in the usage display of the subscription. Commit the first `accepted.json`.
- [ ] 4.3 Prove that it catches the five problems. Put each one in for a trial, not committed: a question before the basket button; `open_app` without a wait and without a window in its answer; the rule to use `picture`; a pause of 6 s before the first action; the talker without its functions for search and folders. Verify that the matching scenario turns red each time, and record it in LOG.
- [ ] 4.4 Add the rule for agents and the command to `AGENTS.md`, the module and the files to ARCHITECTURE, and the state to ROADMAP. Verify that the commands work as written.

## 5. Later steps, each a pull request of its own

- [ ] 5.1 Speech instead of text: the phrases as recorded Windows speech (PCM16, 16 kHz) in `tests/scenarios/`, sent to Gemini in real time between `activityStart` and `activityEnd`, without microphone and speaker. Verify that the same function is called and that the transcript has the expected word.
- [ ] 5.2 Explorer: open it once, open a test folder. Only if the owner allows it (design, "Open Questions").
- [ ] 5.3 The whole spoken path: speech, voice actor, job, spoken report, and "стоп" in the middle. Needs a source and a sink for sound in `voice.rs` that are not devices. Verify that the report comes after the job has ended and that a stop leaves no process.
- [ ] 5.4 macOS, together with `m4-macos` (decision 12).

## Workflow follow-up

- After group 4, move what is left of group 5 to ROADMAP and archive this change.
