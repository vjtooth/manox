# Proposal: job history

## Why

When a job runs, the user cannot see what Manox is doing or why. The steps exist, but the Jobs tab hides them behind "Шаги: 3", gives them a clock time without seconds, mixes the worker's own remarks with its actions, and drops every question once it is answered. The capsule shows one step and forgets the one before.

The reference is the "Now" card of Freefall: task, total time, stop button, and steps with a mark and a duration.

## What Changes

- Jobs tab: the newest job shows its steps without a click. Each step has a state (running, waiting for the user, done, failed, stopped) and a duration. The total time and "Отменить" are in one line under the task.
- Each step says why, when the worker said so: the short text the worker writes before an action becomes the first line of that step. Hidden model reasoning is never read or shown.
- An answered question stays with its step, together with the answer.
- The capsule shows the last two finished steps above the current one.
- Text that Manox typed is hidden in the steps and in the result. The voice says that text was typed, not which. Nothing of the history is written to disk; it ends with Manox.

The owner approved the view of `mockup/` and the hidden text on 2026-12-27.

Not in this change:

- A list of future steps. The worker does not plan ahead, so Manox has no honest "next step" to show.
- Pause, a pointer that shows the place of an action, saved scenarios, search in the history, copy or export.

## Capabilities

### New Capabilities

- `job-history`: what the user sees of a job while it runs and afterwards, until Manox quits.

### Modified Capabilities

None in `openspec/specs/`. `m2-hands` (not archived) says that each tool call and each assistant message becomes a step line. This change refines that: a message becomes the explanation of the action after it, and the final message is only the result.

## Impact

- Code: `src/jobs.rs`, `src/voice.rs` (`JobLine`), `src/ui/panel.rs`, `src/ui/capsule.rs`, `src/ui/scenes.rs`, `src/i18n.rs`, `src/workers/` (stream adapters and the shared rules).
- `hands.rs`, and with it the rules on when Manox asks, stays as it is.
- `src/i18n.rs` also holds the instructions of the talker, which get one rule about typed text.
- Order: start after pull requests 10 and 11 are merged. They change `jobs.rs`, `workers/`, `panel.rs`, `scenes.rs` and `i18n.rs`.
- No new dependency, setting, process, file or network traffic. The explanations cost the worker some output tokens; task 1.4 measures the time.
- Mockups: `mockup/`.
