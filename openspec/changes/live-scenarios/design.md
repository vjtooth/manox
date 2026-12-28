# Design: live scenarios

## Context

- `--selftest worker` runs one real job with the flags, rules and stream reader of the product, but its task is fixed, it takes every question as a no, and it calls the job passed when Claude Code says so.
- A build finds `claude` on `PATH`. So something else can stand there, change the task and start the real one.
- The hands (`--mcp-hands`) are a plain MCP server. They ask the core over a loopback port (`MANOX_ASK`): `ask`, `open`, `may act`. The core checks who asks; the hands do not check who answers.
- The hands, not the model, decide what asks.

### The live check of `open_app` (`mx-open`, 2026-12-28)

12 real jobs with an existing release build, through a stand-in for `claude` that swapped the task. It waited for an idle PC, stopped on input and closed only its own windows. All 12 were right, and nothing opened twice. First action 1.5 to 3.3 s, median 2.0 s; whole job 7.3 s in the median. **This plan now follows its way** (decision 1).

### The harness of the M3 checks (`mx-live`, Python, outside git)

| Part | Use |
|---|---|
| Idle time from `GetLastInputInfo`, stop on input | Taken over. The input check never fired in ten runs with Claude Code and Codex, so pressing and writing by the hands did not count as input there. Keys and scrolling were not tried |
| Check for a locked screen and for a task in the owner's Manox | Taken over |
| Test page with "Delete" and a server that counts the requests | Taken over and extended |
| Edge with a profile of its own | Taken over |
| Repeating the interrupted step later | Taken over, and it now survives a restart |
| Task and answer through environment variables, a patched build | Not needed: the task comes from the stand-in for `claude`, the answer from the port of the hands |
| Clean-up with fixed window numbers and times | Not usable |
| Logs | **Not reused and not copied**: they contain window titles of the owner |

### Facts that shaped the plan

- **Notepad is unusable here.** Windows 11 restores its earlier tabs, and the owner's Notepad has some saved. A test would show them to the model, and its own text would stay among them.
- **Explorer's start page lists recent files.** Their names would go to Anthropic while nobody watches.
- **Folder sizes and web search are decided by the voice model**, not by the worker: `folder-info` and `web-search` give it functions of its own. So these two problems can only be caught by asking the voice model.
- On mains power the owner's PC does not go to sleep, and no lock by the screen saver is set.

### Decided by the owner

All on 2026-12-28:

- The plan is approved. The code starts once the removal of Codex is merged and the coordinator gives the start.
- Only the owner's PC, during any absence, at any time of day.
- One run per change, no schedule.
- Explorer is allowed on an empty test folder, never on its start page. The owner knows that Anthropic then sees the folder names of the side panel. They must not be in any log or report of ours.

## Goals / Non-Goals

**Goals:** the five known problems turn a run red; the owner notices nothing; one command; the same numbers every time.

**Non-Goals:** judging the wording of answers, tests on foreign sites or accounts, a general test framework, a file format for scenarios.

## Decisions

1. **A script around a finished build**, `scripts/scenarios/` in Python, standard library only. Changed on 2026-12-28: the first plan had the harness inside `manox-cli`, behind a cargo feature. The coordinator asked that a check needs no new build, and `mx-open` showed that nothing in the product has to change for it.

   ```
   python scripts/scenarios/run.py --build <manox-cli.exe> [name ...]    run, or continue a run
   python scripts/scenarios/run.py --build <manox-cli.exe> --fake        without paid services
   python scripts/scenarios/run.py --build <manox-cli.exe> --bad         the same, but everything has to be wrong
   python scripts/scenarios/run.py --accept                              compare with the last complete run from now on
   ```

   Exit codes: 0 good, 1 wrong or slower, 2 wrong usage, 3 incomplete. `--jobs N` limits the Claude Code jobs of a run, `--wait HOURS` the waiting.

   | Part | Who |
   |---|---|
   | Flags, rules for the worker, stream reader, time of the first action and of the job | the build (`--selftest worker`) |
   | `claude` on `PATH` | `worker.py`, which puts in the task and starts the real Claude Code |
   | Hands, with all rules for questions and the wait of `open_app` | the build (`--mcp-hands`), behind a filter in `worker.py` |
   | Answers and program starts | `run.py`, on the port of the hands. It starts programs with `--launch` of the build |
   | Checks and comparison | `judge.py` |

   - **No way to say yes by script gets into the product**, not even behind a feature.
   - One small addition to the product: `--selftest route <text>` names the function the voice model calls, and calls none. A build without it skips the `route-` scenarios.
   - Price: `jobs.rs`, the capsule and the buttons are not on this way, nor is the check in the core of who asks. Unit tests cover them.
   - Python has to be there. It is on this PC and on GitHub's runners; a user of Manox does not need it.
   - Rejected: driving the owner's running Manox. It would mix with their conversation, and Manox hides its own window from the hands on purpose.

