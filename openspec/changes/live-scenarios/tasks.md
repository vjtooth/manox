# Tasks: live scenarios

Approved by the owner on 2026-12-28. Groups 1 to 4 are the first version, in one pull request. `test.py` needs no window, key or network; runs on the owner's desktop are named and wait until they are away. One build at a time, 6 cargo jobs, low priority; the full local CI once, on the final commit.

## State: parked on 2026-12-29

The owner ended the development, so the work stopped before the first successful run. There is no pull request.

- **State:** the code of groups 1 to 4 is written, and main up to PR 15 is merged. The full local CI passed on `5ab2d96`; only docs changed after it. A ticked task is proven by `test.py` or `cargo test`, not on real windows.
- **Never run:** a scenario to its end, not even with `--fake`; `--bad`; an interruption while a scenario runs; the `route-` scenarios; any Claude Code job or Gemini request. `values` in `accepted.json` is empty, so there is nothing to compare with yet.
- **The only try on the desktop** (`--fake`, an older release build): waiting for the owner to be away worked. Six scenarios ended with "Claude Code did not work", because `claude.cmd` did not start from a path in Cyrillic. That is fixed, but the fix has not run in a scenario. `open-folder` was skipped, because Explorer windows were open. The profile of the test Edge was not deleted; a retry was added and has not run either.
- **Next step:** build `manox-cli`, then `run.py --build <exe> --fake` and `--bad` while the owner is away (3.1). Fix the harness until all seven are right, then all seven wrong. After that 3.3, then the real run with `--jobs 20`, `--accept` and the commit of `accepted.json` (4.2), and the pull request.
- **Good to know:** `--accept` needs a run without a skipped scenario, so no Explorer window, calculator or character map may be open. `route-folder` stays in `open` until `folder-info` is merged. The runs need the consent of the owner again.

## 1. Away, back, clean-up

- [ ] 1.1 `win.py`: input, full screen, sound, lock, a task in the owner's Manox, windows, and a job that ends with the harness. Verify the rule for away with `test.py`, and on the desktop with `--fake` that `press`, `write`, `key` and `scroll` of the hands do not count as input.
- [x] 1.2 The barriers of design decision 6: filter in front of the hands, starts, work directory. Verify with `test.py`: windows of the owner are neither listed nor read; another program and a web address are counted and not started.
- [ ] 1.3 Clean-up, lock file and `state.json` (decisions 8 and 9). Verify with `test.py`: an interruption in the third and the seventh try; a killed command; another build.

## 2. Scenarios and their checks

- [ ] 2.1 Test page with counted requests, in an Edge with its own profile.
- [x] 2.2 `worker.py` and the port of the hands: task, times, tool names, answers. Verify with `test.py`: yes, no, an unexpected question, a second start.
- [ ] 2.3 The seven window scenarios. Verify each check with `test.py`, once with a right and once with a wrong course.
- [x] 2.4 `--selftest route <text>` and the three `route-` scenarios. Verify with `cargo test talker_`.

## 3. Without paid services

- [ ] 3.1 On the desktop, with the owner away: with `--fake` all seven are right, with `--bad` all seven are wrong, and `explorer` opens no window.
- [ ] 3.2 Add `--fake` to the Windows job in `app.yml` and try it on GitHub's runner. If windows cannot be operated there, take it out again and write so in ARCHITECTURE. Open as long as Actions do not start.
- [ ] 3.3 An interruption on the desktop: a simulated input during a `--fake` run ends it (0.5 s and 3 s), and the run goes on afterwards with the same scenario.

## 4. Real services, comparison, findings

- [x] 4.1 Comparison, repeats, `--accept`, run files and report (decisions 4 and 10). Verify with `test.py`: 7.5 s against 1.3 s; one slow of three; a busy computer; an open scenario; a wrong run is not accepted; a marker word is in no file.
- [ ] 4.2 One complete run with the real services as the first accepted one, at most 20 Claude Code jobs. Record the times, tokens and cost in LOG and commit `accepted.json`.
- [ ] 4.3 `AGENTS.md`, ARCHITECTURE, ROADMAP and LOG. Verify that the commands work as written.

## 5. Later steps, each a pull request of its own

- [ ] 5.1 Speech instead of text: the phrases as recorded Windows speech (PCM16, 16 kHz) in `scripts/scenarios/`, sent to Gemini in real time between `activityStart` and `activityEnd`, without microphone and speaker. Verify that the same function is called and that the transcript has the expected word.
- [ ] 5.2 The whole spoken path: speech, voice actor, job, spoken report, and "стоп" in the middle. Needs a source and a sink for sound in `voice.rs` that are not devices. Verify that the report comes after the job has ended and that a stop leaves no process.
- [ ] 5.3 macOS, together with `m4-macos` (decision 12).

## Workflow follow-up

- When Manox can open a folder by its path, add the scenario "open the test folder", then ask about it again: opened exactly once.
- After group 4, move what is left of group 5 to ROADMAP and archive this change.
