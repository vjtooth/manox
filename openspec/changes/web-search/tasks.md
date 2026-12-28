# Tasks: web search

One pull request. Start after pull request 12 is merged; task 1.1 can run before. `cargo test` commands run without a display, key or network.

## 1. Probe

- [x] 1.1 Probe with the owner's key. Done 2026-12-28, see "Probe 3" in the design: the key may search, sources come, `medium` is chosen (23 to 24 s and $0.03 for the keyboards), nine of nine turns of the voice model were right.

## 2. Search

- [ ] 2.1 Add `reqwest` 0.13 with `default-features = false` and the features `json` and `rustls-no-provider`; `ring` is installed as the process default first. Verify that a debug and a release build connect without a rustls provider panic, that the talker still connects, and record the size of the exe before and after.
  - Open: the dependency is in, and the debug build makes the client without a panic (tests against a local server without TLS). Not done yet: a request to the real API from the app, the talker next to it, the release build and the size of the exe.
- [x] 2.2 `search.rs`: request, parser, errors, limit. Verify with `cargo test search_` against a local mock server: the key only in the header; `store` is `false`; the body has only the query, the instruction with the date, `medium` and one tool; several `google_search_call` steps in one answer; answers with several queries, repeated sources, none, no search, empty text; 400, 403, 429, a broken body, a timeout, a cancel during the request.
- [x] 2.3 `jobs.rs`: one search beside a job, with number, step, time, cancel and replacement. Verify with `cargo test jobs_`: a job goes on during a search and the reverse; a second search replaces the first; no late answer after a cancel.
- [x] 2.4 `web_search`, `search` in `delegate_task`, `only` in `cancel_task`, and the instructions of probe 3. Try one more sentence against the second phrase after the confirmation in one live text session, with the consent of the owner; keep the old text if it does not help. Verify with `cargo test talker_`.
  - Open: the functions and the instructions of probe 3 are in and `cargo test talker_` passes. The live session with one more sentence waits for the consent of the owner; until then the old text stays.
- [x] 2.5 `voice.rs`: the call, the report with up to 6,000 characters, and the block for both functions. Verify with `cargo test voice_`: `started` at once; the report waits until nobody speaks; both functions refused after a report and allowed again after the turn and a new press; "стоп" stops both, `only` one.

## 3. Search inside a job, and the window

- [x] 3.1 The search as the first step of a job, and its answer as marked data in the prompt. Decided by the owner on 2026-12-28: the worker gets the found text. Verify with `cargo test jobs_` and a fake worker: the worker starts after the search with the task and the quoted answer; a failed search ends the job without a worker; a cancel during the search; quotes and "[" in the answer do not end the marking.
- [x] 3.2 Opening a query or a source on a press, outside the UI thread. Verify with unit tests: `C&A "Jacke" #1`, `100%`, `a+b` and Cyrillic letters come back unchanged when decoded; a source with another scheme does not open.
- [x] 3.3 Conversation tab: request, answer, sources, line; everything reachable by keyboard with accessible names. Jobs tab: the row of a search. Verify that `cargo test ui_` passes.
- [x] 3.4 Capsule: "Ищу: …", the line with "и ещё N" and "Ответ", its height, and clicks only while something can be pressed. Verify with `cargo test capsule_`.
- [x] 3.5 Scenes: search running, alone and with a job; long answer with sources and four long queries; every error; cancelled; the capsule with the line and with a question. Render them and look at each image.
- [x] 3.6 Update ARCHITECTURE, DESIGN, PRD §7 (price) and LOG. Verify that the docs match the code.

## 4. Sites in a job with found text

- [x] 4.1 The named sites: the owner's words of the turn reach the job, and the worker gets the list together with the found text. Verify with `cargo test voice_`, `jobs_` and `ask_`: words before and after the call count; the wording of the model, the found text and the sources do not; a job without found text has no list.
- [x] 4.2 The question in `Desk::start`. Verify with `cargo test ask_`: a named host opens; an unnamed one, a source and a look-alike (named site as a subdomain or a prefix) ask and show the real host; no answer is a no; a job without found text does not ask.
- [x] 4.3 The question in the hands: address bar, links, the browser itself, fields with an address. Verify with `cargo test hands_`: Enter in the address bar asks for an unnamed host and for a search, not for a named one; the same steps ask nothing without found text; writing in Notepad asks nothing.
- [x] 4.4 Docs: ARCHITECTURE, PRD, DESIGN, ROADMAP, README and LOG. Verify that they match the code.

- [x] 4.5 The host in the question: without port; refused hosts; "could not be checked". Verify with `cargo test hands_` and `ask_`: a long port, "@", "%", letters outside ASCII.
- [x] 4.6 Local web pages in Explorer, the fields of a dialog before its buttons and Enter, and hosts without a scheme. Verify with `cargo test hands_`: types and endings; a field changed after the check; "a.docx" asks nothing.
- [x] 4.7 A job without `search` with a host from an earlier answer. Verify with `cargo test voice_` and `jobs_`: such a host sets the rule; a host the user said, no host, or no answer in this session does not.
- [x] 4.8 One yes per site, and the mark of shortened answers. Verify with `cargo test ask_`, `search_` and `voice_`.
- [x] 4.9 Docs: the known gaps, ARCHITECTURE, PRD, DESIGN and LOG.

- [x] 4.10 Second review: the rule for a later job only with a host from the answers of the session; the question names a search or a file; relative paths; the yes is kept after the whole action. Verify with `cargo test voice_`, `jobs_`, `ask_` and `hands_`.

## 5. Whole path

- [ ] 5.1 With the owner's consent, say 12 phrases by voice: six questions to the internet, and one each for open, show in the browser, order (stop it before the order), own mail, arithmetic, and "найди и запиши в Блокнот". Verify that at least 11 take the right way, that no browser opens for the six by itself, that the last one writes the found value, and that sources and queries open on a press. Record the median time to "Ищу" and to the summary in LOG; above 30 s to the summary report to the owner.
- [x] 5.2 Run `cargo test`, clippy with and without `ui-check`, and `openspec validate --all --strict`. Verify that all pass.

## Workflow follow-up

- Before Manox is given to others: settle the open rows of the table in the design, "Google's terms".
