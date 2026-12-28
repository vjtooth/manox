# Proposal: web search

## Why

When the owner asks by voice to find something on the internet, the talker delegates a job, and the worker opens a search page in the browser and reads it there. That is slow, takes over a browser window and gives the worker foreign text while it can act on the desktop. The owner wants the request to go to a strong Gemini text model that searches with Google and prepares the answer, for example "поищи информацию про лучшие геймерские клавиатуры, которые продаются в Германии".

## What Changes

- The talker gets a function `web_search`. It only passes the request on. Manox sends it to `gemini-helium` with Google Search, using the Gemini key it already has.
- The voice says at once that it is searching, and the conversation goes on. When the answer is there, the voice sums it up in two to four sentences.
- The Conversation tab shows the full answer, the sources as links and one small line "Поиск Google: …" with the queries. The capsule shows that a search runs, and the line while the answer is spoken.
- A search can be cancelled by voice or button, ends after 60 s, and names a clear reason when it fails. It is listed in the Jobs tab with its step and time, and does not stop a running job.
- "Найди и запиши в Блокнот" stays one job. Its first step is the same search; the worker then gets the answer as marked data.
- Text from the web cannot start a task or another search.
- In a job whose worker gets found text, Manox asks before it opens a site that the owner did not name in the request.

Not in this change:

- Web search or page reading for the worker. Claude Code keeps `--tools ""`.
- The search that is built into the voice model. An earlier version of this plan used it; the owner chose the strong model on 2026-12-28.
- OpenRouter for the search, a choice of model or search engine, a switch in Settings, follow-up questions with the history of earlier searches, a history on disk.

## Capabilities

### New Capabilities

- `web-search`: answering questions from the internet with a strong text model, showing the answer and its sources, and keeping text from the web away from the desktop.

### Modified Capabilities

- `desktop-hands`: opening a site that the user did not name is no longer an ordinary action in a job with text from the web.

## Impact

- Code: a new `search.rs` (request, parser, errors); `talker/protocol.rs` (two function descriptions and `web_search`), `voice.rs` (call, report, block), `jobs.rs` (search beside a job and as its first step), `workers/ask.rs` and `hands.rs` (question before a site that was not named), `i18n.rs`, `ui/capsule.rs`, `ui/mod.rs`, `ui/panel.rs`, `ui/scenes.rs`.
- Dependency: `reqwest` 0.13 with `default-features = false` and the features `json` and `rustls-no-provider`, for one HTTPS request without redirects. It uses the rustls provider `ring` that is in the build already.
- Key: the existing Gemini key. Google offers this search on the **paid tier** only. The owner's key is on it (probe of 2026-12-28).
- Cost: about $0.03 for a question like the keyboards, measured; $0.13 to $0.16 once the 5,000 free queries of a month are used up (design, "Cost"). Such an answer takes about 24 s, the weather 8 s.
- Privacy: only the text of the request and today's date go to Google, without the conversation. For "найди и запиши" the found text also goes to the provider of the worker, as decided by the owner.
- Other work: start after pull request 12, which rewrites `i18n.rs`. `job-history` changes the same rows of the Jobs tab; the second one adapts.
