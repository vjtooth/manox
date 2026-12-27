# Tasks: web search

One pull request. Start after pull request 12 is merged; task 1.1 can run before. `cargo test` commands run without a display, key or network.

## 1. Probe

- [ ] 1.1 With the consent of the owner, which the coordinator asks for: one paid probe with the owner's key, read the way Manox reads it and never printed, stored or passed as an argument. Neutral questions, no sound, the running Manox stays untouched. Expected cost below $1. Record in the design:
  - a) `gemini-helium` with Google Search, four requests: the keyboards in Germany and the weather in Berlin, each at `low` and `medium`. Is the search allowed for this key, and if not, with which error? Time to the full answer, tokens by kind, listed queries, sources and suggestions, and whether the answer has names, prices and shops. Stop after the first request if the key is refused.
  - b) `gemini-live-1` with the functions and the draft of design decision 4, one session of eight text turns: two searches, arithmetic, open a site, find and write down, "отмени поиск", and two turns while a search is open. Right function each time, time to "Ищу", and does the talker go on talking? Then give it an answer of a) as "[SEARCH #1]": two to four sentences, and no address read out?
  - Verify that thinking level, time limit, cost and time in the design are replaced by the measured values.

## 2. Search

- [ ] 2.1 Add `reqwest` as in task 3.1 of `m3-worker-choice`, unless it is there already. Verify that a debug and a release build connect without a rustls provider panic, that the talker still connects, and record the size of the exe before and after.
- [ ] 2.2 `search.rs`: request, parser, errors, limit. Verify with `cargo test search_` against a local mock server: the key only in the header; `store` is `false`; the body has only the query, the instruction and one tool; answers with several queries, repeated sources, none, no search, empty text; 400, 403, 429, a broken body, a timeout, a cancel during the request.
- [ ] 2.3 `jobs.rs`: one search beside a job, with number, step, time, cancel and replacement. Verify with `cargo test jobs_`: a job goes on during a search and the reverse; a second search replaces the first; no late answer after a cancel.
- [ ] 2.4 `web_search`, `search` in `delegate_task`, `only` in `cancel_task`, and the tested instructions. Verify with `cargo test talker_`.
- [ ] 2.5 `voice.rs`: the call, the report with up to 4,000 characters, and the block for both functions. Verify with `cargo test voice_`: `started` at once; the report waits until nobody speaks; both functions refused after a report and allowed again after the turn and a new press; "стоп" stops both, `only` one.

## 3. Search inside a job, and the window

- [ ] 3.1 Ask the owner about the row on the worker in "Google's terms". Then the search as the first step of a job, and its answer as marked data in the prompt. Verify with `cargo test jobs_` and a fake worker: the worker starts after the search with the task and the quoted answer; a failed search ends the job without a worker; a cancel during the search; quotes and "[" in the answer do not end the marking.
- [ ] 3.2 Opening a query or a source on a press, outside the UI thread. Verify with unit tests: `C&A "Jacke" #1`, `100%`, `a+b` and Cyrillic letters come back unchanged when decoded; a source with another scheme does not open.
- [ ] 3.3 Conversation tab: request, answer, sources, line; everything reachable by keyboard with accessible names. Jobs tab: the row of a search. Verify that `cargo test ui_` passes.
- [ ] 3.4 Capsule: "Ищу: …", the line with "и ещё N" and "Ответ", its height, and clicks only while something can be pressed. Verify with `cargo test capsule_`.
- [ ] 3.5 Scenes: search running, alone and with a job; long answer with sources and four long queries; every error; cancelled; the capsule with the line and with a question. Render them and look at each image.
- [ ] 3.6 Update ARCHITECTURE, DESIGN, PRD §7 (price) and LOG. Verify that the docs match the code.

## 4. Whole path

- [ ] 4.1 With the owner's consent, say 12 phrases by voice: six questions to the internet, and one each for open, show in the browser, order (stop it before the order), own mail, arithmetic, and "найди и запиши в Блокнот". Verify that at least 11 take the right way, that no browser opens for the six by itself, that the last one writes the found value, and that sources and queries open on a press. Record the median time to "Ищу" and to the summary in LOG; above 20 s to the summary report to the owner.
- [ ] 4.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.

## Workflow follow-up

- Before Manox is given to others: settle the open rows of the table in the design, "Google's terms".
