# Proposal: web search

## Why

When the owner asks by voice to find something on the internet, the talker delegates a job, and the worker opens a search page in the browser and reads it there. That is slow, takes over a browser window and gives the worker foreign text while it can act on the desktop. The voice model has a web search of its own; it should search and answer.

## What Changes

- The talker (Gemini Live) gets Google Search as a built-in tool, next to its task tools. A question to the internet is answered by voice, without a job, a worker or a browser.
- Its instructions say which requests are a search and which need the browser or an app.
- The Conversation tab shows under such an answer what was searched for, as links to the Google search. Nothing opens unless the user presses one. The approved plan also had the sources themselves; the live session does not send them (design, "Probe"), so this is a proposal for the owner.
- Text from the web cannot start a task: the block that exists for worker reports also applies to a turn with a search.
- No question to the user for a search.

Not in this change:

- Web search or page reading for the workers. Claude Code keeps `--tools ""`, Codex keeps web search disabled, helium gets no search plugin.
- Reading whole pages (WebFetch), a choice of search engine, a switch in Settings, a search history on disk.
- A search and an action in one request ("find the price and write it into Notepad"). It stays one job for the worker, as today.

## Capabilities

### New Capabilities

- `web-search`: answering questions from the internet by voice, showing what was searched for, and keeping text from the web away from the desktop.

### Modified Capabilities

None in `openspec/specs/`. `m2-hands` (not archived) says that worker text cannot start tasks. That stays as it is; this change adds the same rule for text from the web.

## Impact

- Code: `talker/protocol.rs` (setup, parser), `voice.rs` (block, queries of a turn), `i18n.rs` (instructions, texts), `ui/panel.rs` and `ui/scenes.rs`. No new dependency, setting or key. `jobs.rs`, `hands.rs` and `workers/` do not change.
- Cost: Google bills searches per query. By its price list 5,000 a month are free on the paid tier, then $14 per 1,000 (design, "Cost").
- Privacy: the search queries go to Google, which already receives the whole conversation.
- Other work: no conflict with pull requests 10 and 11 or with `job-history`. Start after pull request 12, which rewrites `i18n.rs`.
