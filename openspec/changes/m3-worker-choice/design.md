# Design: M3 — worker choice

## Context

M2 left these parts to build on:

- `trait Worker { run(task, progress) }`. Dropping the future is the cancel. There is no warm process and no `prepare` or `cancel` method.
- `platform::spawn_tree`: a child with everything it starts; dropping it kills them all.
- `manox --mcp-hands`: the MCP server with `open_app`, `windows`, `look`, `picture`, `press`, `write`, `key`, `scroll`. It decides what needs permission and asks the core through `workers/ask.rs` (`MANOX_ASK`, up to 70 s per call). After a no it only looks.
- `Jobs` holds one fixed worker; `voice.rs` creates it as `Claude`. `worker_consent` is one flag, and its text names Anthropic.

Checked on 2026-12-27 against `main` at `5ffd05a` (PR 4 and PR 8 merged). PR 9, which changes the rules for questions, is still open; it does not touch the parts above.

**Decided by the owner on 2026-12-27**, together with the approval of this plan:

- helium works only with providers that do not collect data (decision 7).
- 6 to 8 s to the first action of Codex are accepted.
- If a new tool appears in Codex, the job stops by itself (decision 3).
- `google/gemini-helium` stays the default model until the cost of a real job is measured (task 3.4).

**Probed on 2026-12-27** with Codex CLI 0.180.0 on Windows 11, signed in with ChatGPT. A fake MCP server stood in for the hands, so nothing on the desktop was touched.

| Question | Result |
|---|---|
| MCP call with `approval_policy=never` alone | Refused: "MCP tool call requires approval, but approval policy is never" |
| The same with `default_tools_approval_mode=approve` for our server | Runs, no prompt |
| `--disable shell_tool --disable unified_exec` and others (decision 2) | No shell and no file reading. `apply_patch` stays listed, and the read-only sandbox refuses it |
| `--disable code_mode_host` | Every tool call fails. This feature must stay on |
| Codex's own `request_user_input_async` | The process did not end within 75 s. `tools.experimental_request_user_input.enabled=false` removes the question tools |
| Environment of the MCP server | A short fixed list plus the names in `env_vars`. `MANOX_ASK` arrives only when listed there |
| Image in a tool result | The model sees it |
| MCP server does not start, `required=true` | Exit 1 before any model turn, reason on stderr, nothing on stdout |
| Not signed in | Exit 1, "Not logged in" on stderr. `codex login status` also exits 1 |
| Rust starts npm's `codex.cmd` with all these arguments | Works |
| An unknown feature name in `--disable` | Codex refuses to start |
| Child of the MCP server when Codex ends | Killed. Codex holds the server in a job object with kill-on-close, and breaking away is refused (error 5) |
| Start to first tool call, 4 runs | 5.9, 6.1, 6.5 and 7.9 s. The model first looks up its tools, then calls them |

`-c key=value` is marked as deprecated in `codex exec --help` but works, also with `--strict-config`.

OpenRouter, from its public model list and docs on 2026-12-27: `google/gemini-helium` exists, takes images and tools, and costs $1.50 / $7.50 per million tokens in and out. `tool` messages carry text only; images go in `user` messages. An error can arrive inside HTTP 200. Google is listed as not supporting the stop of a cancelled request, so it is billed in full.

## Goals / Non-Goals

**Goals:**
- One set of rules for risky actions, private windows and questions, whichever worker runs.
- Fail closed: when a worker is not restricted as planned, the job fails.

**Non-Goals:**
- No choice of worker per task or by voice, and no automatic switch to another worker on failure.
- No Codex `app-server`. It would save the start-up time, but it is a protocol of its own for deep integrations, and `codex --help` calls it experimental.
- No model choice for Claude Code or Codex.
- No new hands, tools or rules for questions. macOS stays as M2 left it until M4.

## Decisions

