# Proposal: web search

## Why

When the owner asks by voice to find something on the internet, the talker delegates a job, and the worker opens a search page in the browser and reads it there. That is slow, takes over a browser window and gives the worker foreign text while it can act on the desktop. The voice model has a web search of its own; it should search and answer.

## What Changes

- The talker (Gemini Live) gets Google Search as a built-in tool, next to its task tools. A question to the internet is answered by voice, without a job, a worker or a browser.
- Its instructions say which requests are a search and which need the browser or an app.
- Nothing new on the screen: no queries, sources or search suggestions. Decided by the owner on 2026-12-28. Google's terms ask for the suggestions (design, "Google's terms"); the owner has to settle that before a release.
- Text from the web cannot start a task: the block that exists for worker reports also applies to a turn with a search.
- No question to the user for a search.

Not in this change:

- Web search or page reading for the workers. Claude Code keeps `--tools ""`, Codex keeps web search disabled, helium gets no search plugin.
- Reading whole pages (WebFetch), a choice of search engine, a switch in Settings, a search history.
- A search and an action in one request ("find the price and write it into Notepad"). It stays one job for the worker, as today.

## Capabilities

### New Capabilities

- `web-search`: answering questions from the internet by voice, and keeping text from the web away from the desktop.

### Modified Capabilities

None in `openspec/specs/`. `m2-hands` (not archived) says that worker text cannot start tasks. That stays as it is; this change adds the same rule for text from the web.

## Impact

- Code: `talker/protocol.rs` (setup, parser), `voice.rs` (block), `i18n.rs` (instructions). No new dependency, setting or key. `jobs.rs`, `hands.rs`, `workers/` and `ui/` do not change.
- Cost: Google bills searches per query. By its price list 5,000 a month are free on the paid tier, then $14 per 1,000 (design, "Cost").
- Privacy: the search queries go to Google, which already receives the whole conversation.
- Other work: no conflict with pull requests 10 and 11 or with `job-history`. Start after pull request 12, which rewrites `i18n.rs`.
