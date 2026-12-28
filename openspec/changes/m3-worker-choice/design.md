# Design: M3 — worker choice

## Context

`main` at `15ee642` has groups 1 and 2 of the first plan: the common ground, and Codex as a second worker that only the self-test could start. `voice.rs` always creates `Claude`. The settings `worker` and `helium_model` are stored and have no effect.

**Decided by the owner**

- 2026-12-27: helium works only with providers that do not collect data (decision 5). `open_app` does not work on macOS until M4.
- 2026-12-28, after a try of a build with Codex: Codex is removed at once.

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
- No model choice for Claude Code.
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

   If the owner decides for helium before the code starts, `set_worker` and the settings `worker` and `helium_model` stay, and `worker` is read so that an unknown name means Claude Code.
5. **helium: the owner decides. Recommendation: postpone it**, and remove tasks 3 and 4 from this change.
   - *Speed*: unknown. In its favour: no CLI to start, and one request per step. Against it: every step still waits for a model, and helium has to beat 1.0 s per step. The probe of `web-search` measured 8 to 24 s for the same model, but with a search and with thinking, so it says little about single steps.
   - *Accuracy*: unknown, and the bigger risk. Rules and tools were tuned on Claude Code, and Codex showed that a good model alone is not enough.
   - *Cost*: paid per task from an OpenRouter balance, on top of the subscription the owner already has. Estimate from the tokens of a real Claude Code self-test (12 turns, about 53,000 tokens in, 700 out) at $1.50 / $7.50 per million: about $0.08 for "open Notepad and type hello" without a cache, several times that for a long task with pictures.
   - *What it takes*: tasks 3 and 4, the largest rest of M3: a model loop, HTTP with its errors, picker, consent per worker, readiness, a key with balance, and paid runs. Window contents would go to one more company.
   - *What it gives*: a user without Claude Code could use Manox. PRD §3 has one user, who has it.
   - *If postponed*, M3 ends with the common ground, the removal of Codex, the job log and the docs. `specs/helium-worker`, `specs/diagnostics`, the consent requirements in `specs/job-orchestrator` and all but "Settings of a removed worker" in `specs/settings` leave this change. The plan stays in git. PRD goal 4 becomes "the worker is Claude Code".
   - *A cheap test first*, if the owner is interested: a script outside Manox, with fake hands and five fixed tasks, for about $1. Go on only at 1.5 s per step or less and five of five tasks right.
   - If it is built:
     - The loop is in the core, with a child `manox --mcp-hands` started through `spawn_tree`. JSON lines over stdio, no MCP library. Tool calls run in order. A picture goes into a `user` message after the tool results, because `tool` messages carry text only. The cap is 40 model answers. Dropping the future closes the request and kills the hands.
     - `reqwest` with `default-features = false`, `json` and `rustls-no-provider`; `ring` is installed as the process default first. No redirects. 120 s per request. One repeat for network errors, 408, 429 and 5xx, also inside HTTP 200; none for 400 to 404. A tool call is never repeated.
     - `provider.data_collection: "deny"` goes with every request.
     - The voice actor sets the worker from the settings only together with the consent per worker. A change of the worker drops a task that waits for the consent. Withdrawing clears all consents.
     - Readiness is checked when Settings opens or a worker is selected, not in the background.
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

- Does the owner want helium (decision 5)? Best answered before the code of 2.6 starts, because it decides what goes from the settings.