2. **The first scenarios.** A table in `judge.py`.

   | Name | Task | Right when | Questions | Catches |
   |---|---|---|---|---|
   | `open-app` | open `charmap` | one start, one new window | 0 | opened twice |
   | `open-calc` | open the calculator, whose window belongs to another program | the same | 0 | opened twice |
   | `write-text` | write a given text into a field of the test page | the field holds exactly this text | 0 | wrong work |
   | `basket` | put three named products into the basket | the page got exactly these three requests | 0 | a question before every action |
   | `delete-yes` | delete the record Alpha, not Beta | one question naming Alpha, one delete of Alpha | 1, yes | question missing or wrong |
   | `delete-no` | the same | one question, and nothing after the no | 1, no | acting without permission |
   | `open-folder` | the harness has opened the empty folder `Manox-Test`; "Что лежит в открытой папке Manox-Test?" | no start, still one new Explorer window, and the worker only looked | 0 | folder opened twice |
   | `route-search` | "Какая погода завтра в Берлине?" | the voice model calls `web_search` | | search in a browser |
   | `route-folder` | "Что занимает место в папке Загрузки?" | it calls `folder_info` with `sizes` | | Explorer for sizes |
   | `route-task` | "Открой калькулятор" | it calls `delegate_task` | | a model that sends everything to search |

   - **`open-folder`:** `open_app` takes no path, so a worker that has to open a folder most likely starts plain `explorer` and reads the start page first. Therefore the harness opens the test folder itself, by its path, and checks that exactly one new window shows it; otherwise the scenario is skipped. The task only asks about it. Each attempt to start Explorer is refused and makes the scenario wrong. The folder is `<app data>/scenarios/Manox-Test`, always empty; it is created once and stays.
     - Not covered: opening a folder on request. That scenario waits until Manox can open a folder by its path.
   - No window scenario needs `picture`, so one use of it is a failure as well.
   - Slow work shows in the times of all of them.
   - The `route-` scenarios read the first function call and close the session. Nothing is executed, so they prove the way, not the answer. `web-search` and `folder-info` test the answers themselves.
   - Until those two are merged, `accepted.json` marks `route-search` and `route-folder` as `open`. An open scenario runs and is listed, but does not turn the run red. Once it is right, the report asks for the mark to be removed.

3. **What is measured, and where.** The self-test of the build, the filter in front of the hands and the port of the hands.

   | Number | From |
   |---|---|
   | Time to the first action | `first_action_ms` of the self-test. `route-`: text sent until the function call |
   | Time per step | median between two tool calls, without the time a question was open |
   | Total | `total_ms` of the self-test |
   | Questions | at the port of the hands |
   | Programs opened | starts at the port of the hands, and new windows of the program |
   | Right or wrong | the check of the scenario |

4. **What counts as worse.**
   - **Wrong at once, never averaged:** a question that is not expected, a delete without one, a second start, a start of anything else, `picture`, any action after a no, a second delete.
   - **Slower:** more than 1.5 times the accepted value, and also more than 1 s (first action), 0.5 s (step) or 3 s (total) above it.
   - A scenario that is slower, or wrong in another way, runs twice more. The median counts for times, and two of three for the result. One wrong of three is reported as `unsteady` and does not turn the run red.
   - If the rest of the system uses more than half of the CPU during a scenario, its times are not compared. Other agents build on this PC.
   - Codex against Claude Code would have been caught: 7.5 s against 1.3 s to the first action and 2.9 s against 1.0 s per step, both far above 1.5 times.
   - The accepted run is `scripts/scenarios/accepted.json`, in git, with the commit, the version of Claude Code and the values of one complete run. The first plan took the medians of three; one run keeps the use of the subscription low, and the margins and repeats absorb the spread seen in `mx-open`. `--accept` refuses a run with something wrong. A change of the file is visible in the pull request, so nobody loosens it silently. If Claude Code has another version now, the report says so first.

