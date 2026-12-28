# Design: M3 — worker choice

## Context

`main` at `15ee642` has groups 1 and 2 of the first plan: the common ground, and Codex as a second worker that only the self-test could start. `voice.rs` always creates `Claude`. The settings `worker` and `helium_model` are stored and have no effect.

**Decided by the owner**

- 2026-12-27: `open_app` does not work on macOS until M4.
- 2026-12-28, after a try of a build with Codex: Codex is removed at once. helium is postponed. The job log is added.

**What is known about Codex** (LOG, 2026-12-27 and 2026-12-28; the code is in the history up to `15ee642`)

| | Claude Code | Codex 0.180.0 |
|---|---|---|
| First action, median | 1.2 to 1.3 s (52 jobs) | 7.5 s (6 runs), self-test 11.6 s |
| Pause between two actions, median | 1.0 s | 2.9 s |

- The slow part was the model: no reasoning tokens, small answers of the hands, most of the input from the cache. Which model ran is not in the records.
- The try of the owner had two tasks in about 100 s. Codex ran without a record and Manox keeps steps only in memory, so what went wrong cannot be found out any more. Decision 6 closes this gap.
- Codex has no switch for "no tools", so each update could have added one or stopped every job.

## Goals / Non-Goals

**Goals:**
- One worker that is fast and does the right thing, with nothing left of Codex.
- The protection built in group 1 stays as it is.
- After a bad job one can see which part failed, without private data on disk.

**Non-Goals:**
- No new hands, tools or rules for questions. macOS stays as M2 left it until M4.
- No second worker, and no choice of worker or model.
- No upload of the job log, no viewer and no setting for it.

## Decisions

1. **The core starts apps.** Built, stays. `open_app` keeps its checks in the hands. Then the hands send the target over the loopback connection of `workers/ask.rs`. The core checks `launcher::allowed` again, asks the user where the address needs it, and starts `--launch <target>` itself. The core is outside the worker's process tree, so the app survives the job.
   - A message is one line, `ask <question>`, `open <target>` or `may act`. One without its line break was cut off and does nothing: half an address is another address. The start has 60 s. If it takes longer, the worker hears that the app may still appear and must not be opened again.
   - **Who may send one.** The worker starts the hands, so whatever the hands get in their environment the worker has too. A token there protects nothing. So the core asks the system which process holds the other end of the connection and answers only its own executable. On macOS this needs a Unix socket (`LOCAL_PEERPID`, `proc_pidpath`) and comes with M4; until then the core answers nobody there.
   - **Who asks about an address.** The core, with the rule from `hands.rs` (`question_open`), right before it opens the address. It also remembers a no, and the hands ask it before every action, so hands that the worker starts anew only look as well.
   - **No answer is not a no.** If the connection breaks or the core does not recognise the hands, nothing is done, and the worker is told of an error of Manox, not that the user refused.
   - Programs start with the system directory as their current directory. Windows also looks for a bare name in the current directory, and others can write to a download folder or to `<app data>/work`.
   - Rejected: the hands as an HTTP server in the core. A hanging app could then block Manox.
2. **Codex goes completely**, not behind a switch. Code that nobody runs still has to be read, tested and kept in step with each version of the Codex CLI. The history of git keeps it. The two pull requests are not reverted, because they also hold the common ground.
3. **Old settings.** Today an unknown value of an enum makes the whole `settings.json` count as damaged: it moves to `.bak`, and hotkey, voice and consents are lost. Simply deleting the variant `Codex` would do this to a file that names it.
   - The fields `worker` and `helium_model` go. serde ignores fields it does not know, so `"worker": "codex"` has no effect, gives no message, and is gone after the next save. The next job runs on Claude Code.
   - `worker_consents` stays a list, but of strings. `"claude"` keeps its meaning, so nobody is asked again. `"codex"` in it counts for nothing.
   - Rejected: back to one flag `worker_consent`. It would ask the owner a third time or need code for the move.
   - Rejected: a message "Codex is gone". Codex could never be chosen in Settings.