1. **The core starts apps.** `open_app` keeps its checks in the hands. Then the hands send the target over the existing loopback connection of `workers/ask.rs`, as a second kind of message next to the question. The core checks `launcher::allowed` again, asks the user where the address needs it, and starts `--launch <target>` itself. The core is outside every worker's process tree, so the app survives the job.
   - A message is one line, `ask <question>`, `open <target>` or `may act`. One without its line break was cut off and does nothing: half an address is another address. The start has 60 s, like a question. If it takes longer, the worker hears that the app may still appear and must not be opened again; "not found" would make it try twice.
   - **Who may send one.** The worker starts the hands, so whatever the hands get in their environment the worker has too, and so has everything the worker starts. A token there protects nothing. So there is none: the core asks the system which process holds the other end of the connection and answers only its own executable. A worker with a shell could start the hands itself, but then the rules of the hands apply. On macOS this needs a Unix socket (`LOCAL_PEERPID`, `proc_pidpath`) and comes with M4; until then the core answers nobody there, so `open_app` does not work on macOS. Accepted by the owner on 2026-12-27.
   - **Who asks about an address.** The core, with the rule from `hands.rs` (`question_open`), right before it opens the address. So it cannot open one that the user did not read, whoever sends it. It also remembers a no: after it nothing is asked or opened in this job, and the hands ask it before every action, so hands that the worker starts anew only look as well.
   - **No answer is not a no.** If the connection breaks or the core does not recognise the hands, nothing is done, and the worker is told of an error of Manox, not that the user refused.
   - This does not hold back a worker that has a shell from starting a browser by itself. That is what decisions 2 and 3 and `--tools ""` are for.
   - Programs start with the system directory as their current directory (`C:\Windows\System32`, `/` on macOS), not with the one of Manox: `--launch` changes to it first and starts nothing if it cannot. An app that opens its file dialog in the current directory shows that one. Windows also looks for a bare name in the current directory. The one Manox was started from can be a download folder, and `<app data>/work` is writable for the processes of the job, which run as the user.
   - This applies to all workers: one path, and `JOB_OBJECT_LIMIT_BREAKAWAY_OK` is removed, which closes a gap M2 had accepted.
   - Rejected: the hands as an HTTP server in the core. A hanging app could then block Manox (M2 design decision 11).
   - Rejected: a different path for Codex only. It would be tested less than the common one.
2. **Codex command**, run in `<app data>/work`, task on stdin:

   ```
   codex exec --json --ephemeral --skip-git-repo-check --strict-config
     --ignore-user-config --ignore-rules -s read-only
     --web-search disabled --no-subagents
     --disable <each of: shell_tool unified_exec apps plugins hooks goals
                browser_use computer_use image_generation view_image memories
                sleep_tool>
     -c approval_policy='never'
     -c mcp_servers.manox.command='<path of this executable>'
     -c mcp_servers.manox.args=['--mcp-hands']
     -c mcp_servers.manox.env_vars=['MANOX_ASK']
     -c mcp_servers.manox.required=true
     -c mcp_servers.manox.tool_timeout_sec=600
     -c mcp_servers.manox.default_tools_approval_mode='approve'
     -c tools.experimental_request_user_input.enabled=false
     -c skills.include_instructions=false
     -c project_doc_max_bytes=0
     -c developer_instructions=<rules>
     -
   ```

   - `approve` means that Codex does not ask. Manox still does: the question is in the hands.
   - `tool_timeout_sec` is that of the job, as for Claude Code. A question and a start can take 120 s together, and a call that Codex had given up could still act on a late yes. Codex's default is 60 s.
   - Texts and paths go in `'''`, the TOML string without escapes: an apostrophe is fine, and there is no `"` for `cmd.exe` to trip over.
   - `--ignore-user-config` keeps the user's MCP servers, model and hooks out. The sign-in still works.
   - Rejected: a profile file. It has to lie in the user's own `CODEX_HOME`.
3. **Codex has no "no tools" switch.** Claude Code gets `--tools ""`; for Codex each tool is switched off by name, and an update can add a new one. Three things limit this: the read-only sandbox; a name that Codex no longer knows stops the start; and the event reader, which knows the harmless items and ends the job on every other one.
   - Harmless: `agent_message`, `reasoning`, `error`, an `mcp_tool_call` on the servers `manox` and Codex's own `codex`, limited to its three tools for MCP resources, and the `tool_call` items `exec`, `wait` and `send_message_to_user_async`. These three cannot be switched off (seen in 0.180.0). `exec` runs a script that calls the other tools; in it `fetch`, `process` and `require` do not exist.
   - Everything else ends the job: `command_execution`, `file_change`, `web_search`, a foreign MCP server, and any item type or tool Manox does not know. So a new tool stops the job without a change in Manox.
   - An event type that Manox does not know, or a line that is no JSON, ends the job as well.
   - It acts after the start of the call, not before it.
   - **Limit, found on 2026-12-27:** a call inside `exec` is in the stream only if Codex has an item for its kind. A shell command and a file change that Codex refused left no event, nor did `clock__curr_time`. So the first two barriers carry the weight: a new tool that appears only inside `exec` and has no item would not be seen. Whether a shell command that does run shows up could not be tried, because Codex refused each one; its source has the item `command_execution` for it.
