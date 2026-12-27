# Tasks: job history

Start after pull requests 10 and 11 are merged. `cargo test` commands run without a display.

## 1. Steps from the workers

- [ ] 1.1 First of all, settle how a failed action looks (design decision 11). Record one real `stream-json` run of Claude Code and one of Codex with the hands of Manox: a text, a successful `windows`, and an `open_app` with "C:\x.exe", which the hands refuse without a question and without opening anything. Run it only with the owner's consent. Keep both as test fixtures without private data.
  - Claude Code: confirm the `user` line with `tool_result`, `tool_use_id` and `is_error: true`, and that the field is absent or false on success.
  - Codex: find the field that tells the failure.
  - Verify that a test reads both fixtures and finds exactly one failed call in each. If a stream does not tell, stop and report before going on.
- [ ] 1.2 Change `Progress::Step` to `id`, `text`, `why`, `typed` and the press mark, add `Progress::Failed`, and keep `typed` out of `Debug`. Adapt Claude Code, Codex and the self-test. Drop the final message as a step, and show an address as its site. Verify with unit tests on the fixtures: the explanation is on the next action, a reasoning block yields nothing, the final message is only the result, the refused `open_app` sends `Progress::Failed` with its id and the successful call does not.
- [ ] 1.3 Add the sentence about explanations and typed text to the shared rules. Verify that `claude_cmd_shim_gets_every_argument` passes.
- [ ] 1.4 Run `manox-cli --selftest worker` five times before and after 1.3, for Claude Code and for Codex. Record in LOG the median time, the number of explanations, and whether one of them repeats typed text. If the median grows by more than 10 %, shorten the rule.

## 2. History in the core

- [ ] 2.1 In `jobs.rs` add `why`, `failed` and `asked` to `Step`, join repeats, record the outcome of each question, and give the state and duration of a step. Verify with unit tests: a failed step in a job that goes on; cancel and time limit; allowed, denied, no answer, job stopped; a repeated look; durations that add up.
- [ ] 2.2 Add the mask of design decision 4 and use it on explanations, settled questions and the result. Verify with unit tests: "4711"; a text typed after its explanation was stored; several lines; a window title; "3" in "3 товара" stays; a sent `Job` never contains the typed text, neither in a step nor in the result.
- [ ] 2.3 Give `JobLine` the current and the last two finished lines. Verify that the tests in `voice.rs` pass, and that the talker still gets milestones only.

- [ ] 2.4 Add the rule about typed text to the instructions of the talker. Verify with a unit test that `milestone` and `status` carry the masked result, and in task 4.1 that the voice does not say the text.

## 3. Display

- [ ] 3.1 Panel: the step list, the line with state, total and "Отменить", the question inside its step (and in the row when the steps are folded), the newest job unfolded. Add the time format and the texts to `i18n.rs`.
- [ ] 3.2 Capsule: up to two finished lines and the new height.
- [ ] 3.3 Scenes: running, waiting, done, failed action, cancelled, folded with a question, 20 steps, longest explanation; the capsule with two finished steps, alone and with a voice line. Render them dark and light, and compare them with `mockup/`. If the scene tool cannot switch to light, give the scenes a theme. Verify that `cargo test ui_` passes and look at each PNG.

## 4. Whole path and docs

- [ ] 4.1 With the owner's consent, run one real job by voice that types a text and asks one question. Verify that the panel and the capsule match the job, that the typed text is in neither, and that no file under the app data directory changed except those that Manox wrote before this change.
- [ ] 4.2 Measure the CPU use of Manox during a job with the panel open, before and after. Record it in LOG.
- [ ] 4.3 Update DESIGN §2 and §3, ARCHITECTURE (progress messages, masking) and LOG. Verify that `openspec validate job-history --strict` passes.