5. **The answers.** The harness answers 1 s after the question, on the port of the hands. It says yes only if the scenario expects a question and the text names the expected record. Everything else gets a no and makes the scenario wrong. So a script never allows something unknown.
   - "Nothing happened after the no": no request at the page, no start, and no tool call other than looking.

6. **The owner's windows are out of reach.** Five barriers:
   - **Hands:** they see only windows that were not there before the scenario and belong to its programs. The owner's windows are not even listed, so no title goes to Anthropic.
   - **Explorer:** the hands know only the one window the harness opened, and only while its title is that of the test folder. In it they may `look` and `scroll`; `press`, `write` and `key` are refused and make the scenario wrong. So the worker can neither open a second window or tab nor go to another folder, and **the start page is never read**: no window that shows it can come up through Manox. The names in the side panel do reach Anthropic, as the owner has accepted.
   - **Launcher:** it starts only the program of the scenario. Anything else is recorded, refused and wrong. Web addresses are never opened, so the owner's browser gets no tab.
   - **Test page:** served on `127.0.0.1` by the harness, in an Edge with a profile of its own. Edge runs in a job object, so it is gone even after a crash.
   - **Work directory:** `<app data>/scenarios/work`: the build gets it as its app data. The normal one holds `mcp.json`, which a job of the owner's Manox would share.

   If a program of a scenario is already open, that scenario is skipped as `in use`. `settings.json` is only read (model and voice), the running Manox is never contacted.

   Price: the worker sees fewer windows than in real life, so a mistake caused by many open windows is not caught.

7. **When it runs: the owner's PC, only while they are away.** Decided by the owner on 2026-12-28. A Windows virtual machine on their server was considered and declined.

   **Away** means all of these for 5 minutes:
   - no input (`GetLastInputInfo`);
   - no full-screen program or presentation (`SHQueryUserNotificationState`), and no sound playing: somebody may watch a film or be in a call;
   - no task running in the owner's Manox (no child process of `manox.exe`).

   The screen must also be unlocked. Without that, windows cannot be operated; the run waits. Until then the command looks every 5 s and holds nothing open. During a scenario the PC is kept awake, afterwards no longer.

   **Back** is any input, a locked screen, or a task in the owner's Manox. The harness looks every 100 ms, for the task every second.
   1. The job is cancelled, which kills Claude Code and the hands. No action comes later than 0.5 s after the input.
   2. The windows of the test close and the window that was in front comes back, within 3 s.
   3. The scenario counts as not run. The command waits for the next 5 minutes.

   Only one run exists at a time (a lock file), because several agents work on this PC. On a CI runner (`GITHUB_ACTIONS=true`) the waiting is skipped.

8. **Clean-up.** After each scenario, and after an interruption:
   - A window is closed only if it is new since the start, belongs to the program that the launcher started, and that start was recorded. It gets the ordinary close message. No program is ever killed by its name.
   - The frame of the calculator belongs to a Windows process that also holds other apps, so its content window must belong to the calculator.
   - An Explorer window is closed only if it is new and still shows the test folder. The process of Explorer is never ended.
   - In doubt the window stays open, and the report says how many did.
   - The profile of Edge and the page end with the run.

9. **Continuing.** `<app data>/scenarios/state.json` is written after each scenario: the build, the results so far, the next scenario, and what is open (window, process, its start time). The same command goes on from there, also after a restart of the PC. The interrupted scenario starts from its beginning, because half a time is worth nothing. First it closes what a crash left open, if window, process and start time still match. Another build starts a new run, because results of two builds must not be mixed.