4. **Codex events to steps.**
   - `item.started` with `mcp_tool_call` on server `manox` becomes a step with the texts Claude Code already uses, by tool name. Other tool names on that server, which the hands refuse, and the harmless items of decision 3 are skipped.
   - `agent_message` becomes a step with its own text, and the last one before `turn.completed` is the result. One with the phase `commentary`, or one before a later call of the hands, is only on the way: "I will open Notepad" is no result.
   - An `item` of type `error` is a warning and does not end the job. `turn.failed` does. A top-level `error` is only kept as the reason in case the stream ends without a result: in the source of 0.180.0 Codex goes on after it. The shapes come from that source (`exec_events.rs`), not from a run.
   - The end of the stream without `turn.completed` is a failure. stderr is read alongside: "Not logged in" and "required MCP servers failed to initialize" have their own reasons. Other stderr text is not shown.
5. **helium loop** in the core, with a child `manox --mcp-hands` started through `spawn_tree` with `MANOX_ASK`.
   - `initialize`, `tools/list` and `tools/call` are JSON lines over stdio, about 100 lines of code. `rmcp` is not worth its weight for one known server.
   - The tool list goes to the model as it is, so new hands need no change here. The system message is the common rules.
   - Tool calls of one answer run in order, one at a time. Arguments that are not valid JSON go back to the model as an error.
   - A picture: the `tool` message says that the picture follows, and one `user` message after all tool results of this turn carries it as a data URL.
   - The end: an answer without tool calls. Empty text is a failure. The cap is 40 model answers.
   - Cancel: dropping the future closes the request and kills the hands.
6. **HTTP**: `reqwest` with `default-features = false` and the features `json` and `rustls-no-provider`, because the build must keep exactly one rustls provider (`ring`). `ring` is installed as the process default first. No redirects, so window contents go only to `openrouter.ai`. 120 s per request.
   - Retried once, after `Retry-After` (at most 10 s) or 2 s: network errors, 408, 429 and 5xx, and the same codes inside HTTP 200. Only the model request is repeated, never a tool call.
   - Not retried: 400, 401, 402, 403, 404.
   - Rejected: `ureq`. It blocks, so a cancel could not close the request.
7. **`provider.data_collection: "deny"`** goes with every helium request: OpenRouter then uses only providers that do not collect the data. The default is `allow`, which includes training. Models without such a provider fail with a clear reason. The owner decided this on 2026-12-27; there is no setting for it.
8. **Which worker runs.** `Jobs` gets a setter for the worker; `delegate` takes the current one, and a running job keeps its own. The voice actor sets it at start and when the settings change. The orchestrator otherwise stays as it is.
   - The voice actor starts to do so only together with the consent per worker (task 4.1). Before that every job runs on Claude Code, whatever `settings.json` says: the disclosure names only Anthropic until then.
9. **Settings**: `worker` (`claude` | `codex` | `helium`), `helium_model`, and `worker_consents`, a list of workers. The old flag `worker_consent` is ignored, so Manox asks once more for Claude Code. Reading the old flag as a consent would need code for one user and one question.
   - Consent belongs to the worker, not to the helium model: its text names OpenRouter and "the provider of the chosen model".
   - Withdrawing clears all consents, so the button does what it says.
   - Changing the worker while a task waits for the consent drops that task, as declining does.
10. **Readiness** is checked when the Settings tab opens and when a worker is selected, not in the background: `codex login status`, `claude auth status` (exit codes) and the presence of the OpenRouter key. The core runs the checks, and the panel only shows the result. `--diagnose` uses the same functions.

## Risks / Trade-offs

- [Codex needs 6 to 8 s to its first action] → Accepted by the owner on 2026-12-27. The 4 s target of PRD §6 is for Claude Code. The capsule shows the job from the start.
- [A Codex update changes flags, events or tools] → Decision 3. A harmless new item type also ends the job until Manox knows it; that is the price of failing closed. The recorded stream is a test fixture, and `--selftest worker --worker codex` shows a break at once.
- [Codex marks `-c` as deprecated] → It works in 0.180.0. If it goes, a profile file is the way.
- [helium has a cost per step, and every step sends the whole conversation again] → The 40-answer cap and the 600 s limit. Task 3.4 records the tokens of a real job.
- [Tool lists and rules were tuned on Claude Code] → The success rate of each worker is measured in task 5.1. A worker below 9 of 10 is reported to the owner, not hidden.
- [`reqwest` adds weight] → Task 3.1 measures the release build before and after.

## Migration Plan

No data to move. `settings.json` gets three fields with defaults. An older Manox ignores them and keeps working.

## Open Questions

- Whether a job that asks for permission works from start to end with Codex. A call of 65 s went through with a stand-in for the hands; task 2.3 checks the whole.
