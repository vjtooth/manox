# Proposal: live scenarios

## Why

The owner has to find by hand what is wrong with Manox: a question before almost every action, programs opened twice, folder sizes read off Explorer, slow work, a web search done in a browser. The unit tests passed each time, because they use made-up windows and no real model. We need a run that does what the owner does, on real windows with the real Claude Code, and that code can judge.

## What Changes

- One command, `manox-cli --scenarios`, runs a fixed list of tasks through the real chain: job, Claude Code, hands, windows. The task goes in as text, so no microphone is needed.
- Code checks each result: requests that reached a test page, windows and starts counted, text in a field. No model judges.
- Each scenario records the time to the first action, the time per step, the total, the questions, the starts and the result. The run is compared with the last accepted one, with fixed limits for "worse".
- A script answers Manox's questions, with yes and with no. After a no, nothing may have happened.
- Three short requests go as text to the real voice model, to check whether it picks the right function: search, folder information or a task.
- The same window scenarios also run with a fake Claude, free of charge.
- It runs on the owner's PC, only while they are away: it starts after 5 idle minutes, stops at once when they are back, touches none of their windows, closes only what it opened, and goes on later with the scenario where it stopped.
- A failure becomes a finding of numbers and fixed words, without window contents.

Smallest version first (task groups 1 to 4): seven window scenarios, one of them with a folder in Explorer, and three requests to the voice model. Speech and the whole spoken path come later (group 5).

Approved by the owner on 2026-12-28 (design, "Decided by the owner").

Not in this change: fixing what the scenarios find, a screen for the results, an automatic schedule, a virtual machine, other workers.

## Capabilities

### New Capabilities

- `live-scenarios`: running tasks on the real desktop while the owner is away, judging them by code, and comparing them with an accepted run.

### Modified Capabilities

None. The product behaves as before.

## Impact

- Code: a new `src/scenarios/` and a flag in `src/bin/manox-cli.rs`, both only with the cargo feature `live-scenarios`, which a release never has. Small hooks behind the same feature in `workers/ask.rs`, `workers/claude.rs`, `workers/mod.rs` and `hands.rs`. "Is the owner away" goes to `src/platform/`.
- Files: `tests/scenarios/page.html`, `tests/scenarios/accepted.json`.
- No new crate. A few more feature names of `windows-sys` and `windows`, which are already used.
- Cost per run, estimated: 7 to 21 Claude Code jobs on the subscription and about one US cent of Gemini (design, "Cost and time").
- Order: after the removal of Codex (`m3-worker-choice`), which changes the same files. `web-search` and `folder-info` are not needed, but until they are merged two scenarios are marked as known and open.