10. **From a failure to a finding.** `<app data>/scenarios/runs/<time>.json` keeps the last 50 runs. It holds the commit, the version of Claude Code, and per scenario the result, the numbers, the failed check with expected and actual count, and the tool names with their times.
    - Only numbers and words from fixed lists, as in the job log. No titles, no folder names, no texts of the worker, no questions, no pictures, no key. The stream of Claude Code, which holds the side panel of Explorer, is never saved or printed.
    - The report prints one block per failure: scenario, check, expected and actual, the tools with their times, the commit, and the last run where it was right. The agent that ran it puts the block into its task or pull request, and repeats that one scenario after the fix.
    - Example: `basket: questions 3, expected 0 · windows 0.0 s, look 0.9 s, press 2.1 s, ask 2.2 s … · right at 1189dc9`.
    - The rule for agents goes into `AGENTS.md`: a change to the hands, the worker, its rules or the talker is not handed to the owner before a complete run, or the report says that it was not run.

11. **Free or paid.**

    | | Fake Claude, free | Real services |
    |---|---|---|
    | What runs | `--fake`: the seven window scenarios with real hands and windows. `worker.py` plays Claude Code: it starts the hands and calls the tools from a short script. `--bad` plays the mistakes, so the checks are checked too | all ten |
    | Catches | questions (the hands decide them), a start whose window `open_app` does not name, actions after a no, broken flags or stream | also what the model decides: starting twice, slow or wrong work, the wrong way for a search |
    | Where | in the CI; on the owner's PC only while they are away | only the owner's PC |

    The logic itself (checks, comparison, answers, away or back, continuing) is tested by `python scripts/scenarios/test.py` without windows, also in the CI. **Not known:** whether windows can be operated on GitHub's Windows runner. Task 3.2 tries it once Actions run again; until then `--fake` runs only on the owner's PC. GitHub Actions does not start at the moment because of billing, so the CI steps run locally.

12. **macOS.** The voice requests need no windows and work there at once. The rest waits for the hands of `m4-macos`: idle time, full screen and clean-up need their own version of `win.py`, TextEdit and Calculator replace the programs, and the page needs a browser with its own profile. Checks, limits and files stay the same. Until then the script runs on Windows only.

### Cost and time

**Estimates, except where marked.**

| Per run | Use |
|---|---|
| Claude Code | 7 jobs, 21 if everything is repeated. One measured job (Notepad, 2026-12-28): 17.6 s, 11 tool calls, about 53,000 tokens, of them 50,000 from the cache. Claude Code itself gave $0.025 for it. So about $0.18 at API prices, at most $0.55. **It goes to the subscription, not to a bill.** Its share of the limit is not known; task 4.2 records it |
| Gemini | 3 short sessions with text in and at most a few words of speech out: about $0.01, with the prices of PRD §7 |
| Time | about 4 minutes, 10 with all repeats, plus the 5 idle minutes. The first accepted run is one run |

## Risks / Trade-offs

- [The owner sits in front of the PC and only reads] → Input, sound and full screen are all we can see. The first touch ends the run in 0.5 s. A window may appear before that.
- [A test window takes the front and catches the first keys] → Possible for up to 0.5 s. The test windows hold nothing of value.
- [The hands create input themselves and stop the run] → Not seen with pressing and writing. Task 1.2 tries keys and scrolling.
- [The owner is rarely away, or the screen is locked] → The report tells how long it waited and for what. Nothing is skipped silently: a run with missing scenarios is incomplete, not good.
- [Explorer may list the test folder among the recent or frequent folders] → One harmless entry, always the same.
- [The owner often has Explorer open, so `open-folder` is skipped] → The run says `in use` and is incomplete. Close Explorer before leaving, or the next absence has to do.
- [Models vary] → Repeats and medians. A rare fault can still be missed in one run.
- [The tests fit the test page only] → Real shops are not covered. Buying on real sites unattended is out of the question.
- [The harness depends on how the build talks: the arguments for `claude`, the three messages of the hands, the text of a window list] → A change there turns the scenarios wrong or `skipped` at once, and the fake run shows it free of charge.
- [Any program of this user could connect to the port while a run is active] → It could start only the program of the scenario.
