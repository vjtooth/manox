# Design: job history

## Context

What exists (main at `7e08df3`):

- `Progress::Step { text, action }` goes from a worker to `jobs.rs`, which stores `Step { at, text }`. `action` is false for a text of the worker. Only the self-test reads it.
- `Job` already holds 50 jobs in memory, the open question, the result and the start and end times. Each change sends a copy of the job to the voice actor and from there to the UI.
- The panel folds the steps by default and prints `HH:MM`. It already redraws once a second while an active job is visible (`panel::poll`).
- The capsule gets `JobLine { n, step, confirm }`, so only the last step.
- After an answer `job.confirm` becomes `None`. Nothing remembers the question.
- The worker's final message arrives twice: as a step and as the result.
- Codex sends its remarks as `agent_message` items before an action. Claude Code sends `text` blocks, but nothing in the rules asks for them.

`m5-polish` plans the theme setting and the capsule position. It has nothing about steps, and neither change needs the other.

## Goals / Non-Goals

**Goals:** the Freefall view with the data Manox really has; one place that removes private text; the same behaviour for each worker.

**Non-Goals:** a new store, a new window, a plan of future steps, a change to `hands.rs`.

## Decisions

1. **Time comes from the start times.** A step ends when the next one starts or the job ends. `Step.at` is enough, needs no message at the end of a tool call, and the steps add up to the total except for the start-up before the first step. The time therefore includes the model's thinking after the action. Alternative: exact tool time. It would show 0.1 s for a press and leave most of the total unexplained.

2. **State is derived, except for a failed action.** The last step of an active job is running, or waiting while `confirm` is set. Earlier steps are done. The last step of a failed or cancelled job is failed or stopped. Only a tool error needs news from the worker: see decision 11. The adapter matches it to its call by id and sends `Progress::Failed` with that id; `jobs.rs` sets `Step.failed`. Without this, a refused action would get a tick, which is a false report.

3. **An explanation belongs to the next action.** The adapter keeps the last text of the worker and sends it as `why` with the next tool call: `Progress::Step { id, text, why, typed }`. A text with no action after it is the final message and is dropped, because it is the result. This also means that Manox knows the typed text when it first shows the explanation. The `action` flag goes away; the self-test counts every step.
   - Alternative: explanations as rows of their own. That doubles the list, and the reader has to pair them.
   - The rules for all workers get one sentence: before a new part of the task, say in one short Russian sentence why; never repeat typed text, passwords or codes, also not in the final message.

4. **`jobs.rs` removes private text.** `typed` is the `text` argument of `write`, set by the adapter. `jobs.rs` keeps these texts for the time of the run, outside `Job`, so they never reach the UI. One function masks a line:
   - whole-word matches of a typed line of three or more characters become "…";
   - a «…» quote that contains the first eight characters of a typed line (or all of it, if shorter) becomes «…», which covers window titles and shortened quotes.

   It runs on each new explanation, on the settled question, on the result, and again on the explanations already stored when a new text is typed. `Job.result` is stored masked, so the panel, `milestone` and `status` cannot differ. The talker knows the text from the request itself, so its instructions get a rule of their own: say that text was typed, not which. Decided by the owner on 2026-12-27.
   - `Progress` derives `Debug`. It must not print `typed`, so that a later log line cannot leak it.
   - Alternative: rely on the rule for the worker. A model can forget a rule.

5. **A settled question is part of its step.** `jobs.rs` knows the answer (`Jobs::answer`), the timeout (`Answered` without an answer) and the end of the job. `Step.asked` is a list, since one step can ask twice: the question for a press, no text for other actions, and the outcome. The adapter marks a press; the default is "no text", so a new tool cannot leak by accident.

6. **An address is shown as its site.** `tool_step` prints only the host for an http(s) target. The full address stays in the open question, where the user needs it.

7. **Panel.** `open_steps` keeps its meaning. When a job is added, its number goes in and that of the job before it comes out. The step list is a column of rows: mark, first line and time, action, settled question. The open question and its buttons move into the waiting step. If the user has folded the steps, the question still shows in the job row, because it must never be hidden.

8. **Capsule.** `JobLine.step` becomes the current line plus up to two finished lines with their times. They are fixed, so the capsule does not redraw each second. Each adds 22 to the height; the width stays 320. The accessible name keeps its form: number and current step.

9. **Repeats.** `jobs.rs` drops a step equal to the current one without a new `why`. The id still points to the current step, so a failure is not lost.

10. **Time format.** Below 10 s one decimal with a comma ("6,2 с"), below 60 s whole seconds, then "1:24". Running times are always whole seconds.

11. **How a failed action is recognised.** `hands.rs` already answers every refusal, every "no" of the user and every failure with `isError: true` (MCP).
    - Claude Code: a line of type `user` whose `message.content` holds `{ type: "tool_result", tool_use_id, is_error: true, content }`. `tool_use_id` is the `id` of the `tool_use` block. On success `is_error` is absent for MCP tools, so only `true` means failure, and `content` can be a string or a list.
    - What this rests on: 1295 results of MCP tools in saved sessions of Claude Code on this computer (versions up to 2.1.358). 61 have `is_error: true` with a string as content, the others have no such field. The API documentation defines `is_error` the same way ("Set to `true` if the tool failed").
    - Still open: those are session files, not the `stream-json` output, and the documentation says neither which line of that output carries the result nor that `isError` of MCP becomes `is_error`. Task 1.1 settles this first.
    - The `is_error` of the last line (`type: "result"`) is about the whole run, not about an action.
    - Codex: the recorded stream has only successful calls (`status: "completed"`, `error: null`). Task 1.1 records a failed one; `error`, another `status` and `isError` inside `result` are the candidates.
    - If a stream does not tell, the step would get a false tick. Then the core must learn it from the hands over the connection of `ask.rs`; that is a change of this design, to be agreed before group 2.

## Risks / Trade-offs

- [The worker explains too little] → The action is always there. Task 1.4 counts explanations in real runs, and the sentence in the rules is tuned then.
- [Explanations slow the job] → One short sentence per part of the task, not per action. Task 1.4 compares the times before and after.
- [Typed text of one or two characters is not masked] → Masking "3" would damage "3 товара". The rule for the worker still applies.
- [The worker paraphrases private text, or repeats text it read on the screen] → Not detectable. It is on the user's own screen, in memory only.
- [The user dictates a password as part of the task] → The task text stays complete, as today: these are the user's own words and the title of the job.
- [Foreign text from a page in an explanation looks like a message of Manox] → It is one clipped line inside a step, never a button or a question.
- [The capsule covers more of the screen] → 88 instead of 44 high at most without a voice line. It stays click-through.

## Migration Plan

None. Nothing is stored. To go back, revert the commit.