4. **What one worker makes unnecessary.**

   | Part | Result |
   |---|---|
   | `Jobs::set_worker` and its test | goes: only its test calls it |
   | `WorkerKind`, `worker`, `helium_model` | go (decision 3) |
   | `--worker` of the self-test | goes; the self-test runs Claude Code |
   | `worker_no_json`, `WORKER_CODEX_*` | go: only Codex uses them |
   | `worker_missing(name)` and its like | become constants again, because the name is always Claude Code |
   | trait `Worker` | stays: the tests of `jobs.rs` and `voice.rs` run on fakes |
   | rules, step texts and `next_line` in `workers/mod.rs` | stay: moving them back gains nothing |
   | app start and address question in the core | stay: without them `open_app` needs a way out of the process tree, or the question can be passed by |
   | check of the asking process | stays: the reason is the environment of the worker, not the number of workers |
   | `may act`, the remembered no | stay: Claude Code can start the hands anew too. A connection like it takes about 2 ms (measured outside Manox) |
   | `Reply::Lost`, `Reply::Late`, 32 MB per line | stay: they tell an error from a refusal and limit the memory |
5. **helium is postponed**, decided by the owner on 2026-12-28. Its speed and accuracy with the hands are not measured, and Codex showed that a good model alone is not enough. Each task would cost money on top of the subscription the owner has (estimate: about $0.08 for "open Notepad and type hello"), and window contents would go to one more company. The gain is only for users without Claude Code.
   - The plan with its specs is in git at `5b8c34e`.
   - Before it is taken up again: a script outside Manox with fake hands and five fixed tasks, for about $1. Go on only at 1.5 s per step or less and five of five tasks right.
6. **Job log**: `<app data>/jobs.log`, one JSON object per line, written by the core (`job_log.rs`, called from `jobs.rs`).
   - Lines: `start` (worker, version of Manox), `tool` (name, duration, error), `question` (duration, `yes`, `no` or `none`), `end` (reason, total time). Each has the time and the job number. A line is written when the event is over, so after a crash or a hang the last line shows how far the job came.
   - **Only words from fixed lists.** The tool name is one of the hands, otherwise `other`. The error is `declined`, `lost`, `late` or `other`, never the text. The reason is `done`, `failed`, `timeout`, `cancelled`, `replaced` or `quit`; for `failed` one more word tells a known cause (`missing`, `login`, `hands`, `crashed`, `long_line`) from `other`. So no text of the user, the worker, a page or a window can get in, whatever a later change passes on. App names and addresses are left out too.
   - The adapter in `claude.rs` knows the tool name and the moment of the call. The end and `is_error` come in the `tool_result` line of the stream, which it skips today. If the live check in 6.2 shows no such line, the time to the next event is logged instead and `error` stays away.
   - Size: above 256 KB the file becomes `jobs.log.old`, which replaces the one before. A write that fails is ignored; the log never stops a job.
   - **Place: here, not in `job-history`.** That change promises "Manox SHALL NOT write it, or any part of it, to a file or a log", which the owner approved. The log is another thing: for finding faults, without any content. It should also exist before the next try by the owner. Two points for `job-history`: its requirement "History ends with Manox" needs the words "except the job log, which holds no content", and its task 1.2 can build on the same `tool_result` line.
   - Rejected: the stream of the worker as a file. It holds window contents and typed text.
   - Rejected: a log by the hands. They are a second process, and they do not see the end of the job.

## Risks / Trade-offs

- [Only one worker: without Claude Code, or when its limit is used up, no task runs] → Accepted with the decision of the owner. The job says what is missing.
- [Conflicts with `web-search` and `open-app-wait`] → Start after `open-app-wait` is merged. `web-search` also changes `jobs.rs` and `voice.rs`; the removal there is a few lines.
- [The log tells when Manox was used and how long] → It stays on this computer, holds no content and is limited. The user can delete it at any time. PRD §7 names it.
- [The log says that a step failed, not what was on the screen] → On purpose. "It did the wrong thing" still needs the words of the user; the log gives the order and the times.

## Migration Plan

Decision 3. An older Manox reads the new `settings.json` without a warning: missing fields get their defaults, and `"claude"` in the list is the same text.

## Open Questions

- None.
